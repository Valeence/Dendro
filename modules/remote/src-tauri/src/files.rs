//! The files of the Mac, through SFTP only: no name ever goes through a shell.

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use russh_sftp::{
    client::{error::Error, SftpSession},
    protocol::{OpenFlags, StatusCode},
};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio_util::sync::CancellationToken;

use crate::{
    names::{child, is_folder, is_name, numbered},
    session::{self, locked, Session},
    Result,
};

/// Beyond that, a list is of no use to anybody.
const MOST: usize = 5000;

#[derive(Debug, Serialize)]
pub struct Entry {
    pub name: String,
    pub folder: bool,
    /// Neither a folder nor a file that can be copied.
    other: bool,
    size: Option<u64>,
    modified: Option<u32>,
}

#[derive(Debug, Serialize)]
pub struct Listing {
    pub path: String,
    home: String,
    pub entries: Vec<Entry>,
    /// How many are not shown, because of their name or their number.
    pub hidden: usize,
}

fn problem(error: Error) -> &'static str {
    match error {
        Error::Status(status) => match status.status_code {
            StatusCode::PermissionDenied => "permission",
            StatusCode::NoSuchFile => "missing",
            _ => "files",
        },
        Error::Timeout => "slow",
        _ => "files",
    }
}

fn path(path: String) -> Result<String> {
    if is_folder(&path) {
        Ok(path)
    } else {
        Err("name")
    }
}

async fn exists(sftp: &SftpSession, path: &str) -> Result<bool> {
    match sftp.symlink_metadata(path).await {
        Ok(_) => Ok(true),
        Err(Error::Status(status)) if status.status_code == StatusCode::NoSuchFile => Ok(false),
        Err(error) => Err(problem(error)),
    }
}

impl Session {
    pub async fn files(&self) -> Result<&SftpSession> {
        self.sftp
            .get_or_try_init(|| async {
                let mut channel = self.ssh.channel_open_session().await.map_err(|_| "files")?;
                channel
                    .request_subsystem(true, "sftp")
                    .await
                    .map_err(|_| "files")?;
                session::accepted(&mut channel).await.map_err(|_| "files")?;
                let sftp = SftpSession::new(channel.into_stream())
                    .await
                    .map_err(problem)?;
                sftp.set_timeout(18);
                Ok(sftp)
            })
            .await
    }
}

/// An empty folder stands for the one of the user.
pub async fn list(sftp: &SftpSession, folder: &str) -> Result<Listing> {
    if !folder.is_empty() && !is_folder(folder) {
        return Err("name");
    }
    let home = path(sftp.canonicalize(".").await.map_err(problem)?)?;
    let folder = if folder.is_empty() {
        home.clone()
    } else {
        path(sftp.canonicalize(folder).await.map_err(problem)?)?
    };
    let mut entries = Vec::new();
    let mut hidden = 0;
    let mut links = 0;
    for found in sftp.read_dir(&folder).await.map_err(problem)? {
        let name = found.file_name();
        if !is_name(&name) || entries.len() >= MOST {
            hidden += 1;
            continue;
        }
        let mut about = found.metadata();
        if about.is_symlink() && links < 50 {
            links += 1;
            // Shown as what it leads to.
            if let Ok(target) = sftp.metadata(child(&folder, &name)?).await {
                about = target;
            }
        }
        entries.push(Entry {
            name,
            folder: about.is_dir(),
            other: !about.is_dir() && !about.is_regular(),
            size: about.size.filter(|_| about.is_regular()),
            modified: about.mtime,
        });
    }
    Ok(Listing {
        path: folder,
        home,
        entries,
        hidden,
    })
}

pub async fn make_folder(sftp: &SftpSession, folder: &str, name: &str) -> Result<()> {
    let path = child(folder, name)?;
    if exists(sftp, &path).await? {
        return Err("exists");
    }
    sftp.create_dir(path).await.map_err(problem)
}

