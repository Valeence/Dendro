//! What the page can ask. It never receives a key, and never chooses a path of this PC.

use std::{
    future::Future,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use serde::Serialize;
use tauri::{ipc, AppHandle, DragDropEvent, Emitter, Manager, State as Managed, WebviewWindow};
use tokio_util::sync::CancellationToken;
use zeroize::Zeroizing;

use crate::{
    files::{self, Conflict, Listing, Offer, Transfer},
    identity,
    monitor::{self, Metrics},
    names, power, road, secrets,
    session::{self, locked, Session, PORT},
    store::{self, Mac},
    wireguard::Config,
    Result,
};

const STATE_EVENT: &str = "remote-state";
const DRAG_EVENT: &str = "remote-drag";

/// A Mac takes a few seconds to wake up and join the network.
const WAKE_TRIES: u32 = 12;
const WAKE_PAUSE: Duration = Duration::from_secs(4);

#[derive(Clone, Serialize)]
struct Shown {
    name: String,
    address: String,
    user: String,
    fingerprint: String,
    wakes: bool,
    /// Where it is reached from outside.
    outside: Option<String>,
}

#[derive(Clone, Serialize)]
pub struct State {
    mac: Option<Shown>,
    connected: bool,
    /// Through WireGuard.
    outside: bool,
    /// The connection was lost without anybody asking for it.
    lost: bool,
}

#[derive(Default)]
struct Inner {
    mac: Option<Mac>,
    session: Option<Arc<Session>>,
    lost: bool,
    /// Ends the attempt under way.
    attempt: CancellationToken,
    /// The files of this PC the user chose or dropped, until they are sent.
    chosen: Vec<PathBuf>,
    /// The WireGuard file the user chose, until the address of the Mac is confirmed.
    config: Option<Config>,
}

pub struct Remote {
    folder: PathBuf,
    inner: Mutex<Inner>,
}

impl Remote {
    pub fn new(folder: PathBuf) -> Self {
        Self {
            inner: Mutex::new(Inner {
                mac: Mac::load(&folder),
                ..Inner::default()
            }),
            folder,
        }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    fn state(&self) -> State {
        let inner = locked(&self.inner);
        let session = inner.session.as_ref().filter(|session| session.is_open());
        State {
            mac: inner.mac.as_ref().map(|mac| Shown {
                name: mac.name.clone(),
                address: mac.address.clone(),
                user: mac.user.clone(),
                fingerprint: mac.fingerprint.clone(),
                wakes: mac.wake.is_some(),
                outside: mac.outside.as_ref().map(|outside| outside.endpoint.clone()),
            }),
            connected: session.is_some(),
            outside: session.is_some_and(|session| session.outside),
            lost: inner.lost,
        }
    }

    fn mac(&self) -> Result<Mac> {
        locked(&self.inner).mac.clone().ok_or("closed")
    }

    pub fn session(&self) -> Result<Arc<Session>> {
        locked(&self.inner)
            .session
            .clone()
            .filter(|session| session.is_open())
            .ok_or("closed")
    }

    fn keep(&self, mac: Mac) -> Result<()> {
        mac.save(&self.folder).map_err(|_| "settings")?;
        locked(&self.inner).mac = Some(mac);
        Ok(())
    }

    /// A new attempt takes the place of the previous one, and the user can give up.
    async fn attempt<T>(&self, work: impl Future<Output = Result<T>>) -> Result<T> {
        let stop = CancellationToken::new();
        std::mem::replace(&mut locked(&self.inner).attempt, stop.clone()).cancel();
        tokio::select! {
            biased;
            _ = stop.cancelled() => Err("cancelled"),
            done = work => done,
        }
    }

    async fn open(&self, mac: &Mac) -> Result<Session> {
        let key = secrets::key(&self.folder)?;
        let outer = match mac.outside {
            Some(_) => Some(road::Outer {
                helper: std::env::current_exe()
                    .map_err(|_| "helper")?
                    .with_file_name("DendroWireGuard.exe"),
                keys: secrets::wireguard(&self.folder)?,
            }),
            None => None,
        };
        road::open(mac, key, outer).await
    }

    fn take_session(&self) -> Option<Arc<Session>> {
        let mut inner = locked(&self.inner);
        inner.attempt.cancel();
        inner.lost = false;
        inner.session.take()
    }

    /// When Dendro closes. The end of the connection also ends what the Mac was sending.
    pub async fn end(&self) {
        if let Some(session) = self.take_session() {
            session.end().await;
        }
    }
}

fn tell(app: &AppHandle) {
    let _ = app.emit_to("main", STATE_EVENT, app.state::<Remote>().state());
}

/// Keeps the session, and watches for its end.
async fn join(app: &AppHandle, session: Session) {
    let remote = app.state::<Remote>();
    let session = Arc::new(session);
    let old = {
        let mut inner = locked(&remote.inner);
        inner.lost = false;
        inner.session.replace(session.clone())
    };
    if let Some(old) = old {
        old.end().await;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        session.closed().await;
        {
            let remote = app.state::<Remote>();
            let mut inner = locked(&remote.inner);
            // Otherwise the user has left, or connected again.
            let current = inner.session.as_ref();
            if !current.is_some_and(|current| Arc::ptr_eq(current, &session)) {
                return;
            }
            inner.session = None;
            inner.lost = true;
        }
        tell(&app);
        session.end().await;
    });
}

/// Files dropped on the window. The page only learns that there are some.
pub fn dragged(app: &AppHandle, event: &DragDropEvent) {
    let step = match event {
        DragDropEvent::Enter { .. } => "over",
        DragDropEvent::Leave => "out",
        DragDropEvent::Drop { paths, .. } => {
            locked(&app.state::<Remote>().inner)
                .chosen
                .clone_from(paths);
            "drop"
        }
        _ => return,
    };
    let _ = app.emit_to("main", DRAG_EVENT, step);
}

#[tauri::command]
pub fn remote_state(remote: Managed<'_, Remote>) -> State {
    remote.state()
}

/// The command to paste on the Mac.
#[tauri::command(async)]
pub fn remote_invite(remote: Managed<'_, Remote>, french: bool) -> Result<String> {
    let entry = identity::entry(&secrets::key_or_new(&remote.folder)?)?;
    Ok(identity::command(&entry, french))
}

/// The fingerprint of a Mac to add, which its owner compares with the one it shows.
#[tauri::command]
pub async fn remote_look(remote: Managed<'_, Remote>, address: String) -> Result<String> {
    if !store::is_address(&address) {
        return Err("unknown");
    }
    remote
        .attempt(async { session::probe(session::reach(&address, PORT).await?).await })
        .await
}

/// Adds the Mac whose fingerprint was confirmed, once it has let this PC in. With the password of
/// the Mac, the key of this PC is left there first.
#[tauri::command]
pub async fn remote_add(
    app: AppHandle,
    remote: Managed<'_, Remote>,
    address: String,
    user: String,
    fingerprint: String,
    password: Option<String>,
) -> Result<State> {
    if !store::is_address(&address)
        || !store::is_user(&user)
        || !identity::is_fingerprint(&fingerprint)
    {
        return Err("unknown");
    }
    let password = password.map(Zeroizing::new);
    let mac = Mac {
        address,
        user,
        fingerprint,
        name: String::new(),
        host: String::new(),
        wake: None,
        outside: None,
    };
    let session = remote
        .attempt(async {
            if let Some(password) = password {
                let entry = identity::entry(&secrets::key_or_new(&remote.folder)?)?;
                let mut ssh = road::home(&mac).await?;
                session::login_with_password(&mut ssh, &mac.user, password).await?;
                session::script(&ssh, &identity::authorize(&entry)).await?;
                Session::new(ssh, false).end().await;
            }
            remote.open(&mac).await
        })
        .await?;
    remote.keep(mac)?;
    join(&app, session).await;
    Ok(remote.state())
}

#[tauri::command]
pub async fn remote_connect(app: AppHandle, remote: Managed<'_, Remote>) -> Result<State> {
    let mac = remote.mac()?;
    let session = remote.attempt(remote.open(&mac)).await?;
    join(&app, session).await;
    Ok(remote.state())
}

/// Wakes the Mac, then waits for it.
#[tauri::command]
pub async fn remote_wake(app: AppHandle, remote: Managed<'_, Remote>) -> Result<State> {
    let mac = remote.mac()?;
    let wake = mac.wake.ok_or("wake")?;
    let key = secrets::key(&remote.folder)?;
    let session = remote
        .attempt(async {
            for _ in 0..WAKE_TRIES {
                wake.send()?;
                match road::open(&mac, key.clone(), None).await {
                    // It is awake, and waiting longer would not change its answer.
                    Err(problem @ ("key" | "changed")) => return Err(problem),
                    Err(_) => {}
                    session => return session,
                }
                tokio::time::sleep(WAKE_PAUSE).await;
            }
            Err("wake-silent")
        })
        .await?;
    join(&app, session).await;
    Ok(remote.state())
}

/// Also gives up the attempt under way.
#[tauri::command]
pub async fn remote_disconnect(remote: Managed<'_, Remote>) -> Result<State> {
    remote.end().await;
    Ok(remote.state())
}

#[tauri::command]
pub async fn remote_forget(remote: Managed<'_, Remote>) -> Result<State> {
    remote.end().await;
    Mac::forget(&remote.folder).map_err(|_| "settings")?;
    secrets::forget(&remote.folder).map_err(|_| "settings")?;
    *locked(&remote.inner) = Inner::default();
    Ok(remote.state())
}

#[tauri::command]
pub async fn remote_metrics(app: AppHandle, remote: Managed<'_, Remote>) -> Result<Metrics> {
    let metrics = monitor::read(&remote.session()?.ssh).await?;
    let known = remote.mac()?;
    let mut mac = known.clone();
    mac.name.clone_from(&metrics.name);
    // What was learnt stays when it cannot be read again, from outside for instance.
    if !metrics.host.is_empty() {
        mac.host.clone_from(&metrics.host);
    }
    mac.wake = metrics.wake.or(mac.wake);
    if mac != known {
        remote.keep(mac)?;
        tell(&app);
    }
    Ok(metrics)
}

#[tauri::command]
pub async fn remote_power(
    remote: Managed<'_, Remote>,
    action: power::Action,
    password: String,
) -> Result<()> {
    let password = Zeroizing::new(password);
    let session = remote.session()?;
    if locked(&session.transfer).is_some() {
        return Err("transfer");
    }
    power::ask(&session, action, password).await
}

#[tauri::command]
pub async fn remote_list(remote: Managed<'_, Remote>, folder: String) -> Result<Listing> {
    files::list(remote.session()?.files().await?, &folder).await
}

#[tauri::command]
pub async fn remote_make_folder(
    remote: Managed<'_, Remote>,
    folder: String,
    name: String,
) -> Result<()> {
    files::make_folder(remote.session()?.files().await?, &folder, &name).await
}

#[tauri::command]
pub async fn remote_rename(
    remote: Managed<'_, Remote>,
    folder: String,
    name: String,
    next: String,
) -> Result<()> {
    files::rename(remote.session()?.files().await?, &folder, &name, &next).await
}

#[tauri::command]
pub async fn remote_delete(
    remote: Managed<'_, Remote>,
    folder: String,
    name: String,
) -> Result<()> {
    files::delete(remote.session()?.files().await?, &folder, &name).await
}

/// What sending the files just dropped, or chosen now, would do. `None` when none was chosen.
#[tauri::command]
pub async fn remote_offer(
    window: WebviewWindow,
    remote: Managed<'_, Remote>,
    folder: String,
    dropped: bool,
) -> Result<Option<Vec<Offer>>> {
    let session = remote.session()?;
    if !dropped {
        let dialog = rfd::AsyncFileDialog::new().set_parent(&window);
        let Some(files) = dialog.pick_files().await else {
            return Ok(None);
        };
        locked(&remote.inner).chosen = files.iter().map(|file| file.path().into()).collect();
    }
    let chosen = locked(&remote.inner).chosen.clone();
    files::offer(session.files().await?, &folder, &chosen)
        .await
        .map(Some)
}

#[derive(Clone, Serialize)]
pub struct Progress {
    /// Which file, from 0.
    file: usize,
    done: u64,
    total: u64,
}

/// Sends the files of the last offer.
#[tauri::command]
pub async fn remote_send(
    remote: Managed<'_, Remote>,
    folder: String,
    conflict: Conflict,
    progress: ipc::Channel<Progress>,
) -> Result<()> {
    let session = remote.session()?;
    let transfer = Transfer::start(&session)?;
    let chosen = std::mem::take(&mut locked(&remote.inner).chosen);
    let sftp = session.files().await?;
    for (file, path) in chosen.iter().enumerate() {
        let report = |done, total| {
            let _ = progress.send(Progress { file, done, total });
        };
        files::send(sftp, &folder, path, conflict, &transfer.stop, &report).await?;
    }
    Ok(())
}

/// Returns false when no place was chosen for the file.
#[tauri::command]
pub async fn remote_receive(
    window: WebviewWindow,
    remote: Managed<'_, Remote>,
    folder: String,
    name: String,
    progress: ipc::Channel<Progress>,
) -> Result<bool> {
    let session = remote.session()?;
    let mut dialog = rfd::AsyncFileDialog::new()
        .set_parent(&window)
        .set_file_name(names::for_windows(&name));
    if let Ok(downloads) = window.path().download_dir() {
        dialog = dialog.set_directory(downloads);
    }
    let Some(to) = dialog.save_file().await else {
        return Ok(false);
    };
    let transfer = Transfer::start(&session)?;
    let report = |done, total| {
        let _ = progress.send(Progress {
            file: 0,
            done,
            total,
        });
    };
    let sftp = session.files().await?;
    files::receive(sftp, &folder, &name, to.path(), &transfer.stop, &report).await?;
    Ok(true)
}

#[tauri::command]
pub fn remote_transfer_stop(remote: Managed<'_, Remote>) {
    if let Ok(session) = remote.session() {
        if let Some(stop) = &*locked(&session.transfer) {
            stop.cancel();
        }
    }
}

#[derive(Serialize)]
pub struct Way {
    endpoint: String,
    /// The address of the Mac, when the file is enough to guess it.
    target: String,
}

/// Lets the user choose a WireGuard file. The page learns where it leads, never its keys.
#[tauri::command]
pub async fn remote_outside_pick(
    window: WebviewWindow,
    remote: Managed<'_, Remote>,
) -> Result<Option<Way>> {
    const MOST: u64 = 64 * 1024;
    let mac = remote.mac()?;
    let dialog = rfd::AsyncFileDialog::new()
        .set_parent(&window)
        .add_filter("WireGuard", &["conf"]);
    let Some(file) = dialog.pick_file().await else {
        return Ok(None);
    };
    let about = tokio::fs::metadata(file.path())
        .await
        .map_err(|_| "local")?;
    if about.len() > MOST {
        return Err("config");
    }
    let read = tokio::fs::read(file.path()).await.map_err(|_| "local")?;
    let read = Zeroizing::new(read);
    let config = Config::parse(std::str::from_utf8(&read).map_err(|_| "config")?)?;
    let way = Way {
        endpoint: config.endpoint.clone(),
        target: config
            .guess(&mac.address)
            .map(|ip| ip.to_string())
            .unwrap_or_default(),
    };
    locked(&remote.inner).config = Some(config);
    Ok(Some(way))
}

#[tauri::command(async)]
pub fn remote_outside_keep(remote: Managed<'_, Remote>, target: String) -> Result<State> {
    let mut mac = remote.mac()?;
    let config = locked(&remote.inner).config.take().ok_or("config")?;
    let kept = config.to(&target).and_then(|(outside, keys)| {
        secrets::keep_wireguard(&remote.folder, keys)?;
        mac.outside = Some(outside);
        remote.keep(mac)
    });
    if kept.is_err() {
        // The user can correct the address without choosing the file again.
        locked(&remote.inner).config = Some(config);
    }
    kept.map(|()| remote.state())
}

#[tauri::command(async)]
pub fn remote_outside_forget(remote: Managed<'_, Remote>) -> Result<State> {
    let mut mac = remote.mac()?;
    mac.outside = None;
    remote.keep(mac)?;
    secrets::forget_wireguard(&remote.folder).map_err(|_| "settings")?;
    Ok(remote.state())
}
