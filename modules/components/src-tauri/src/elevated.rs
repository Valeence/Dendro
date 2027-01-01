//! The side of the module that runs as administrator, for one operation, then ends.
//!
//! Any program of the user could start it, or change what it is asked. So it believes nothing but
//! the shape of the request: it asks Windows, Windows Update and ASUS again, and only acts when what
//! it finds itself has the very key that was confirmed. The worst a changed request can do is to
//! pick another driver that is offered for this PC and that the rules allow.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::ptr::null_mut;

use sha2::{Digest, Sha256};
use windows_sys::w;
use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::CreateDirectoryW;
use windows_sys::Win32::System::LibraryLoader::{
    SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32,
};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
use windows_sys::Win32::UI::Shell::IsUserAnAdmin;

use crate::policy::{Candidate, Scan};
use crate::realtek::package::Prepared;
use crate::realtek::{self, Package};
use crate::sources::{asus, Sites};
use crate::system::{backup_folder, system_folder, wide};
use crate::transaction::{self, Engine, Progress, Report, Request, Status, Step, Task};
use crate::wua::Session;
use crate::{devices, games, parts, web};

pub const PROGRESS_FILE: &str = "progress.txt";
/// Where the packages of ASUS are, until the end of the operation.
const PACKAGES: &str = "Packages";

/// An INF is a small text file.
const LARGEST_INF: u64 = 32 * 1024 * 1024;

/// Does what the arguments ask and gives the exit code that says how it went.
pub fn run(arguments: &[String]) -> u32 {
    let refused = Report::failure(Status::Admin);
    let Some(request) = Request::parse(arguments) else {
        return refused.encode();
    };
    let ready = unsafe {
        IsUserAnAdmin() != 0 && SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) != 0
    };
    let Some(folder) = Folder::create(&request.folder).filter(|_| ready) else {
        return refused.encode();
    };
    folder.tell(Progress::new(Step::Checking));
    let mut report = if games::running() {
        Report::failure(Status::Game)
    } else {
        match &request.task {
            Task::Install(keys) => install(&folder, keys),
            Task::Return(key) => go_back(&folder, key),
        }
    };
    // Copies can be large, and are of no use when no driver was touched.
    report.backup &= report.may_have_changed();
    folder.close(report.backup);
    report.encode()
}

/// Where this operation keeps the drivers from before. Only administrators can write there, so
/// nobody can change them until they are needed.
struct Folder(PathBuf);

impl Folder {
    /// Refuses a folder that already exists, which someone else would have prepared.
    fn create(token: &str) -> Option<Self> {
        let path = backup_folder(token)?;
        let mut descriptor = null_mut();
        let created = unsafe {
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(
                w!("O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1200a9;;;BU)"),
                SDDL_REVISION_1,
                &mut descriptor,
                null_mut(),
            ) == 0
            {
                return None;
            }
            let security = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: descriptor,
                bInheritHandle: 0,
            };
            let created = CreateDirectoryW(wide(&path).as_ptr(), &security);
            LocalFree(descriptor);
            created
        };
        (created != 0).then_some(Self(path))
    }

    /// Only shown to the user. The result travels as the exit code.
    fn tell(&self, progress: Progress) {
        let _ = fs::write(self.0.join(PROGRESS_FILE), progress.encode());
    }

    /// Copies the packages of these drivers out of Windows and checks they are all there.
    fn back_up(&self, packages: &[String]) -> bool {
        let Some(system) = system_folder() else {
            return false;
        };
        let destination = self.0.join("Drivers");
        if packages.is_empty() || fs::create_dir(&destination).is_err() {
            return false;
        }
        let exported = packages.iter().all(|inf| {
            Command::new(system.join("pnputil.exe"))
                .current_dir(&system)
                .arg("/export-driver")
                .arg(inf)
                .arg(&destination)
                .creation_flags(CREATE_NO_WINDOW)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|status| status.success())
        });
        let originals: Option<Vec<_>> = packages
            .iter()
            .map(|inf| devices::stored_inf(inf))
            .collect();
        exported && originals.is_some_and(|originals| holds_all(&destination, &originals))
    }

    fn close(self, keep: bool) {
        if keep {
            let _ = fs::remove_dir_all(self.0.join(PACKAGES));
            let _ = fs::remove_file(self.0.join(PROGRESS_FILE));
        } else {
            let _ = fs::remove_dir_all(self.0);
        }
    }
}

fn hash(file: &Path) -> io::Result<[u8; 32]> {
    let mut file = File::open(file)?;
    if file.metadata()?.len() > LARGEST_INF {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut data = Vec::new();
    io::Read::read_to_end(&mut file, &mut data)?;
    Ok(Sha256::digest(data).into())
}

/// PnPUtil can say it worked without having copied everything, so the copies are compared with the
/// originals before any driver is replaced.
fn holds_all(folder: &Path, originals: &[PathBuf]) -> bool {
    fn collect(folder: &Path, found: &mut BTreeSet<[u8; 32]>) -> io::Result<()> {
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                collect(&path, found)?;
            } else if path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("inf"))
            {
                found.insert(hash(&path)?);
            }
        }
        Ok(())
    }
    let mut found = BTreeSet::new();
    collect(folder, &mut found).is_ok()
        && originals
            .iter()
            .all(|original| hash(original).is_ok_and(|hash| found.contains(&hash)))
}