pub async fn rename(sftp: &SftpSession, folder: &str, name: &str, next: &str) -> Result<()> {
    let (from, to) = (child(folder, name)?, child(folder, next)?);
    // macOS usually sees `photo` and `Photo` as the same file, which can still be renamed.
    if name.to_lowercase() == next.to_lowercase() {
        let mut found = sftp.read_dir(folder).await.map_err(problem)?;
        if found.any(|entry| entry.file_name() == next) {
            return Err("exists");
        }
        return replace(sftp, &from, &to).await;
    }
    if exists(sftp, &to).await? {
        return Err("exists");
    }
    sftp.rename(from, to).await.map_err(problem)
}

/// In one step: whatever happens, one of the two files is there.
async fn replace(sftp: &SftpSession, from: &str, to: &str) -> Result<()> {
    match sftp.posix_rename(from, to).await {
        Ok(true) => Ok(()),
        Ok(false) => Err("files"),
        Err(error) => Err(problem(error)),
    }
}

/// A folder has to be empty, and a link is deleted without what it leads to.
pub async fn delete(sftp: &SftpSession, folder: &str, name: &str) -> Result<()> {
    let path = child(folder, name)?;
    let about = sftp.symlink_metadata(&path).await.map_err(problem)?;
    if about.is_dir() {
        sftp.remove_dir(path)
            .await
            .map_err(|error| match problem(error) {
                "files" => "not-empty",
                other => other,
            })
    } else {
        sftp.remove_file(path).await.map_err(problem)
    }
}

/// What to do when the Mac already has a file with this name.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Conflict {
    /// There was none when the user looked.
    Refuse,
    Replace,
    Both,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Offer {
    pub name: String,
    size: u64,
    pub taken: bool,
}

/// What sending these files would do.
pub async fn offer(sftp: &SftpSession, folder: &str, files: &[PathBuf]) -> Result<Vec<Offer>> {
    let mut offers = Vec::new();
    for file in files {
        let name = name_of(file)?;
        let about = tokio::fs::metadata(file).await.map_err(|_| "local")?;
        if !about.is_file() {
            return Err("folders");
        }
        offers.push(Offer {
            taken: exists(sftp, &child(folder, name)?).await?,
            name: name.into(),
            size: about.len(),
        });
    }
    Ok(offers)
}

fn name_of(file: &Path) -> Result<&str> {
    file.file_name()
        .and_then(|name| name.to_str())
        .ok_or("name")
}

/// The file only takes its name once it is whole. Returns the name it has on the Mac.
pub async fn send(
    sftp: &SftpSession,
    folder: &str,
    file: &Path,
    conflict: Conflict,
    stop: &CancellationToken,
    report: &impl Fn(u64, u64),
) -> Result<String> {
    let mut name = name_of(file)?.to_owned();
    let mut reader = tokio::fs::File::open(file).await.map_err(|_| "local")?;
    let about = reader.metadata().await.map_err(|_| "local")?;
    if !about.is_file() {
        return Err("folders");
    }
    let size = about.len();
    let taken = |name: &str| {
        let path = child(folder, name);
        async move { exists(sftp, &path?).await }
    };
    if conflict == Conflict::Refuse && taken(&name).await? {
        return Err("exists");
    }

    let draft = child(folder, &format!(".dendro-{}.part", random()?))?;
    let flags = OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::EXCLUDE;
    let mut writer = sftp.open_with_flags(&draft, flags).await.map_err(problem)?;
    let sent = async {
        let copied = copy(&mut reader, &mut writer, size, stop, &|done| {
            report(done, size)
        })
        .await;
        let closed = writer.close().await;
        copied?;
        closed.map_err(|_| "cut")?;
        if sftp.metadata(&draft).await.map_err(problem)?.size != Some(size) {
            return Err("cut");
        }
        if conflict == Conflict::Both {
            let first = name.clone();
            let mut number = 2;
            while taken(&name).await? {
                if number > 999 {
                    return Err("exists");
                }
                name = numbered(&first, number);
                number += 1;
            }
        }
        let path = child(folder, &name)?;
        if conflict == Conflict::Replace {
            // Only a file takes the place of a file.
            if let Ok(old) = sftp.symlink_metadata(&path).await {
                if old.is_dir() {
                    return Err("exists");
                }
            }
            return replace(sftp, &draft, &path).await;
        }
        if taken(&name).await? {
            return Err("exists");
        }
        sftp.rename(&draft, path).await.map_err(problem)
    }
    .await;
    if let Err(problem) = sent {
        let _ = sftp.remove_file(draft).await;
        return Err(problem);
    }
    Ok(name)
}

