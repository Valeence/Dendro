//! The modules on this computer: their files and their running programs.

use std::{
    ffi::OsStr,
    fs,
    io::{self, BufRead, BufReader, Cursor, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{mpsc, Arc},
    time::{Duration, Instant},
};

use dendro_link::{Place, ToHub, ToModule, HUB_ARGUMENT};
use serde::{Deserialize, Serialize};
use shared_child::SharedChild;

use crate::store::Problem;

const MANIFEST: &str = "module.json";

/// Time given to a module to get its page ready. The first start after Windows opens is slow.
const START: Duration = Duration::from_secs(25);
/// Time given to a module to put its window on screen.
const SHOW: Duration = Duration::from_secs(6);
/// Time given to a module to close by itself.
const STOP: Duration = Duration::from_secs(4);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Text {
    pub title: String,
    pub tag: String,
    pub body: String,
}

/// An action offered in the menu of the icon near the clock.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Action {
    pub id: String,
    pub fr: String,
    pub en: String,
}

/// `module.json`, at the root of every module.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Manifest {
    pub id: String,
    pub version: String,
    /// The version of the link the module was built with.
    pub protocol: u32,
    pub exe: String,
    pub fr: Text,
    pub en: Text,
    #[serde(default)]
    pub tray: Vec<Action>,
}

impl Manifest {
    pub fn text(&self, language: &str) -> &Text {
        if language == "en" {
            &self.en
        } else {
            &self.fr
        }
    }

    /// The id names a folder and the program is started, so neither may lead anywhere else.
    pub fn is_sound(&self) -> bool {
        let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        !self.id.is_empty()
            && !self.id.starts_with('-')
            && self.id.chars().all(plain)
            && Path::new(&self.exe).file_name() == Some(OsStr::new(&self.exe))
            && !self.exe.contains([':', '\\', '/'])
    }
}

/// The folder that holds one folder per installed module.
#[derive(Clone)]
pub struct Shelf {
    folder: PathBuf,
}

impl Shelf {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
    }

    pub fn of(&self, id: &str) -> PathBuf {
        self.folder.join(id)
    }

    // A dot cannot start an id, so these never meet a module.
    fn incoming(&self, id: &str) -> PathBuf {
        self.folder.join(format!(".new-{id}"))
    }

    fn outgoing(&self, id: &str) -> PathBuf {
        self.folder.join(format!(".old-{id}"))
    }

    /// The installed modules, in alphabetical order.
    pub fn installed(&self) -> Vec<Manifest> {
        let Ok(entries) = fs::read_dir(&self.folder) else {
            return Vec::new();
        };
        let mut found: Vec<Manifest> = entries
            .flatten()
            .filter_map(|entry| {
                let manifest = read_manifest(&entry.path())?;
                (entry.file_name() == OsStr::new(&manifest.id)).then_some(manifest)
            })
            .collect();
        found.sort_by(|a, b| a.id.cmp(&b.id));
        found
    }

    /// Finishes or undoes what an interrupted installation left behind.
    pub fn tidy(&self) {
        for entry in fs::read_dir(&self.folder).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if let Some(id) = name.strip_prefix(".old-") {
                if !self.of(id).exists() && read_manifest(&entry.path()).is_some() {
                    let _ = fs::rename(entry.path(), self.of(id));
                    continue;
                }
            } else if !name.starts_with(".new-") {
                continue;
            }
            let _ = fs::remove_dir_all(entry.path());
        }
    }

    /// Unpacks a module beside the one in place. The package must hold what was announced.
    pub fn unpack(&self, package: &[u8], id: &str, version: &str) -> Result<(), Problem> {
        let folder = self.incoming(id);
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).map_err(|_| Problem::Files)?;
        let unpacked = zip::ZipArchive::new(Cursor::new(package))
            .and_then(|mut archive| archive.extract(&folder))
            .is_ok();
        let announced = read_manifest(&folder).is_some_and(|manifest| {
            manifest.id == id && manifest.version == version && folder.join(&manifest.exe).is_file()
        });
        if unpacked && announced {
            return Ok(());
        }
        let _ = fs::remove_dir_all(&folder);
        // A package that opens but holds something else was not published for this module.
        Err(if unpacked {
            Problem::Signature
        } else {
            Problem::Files
        })
    }

    /// Puts the unpacked module in place of the previous one, which comes back if that fails.
    pub fn swap(&self, id: &str) -> Result<(), Problem> {
        let (place, incoming, outgoing) = (self.of(id), self.incoming(id), self.outgoing(id));
        let _ = fs::remove_dir_all(&outgoing);
        if place.exists() {
            patiently(|| fs::rename(&place, &outgoing)).map_err(|_| Problem::Files)?;
        }
        if patiently(|| fs::rename(&incoming, &place)).is_err() {
            let _ = fs::rename(&outgoing, &place);
            let _ = fs::remove_dir_all(&incoming);
            return Err(Problem::Files);
        }
        let _ = fs::remove_dir_all(&outgoing);
        Ok(())
    }

    /// Removes the program of a module. What it saved is kept elsewhere.
    pub fn remove(&self, id: &str) -> Result<(), Problem> {
        // Renamed first, so a file still in use cannot leave half a module behind.
        let outgoing = self.outgoing(id);
        let _ = fs::remove_dir_all(&outgoing);
        patiently(|| fs::rename(self.of(id), &outgoing)).map_err(|_| Problem::Files)?;
        // What is left has no manifest any more, or goes at the next start.
        let _ = fs::remove_file(outgoing.join(MANIFEST));
        let _ = fs::remove_dir_all(&outgoing);
        Ok(())
    }
}