struct Windows<'a> {
    session: Session,
    folder: &'a Folder,
    scan: &'a Scan,
    /// Those of ASUS, whose offers come after those of Windows Update.
    packages: Vec<(Package, Option<Prepared>)>,
}

impl Windows<'_> {
    /// The place of an offer among the packages of ASUS, if it is one.
    fn package(&self, index: usize) -> Option<usize> {
        index.checked_sub(self.scan.offers.len() - self.packages.len())
    }
}

impl Engine for Windows<'_> {
    fn tell(&mut self, progress: Progress) {
        self.folder.tell(progress);
    }
    fn playing(&mut self) -> bool {
        games::running()
    }
    fn ready(&mut self) -> bool {
        self.session.ready()
    }
    fn current(&mut self, index: usize, key: &str) -> bool {
        if self.package(index).is_none() {
            return self.session.current(index, key);
        }
        let offer = self.scan.offers[index].offer.clone();
        devices::present().is_some_and(|devices| {
            let candidate = Candidate::assess(offer, &devices);
            candidate.allowed() && candidate.key == key
        })
    }
    fn backup(&mut self, packages: &[String]) -> bool {
        self.folder.back_up(packages)
    }
    fn download(&mut self, index: usize) -> bool {
        let Some(place) = self.package(index) else {
            return self.session.download(index).unwrap_or(false);
        };
        let Some(device) = self.scan.device_of(index) else {
            return false;
        };
        let folder = self.folder.0.join(PACKAGES).join(place.to_string());
        let (package, prepared) = &mut self.packages[place];
        *prepared = Prepared::new(package, device, &folder);
        prepared.is_some()
    }
    fn install(&mut self, index: usize) -> (bool, bool) {
        let Some(place) = self.package(index) else {
            return self.session.install(index).unwrap_or((false, false));
        };
        match (&self.packages[place].1, self.scan.device_of(index)) {
            (Some(prepared), Some(device)) => prepared.install(device),
            _ => (false, false),
        }
    }
}

fn install(folder: &Folder, keys: &[String]) -> Report {
    let found = Session::open().and_then(|mut session| {
        let scan = session.search()?;
        Ok((session, scan))
    });
    let Ok((session, mut scan)) = found else {
        return Report::failure(Status::Search);
    };
    if scan.partial {
        return Report::failure(Status::Search);
    }
    if scan.restart {
        return Report::failure(Status::Busy);
    }
    // ASUS is only asked when Windows Update does not have everything.
    let packages = if scan.plan(keys).is_none() {
        add_packages(&mut scan)
    } else {
        Vec::new()
    };
    let mut engine = Windows {
        session,
        folder,
        scan: &scan,
        packages: packages.into_iter().map(|one| (one, None)).collect(),
    };
    transaction::install(&mut engine, &scan, keys)
}

fn add_packages(scan: &mut Scan) -> Vec<Package> {
    let (files, model) = {
        let pc = parts::pc(&scan.devices);
        if !realtek::is_known(&pc) {
            return Vec::new();
        }
        (asus::all(&pc, &Sites::new(&web::read)), pc.model)
    };
    realtek::add(scan, &files, &model)
}

fn go_back(folder: &Folder, key: &str) -> Report {
    let all = devices::present().unwrap_or_default();
    let mut matching = all
        .iter()
        .filter(|device| device.can_go_back() && device.fingerprint() == key);
    let (Some(device), None) = (matching.next(), matching.next()) else {
        return Report::failure(Status::Changed);
    };
    let Some(inf) = device.oem() else {
        return Report::failure(Status::Changed);
    };
    let Some(session) = Session::open().ok().filter(Session::ready) else {
        return Report::failure(Status::Busy);
    };
    folder.tell(Progress::new(Step::Backup));
    if !folder.back_up(&[inf]) {
        return Report::failure(Status::Backup);
    }
    let result = if games::running() {
        Err(Status::Game)
    } else if !session.ready() {
        Err(Status::Busy)
    } else {
        folder.tell(Progress::new(Step::Install));
        devices::go_back(device)
    };
    match result {
        Ok(restart) => Report {
            status: if restart {
                Status::Restart
            } else {
                Status::Done
            },
            done: 1,
            backup: true,
            restart,
            culprit: None,
        },
        Err(status) => Report {
            backup: true,
            ..Report::failure(status)
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_incomplete_backup_is_noticed() {
        let folder = tempfile::tempdir().unwrap();
        let copies = folder.path().join("copies");
        let inside = copies.join("network");
        fs::create_dir_all(&inside).unwrap();
        let originals = [folder.path().join("a.inf"), folder.path().join("b.inf")];
        for (index, original) in originals.iter().enumerate() {
            fs::write(original, [index as u8; 32]).unwrap();
        }
        assert!(!holds_all(&copies, &originals));
        fs::copy(&originals[0], inside.join("net.inf")).unwrap();
        assert!(!holds_all(&copies, &originals));
        fs::copy(&originals[1], inside.join("bluetooth.INF")).unwrap();
        assert!(holds_all(&copies, &originals));
        fs::write(inside.join("bluetooth.INF"), "cut").unwrap();
        assert!(!holds_all(&copies, &originals));
    }
}