/// Windows has already asked before choosing the name of an existing file.
pub async fn receive(
    sftp: &SftpSession,
    folder: &str,
    name: &str,
    to: &Path,
    stop: &CancellationToken,
    report: &impl Fn(u64, u64),
) -> Result<()> {
    let path = child(folder, name)?;
    // A link is followed, but a pipe or a device would never end.
    if !sftp.metadata(&path).await.map_err(problem)?.is_regular() {
        return Err("folders");
    }
    let mut reader = sftp.open(path).await.map_err(problem)?;
    let size = reader.metadata().await.map_err(problem)?;
    let size = size.size.ok_or("files")?;
    let draft = tempfile::Builder::new()
        .prefix(".dendro-")
        .suffix(".part")
        .tempfile_in(to.parent().ok_or("local")?)
        .map_err(|_| "local")?;
    let mut writer = tokio::fs::File::from_std(draft.reopen().map_err(|_| "local")?);
    copy(&mut reader, &mut writer, size, stop, &|done| {
        report(done, size)
    })
    .await?;
    writer.sync_all().await.map_err(|_| "local")?;
    drop(writer);
    let _ = reader.close().await;
    draft.persist(to).map_err(|_| "local")?;
    Ok(())
}

async fn copy(
    reader: &mut (impl AsyncRead + Unpin),
    writer: &mut (impl AsyncWrite + Unpin),
    size: u64,
    stop: &CancellationToken,
    report: &impl Fn(u64),
) -> Result<()> {
    let mut buffer = vec![0; 128 * 1024];
    let mut done = 0;
    let mut told = Instant::now();
    report(0);
    loop {
        let read = tokio::select! {
            biased;
            _ = stop.cancelled() => return Err("cancelled"),
            read = reader.read(&mut buffer) => read.map_err(|_| "cut")?,
        };
        if read == 0 {
            break;
        }
        done += read as u64;
        // It changed while it was copied, or its size was a lie.
        if done > size {
            return Err("cut");
        }
        tokio::select! {
            biased;
            _ = stop.cancelled() => return Err("cancelled"),
            written = writer.write_all(&buffer[..read]) => written.map_err(|_| "cut")?,
        }
        if told.elapsed() >= Duration::from_millis(100) {
            told = Instant::now();
            report(done);
        }
    }
    writer.flush().await.map_err(|_| "cut")?;
    if done != size {
        return Err("cut");
    }
    if stop.is_cancelled() {
        return Err("cancelled");
    }
    report(done);
    Ok(())
}

fn random() -> Result<String> {
    let mut bytes = [0; 8];
    getrandom::fill(&mut bytes).map_err(|_| "local")?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// The only copy under way on a session. Dropped, it lets the next one start.
pub struct Transfer<'a> {
    session: &'a Session,
    pub stop: CancellationToken,
}

impl<'a> Transfer<'a> {
    pub fn start(session: &'a Session) -> Result<Self> {
        let mut slot = locked(&session.transfer);
        if slot.is_some() {
            return Err("transfer");
        }
        let stop = session.stop.child_token();
        *slot = Some(stop.clone());
        Ok(Self { session, stop })
    }
}

impl Drop for Transfer<'_> {
    fn drop(&mut self) {
        locked(&self.session.transfer).take();
    }
}