fn read_manifest(folder: &Path) -> Option<Manifest> {
    let bytes = fs::read(folder.join(MANIFEST)).ok()?;
    let manifest: Manifest = serde_json::from_slice(&bytes).ok()?;
    manifest.is_sound().then_some(manifest)
}

/// Windows and antivirus programs hold on to files for a moment after a program closes.
fn patiently(mut action: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    let mut result = action();
    for _ in 0..20 {
        if result.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
        result = action();
    }
    result
}

/// What a running module reports.
pub enum Report {
    Said(ToHub),
    Ended,
}

/// The program of a module, started by Dendro.
pub struct Program {
    /// Tells apart two programs of the same module, since the first may still speak as it closes.
    pub run: u64,
    pub started: Instant,
    /// The page is loaded.
    pub ready: bool,
    /// Work in progress that closing would lose.
    pub busy: bool,
    /// When the module has to have answered, if something is expected from it.
    pub deadline: Option<Instant>,
    /// Requests to show the window that have not been answered.
    shows: u32,
    /// Actions chosen before the page was ready.
    waiting: Vec<ToModule>,
    child: Arc<SharedChild>,
    input: mpsc::Sender<ToModule>,
}

impl Program {
    pub fn start(
        folder: &Path,
        manifest: &Manifest,
        run: u64,
        report: impl Fn(Report) + Clone + Send + 'static,
    ) -> io::Result<Self> {
        let mut command = Command::new(folder.join(&manifest.exe));
        command
            .arg(HUB_ARGUMENT)
            // The current folder of a program cannot be renamed, which an update has to do.
            .current_dir(folder.parent().unwrap_or(folder))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let child = Arc::new(SharedChild::spawn(&mut command)?);
        let (Some(mut stdin), Some(stdout)) = (child.take_stdin(), child.take_stdout()) else {
            let _ = child.kill();
            return Err(io::ErrorKind::BrokenPipe.into());
        };

        // Each direction has its thread: a module that stops reading never holds Dendro back.
        let (input, messages) = mpsc::channel::<ToModule>();
        std::thread::spawn(move || {
            for message in messages {
                let Ok(mut line) = serde_json::to_vec(&message) else {
                    continue;
                };
                line.push(b'\n');
                if stdin.write_all(&line).and_then(|()| stdin.flush()).is_err() {
                    break;
                }
            }
        });
        let said = report.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if let Ok(message) = serde_json::from_str(&line) {
                    said(Report::Said(message));
                }
            }
        });
        // The end of the output is not the end of the program: what it started may hold it open.
        let ended = Arc::clone(&child);
        std::thread::spawn(move || {
            let _ = ended.wait();
            report(Report::Ended);
        });

        Ok(Self {
            run,
            started: Instant::now(),
            ready: false,
            busy: false,
            deadline: Some(Instant::now() + START),
            shows: 0,
            waiting: Vec::new(),
            child,
            input,
        })
    }

    pub fn send(&self, message: ToModule) {
        let _ = self.input.send(message);
    }

    /// Sends an action once the page can receive it.
    pub fn act(&mut self, action: ToModule) {
        if self.ready {
            self.send(action);
        } else {
            self.waiting.push(action);
        }
    }

    pub fn is_ready(&mut self) {
        self.ready = true;
        self.deadline = None;
        for action in std::mem::take(&mut self.waiting) {
            self.send(action);
        }
    }

    pub fn show(&mut self, place: Option<Place>, from: Option<String>) {
        self.shows += 1;
        self.deadline = Some(Instant::now() + SHOW);
        self.send(ToModule::Show { place, from });
    }

    /// The window is on screen. Returns whether Dendro had asked for it.
    pub fn is_shown(&mut self) -> bool {
        let asked = self.shows > 0;
        self.shows = self.shows.saturating_sub(1);
        if self.shows == 0 && self.ready {
            self.deadline = None;
        }
        asked
    }

    /// Asks the program to close and waits for it, then ends it if it does not.
    pub fn stop(self) {
        self.send(ToModule::Quit);
        let limit = Instant::now() + STOP;
        while Instant::now() < limit {
            if !matches!(self.child.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(id: &str, version: &str) -> String {
        format!(
            r#"{{"id":"{id}","version":"{version}","protocol":1,"exe":"Module.exe",
            "fr":{{"title":"T","tag":"t","body":"b"}},"en":{{"title":"T","tag":"t","body":"b"}}}}"#
        )
    }

    fn package(files: &[(&str, &str)]) -> Vec<u8> {
        let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, content) in files {
            archive
                .start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            archive.write_all(content.as_bytes()).unwrap();
        }
        archive.finish().unwrap().into_inner()
    }

    fn shelf() -> (tempfile::TempDir, Shelf) {
        let folder = tempfile::tempdir().unwrap();
        let shelf = Shelf::new(folder.path().join("modules"));
        (folder, shelf)
    }

    fn names(shelf: &Shelf) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&shelf.folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_module_is_installed_replaced_then_removed() {
        let (_folder, shelf) = shelf();
        assert!(shelf.installed().is_empty());
        for version in ["1.0.0", "1.1.0"] {
            let package = package(&[
                ("module.json", &manifest("capture", version)),
                ("Module.exe", version),
                ("licences/notice.txt", "text"),
            ]);
            shelf.unpack(&package, "capture", version).unwrap();
            shelf.swap("capture").unwrap();
            let installed = shelf.installed();
            assert_eq!(installed.len(), 1);
            assert_eq!(installed[0].version, version);
            assert_eq!(names(&shelf), ["capture"]);
        }
        let exe = shelf.of("capture").join("Module.exe");
        assert_eq!(fs::read_to_string(exe).unwrap(), "1.1.0");
        shelf.remove("capture").unwrap();
        assert!(names(&shelf).is_empty());
    }

    #[test]
    fn a_package_must_hold_what_was_announced() {
        let (_folder, shelf) = shelf();
        let program = ("Module.exe", "x");
        let other_id = manifest("other", "1.0.0");
        let other_version = manifest("capture", "0.9.0");
        let right = manifest("capture", "1.0.0");
        for files in [
            vec![("module.json", other_id.as_str()), program],
            vec![("module.json", other_version.as_str()), program],
            vec![("module.json", right.as_str())],
            vec![program],
        ] {
            assert_eq!(
                shelf.unpack(&package(&files), "capture", "1.0.0"),
                Err(Problem::Signature)
            );
        }
        assert_eq!(
            shelf.unpack(b"not an archive", "capture", "1.0.0"),
            Err(Problem::Files)
        );
        assert!(names(&shelf).is_empty());
    }

    #[test]
    fn a_package_cannot_write_outside_its_folder() {
        let (folder, shelf) = shelf();
        let right = manifest("capture", "1.0.0");
        let package = package(&[
            ("module.json", &right),
            ("Module.exe", "x"),
            ("../../outside.txt", "x"),
        ]);
        let _ = shelf.unpack(&package, "capture", "1.0.0");
        assert!(!folder.path().join("outside.txt").exists());
        assert!(!folder.path().join("modules/outside.txt").exists());
    }

    #[test]
    fn an_interrupted_installation_is_undone() {
        let (_folder, shelf) = shelf();
        let old = shelf.outgoing("capture");
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join(MANIFEST), manifest("capture", "1.0.0")).unwrap();
        fs::create_dir_all(shelf.incoming("capture")).unwrap();
        shelf.tidy();
        assert_eq!(names(&shelf), ["capture"]);
        assert_eq!(shelf.installed()[0].version, "1.0.0");
    }

    #[test]
    fn a_manifest_cannot_name_a_path() {
        let sound = |id: &str, exe: &str| {
            let mut manifest: Manifest = serde_json::from_str(&manifest("x", "1.0.0")).unwrap();
            manifest.id = id.into();
            manifest.exe = exe.into();
            manifest.is_sound()
        };
        assert!(sound("capture", "DendroCapture.exe"));
        for id in [
            "", "..", "../x", "a/b", "a\\b", "C:", ".new-x", "-x", "Capture",
        ] {
            assert!(!sound(id, "Module.exe"), "{id}");
        }
        for exe in ["", "..", "../cmd.exe", "C:\\cmd.exe", "a/b.exe", "a\\b.exe"] {
            assert!(!sound("capture", exe), "{exe}");
        }
    }
}
