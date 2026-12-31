//! One SSH connection to the Mac. The Mac shows the fingerprint it had on the first day, or nothing
//! is sent to it.

use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};

use russh::{
    client,
    keys::{HashAlg, PrivateKey, PrivateKeyWithHashAlg, PublicKeyOrCertificate},
    Channel, ChannelMsg, Disconnect,
};
use russh_sftp::client::SftpSession;
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::TcpStream,
    sync::OnceCell,
    time::timeout,
};
use tokio_util::sync::CancellationToken;
use zeroize::Zeroizing;

use crate::{screen::Cast, store, terminal::Shell, Result};

pub const PORT: u16 = 22;

const REACH: Duration = Duration::from_secs(4);
const HANDSHAKE: Duration = Duration::from_secs(12);
const LOGIN: Duration = Duration::from_secs(16);
const GOODBYE: Duration = Duration::from_secs(2);

pub fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

pub trait Stream: AsyncRead + AsyncWrite + Unpin + Send + 'static {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send + 'static> Stream for T {}

/// Reads the fingerprint of the Mac and compares it with the expected one.
pub struct Guard {
    expected: Option<String>,
    seen: Arc<Mutex<Option<String>>>,
}

impl client::Handler for Guard {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        presented: &PublicKeyOrCertificate,
    ) -> std::result::Result<bool, Self::Error> {
        let PublicKeyOrCertificate::PublicKey { key, .. } = presented else {
            return Ok(false);
        };
        let seen = key.fingerprint(HashAlg::Sha256).to_string();
        let known = self.expected.as_ref() == Some(&seen);
        *locked(&self.seen) = Some(seen);
        Ok(known)
    }
}

pub type Ssh = client::Handle<Guard>;

/// Opens a connection to a Mac of the local network, by its address or its name.
pub async fn reach(address: &str, port: u16) -> Result<TcpStream> {
    let ips: Vec<Ipv4Addr> = match address.parse() {
        Ok(ip) => vec![ip],
        Err(_) => timeout(REACH, tokio::net::lookup_host((address, port)))
            .await
            .map_err(|_| "unknown")?
            .map_err(|_| "unknown")?
            .filter_map(|found| match found.ip() {
                // A name must not lead out of the home network either.
                IpAddr::V4(ip) if store::is_near(ip) => Some(ip),
                _ => None,
            })
            .take(4)
            .collect(),
    };
    let mut problem = "unknown";
    for ip in ips {
        match timeout(REACH, TcpStream::connect(SocketAddr::from((ip, port)))).await {
            Ok(Ok(stream)) => {
                let _ = stream.set_nodelay(true);
                return Ok(stream);
            }
            Ok(Err(error)) if error.kind() == std::io::ErrorKind::ConnectionRefused => {
                problem = "refused";
            }
            _ => problem = "unreachable",
        }
    }
    Err(problem)
}

/// The fingerprint of a Mac that is not known yet. The connection stops there.
pub async fn probe(stream: impl Stream) -> Result<String> {
    match handshake(stream, None).await {
        (Some(seen), _) => Ok(seen),
        (None, _) => Err("ssh"),
    }
}

pub async fn connect(stream: impl Stream, fingerprint: &str) -> Result<Ssh> {
    match handshake(stream, Some(fingerprint.into())).await {
        (Some(seen), _) if seen != fingerprint => Err("changed"),
        (_, Some(ssh)) => Ok(ssh),
        _ => Err("ssh"),
    }
}

async fn handshake(stream: impl Stream, expected: Option<String>) -> (Option<String>, Option<Ssh>) {
    let seen = Arc::new(Mutex::new(None));
    let guard = Guard {
        expected,
        seen: seen.clone(),
    };
    let mut config = client::Config::default();
    config.keepalive_interval = Some(Duration::from_secs(10));
    config.keepalive_max = 3;
    config.max_channels = 16;
    let ssh = timeout(
        HANDSHAKE,
        client::connect_stream(Arc::new(config), stream, guard),
    )
    .await;
    let seen = locked(&seen).take();
    (seen, ssh.ok().and_then(|ssh| ssh.ok()))
}

pub async fn login(ssh: &mut Ssh, user: &str, key: PrivateKey) -> Result<()> {
    let key = PrivateKeyWithHashAlg::new(Arc::new(key), None);
    match timeout(LOGIN, ssh.authenticate_publickey(user, key)).await {
        Ok(Ok(answer)) if answer.success() => Ok(()),
        Ok(Ok(_)) => Err("key"),
        _ => Err("ssh"),
    }
}

/// Only once, to leave the key of this PC. The password is not kept.
pub async fn login_with_password(
    ssh: &mut Ssh,
    user: &str,
    password: Zeroizing<String>,
) -> Result<()> {
    if password.is_empty() || password.len() > 1024 {
        return Err("password");
    }
    match timeout(LOGIN, ssh.authenticate_password(user, password.as_str())).await {
        Ok(Ok(answer)) if answer.success() => Ok(()),
        Ok(Ok(_)) => Err("password"),
        _ => Err("ssh"),
    }
}

/// Waits for the Mac to accept what was just asked on this channel.
pub async fn accepted(channel: &mut Channel<client::Msg>) -> Result<()> {
    loop {
        match channel.wait().await {
            Some(ChannelMsg::Success) => return Ok(()),
            Some(ChannelMsg::WindowAdjusted { .. }) => {}
            _ => return Err("ssh"),
        }
    }
}

/// How a command ended, and the beginning of what it said.
pub struct Ended {
    /// `None` when the Mac left without telling.
    pub status: Option<u32>,
    pub said: Vec<u8>,
}

/// Runs one of our own commands, and gives it what it reads on its input.
pub async fn run(ssh: &Ssh, command: &str, input: &[u8]) -> Result<Ended> {
    const MOST: usize = 16384;
    let mut channel = ssh.channel_open_session().await.map_err(|_| "ssh")?;
    channel.exec(true, command).await.map_err(|_| "ssh")?;
    accepted(&mut channel).await?;
    channel.data(input).await.map_err(|_| "ssh")?;
    channel.eof().await.map_err(|_| "ssh")?;
    let mut ended = Ended {
        status: None,
        said: Vec::new(),
    };
    while let Some(message) = channel.wait().await {
        match message {
            ChannelMsg::Data { data } => {
                if ended.said.len() + data.len() > MOST {
                    return Err("ssh");
                }
                ended.said.extend_from_slice(&data);
            }
            ChannelMsg::ExitStatus { exit_status } => ended.status = Some(exit_status),
            ChannelMsg::Close => break,
            _ => {}
        }
    }
    Ok(ended)
}

/// Runs a script of ours. It goes through the input, so that no shell has to read it twice.
pub async fn script(ssh: &Ssh, text: &str) -> Result<Vec<u8>> {
    let text = text.replace("\r\n", "\n");
    let ended = timeout(
        Duration::from_secs(15),
        run(ssh, "/bin/sh -s", text.as_bytes()),
    )
    .await
    .map_err(|_| "slow")??;
    match ended.status {
        Some(0) => Ok(ended.said),
        Some(3) => Err("macos"),
        _ => Err("script"),
    }
}

pub struct Session {
    pub ssh: Ssh,
    /// Through WireGuard.
    pub outside: bool,
    pub stop: CancellationToken,
    pub sftp: OnceCell<SftpSession>,
    pub shell: Mutex<Option<Arc<Shell>>>,
    pub transfer: Mutex<Option<CancellationToken>>,
    pub cast: Mutex<Option<Arc<Cast>>>,
}

impl Session {
    pub fn new(ssh: Ssh, outside: bool) -> Self {
        Self {
            ssh,
            outside,
            stop: CancellationToken::new(),
            sftp: OnceCell::new(),
            shell: Mutex::default(),
            transfer: Mutex::default(),
            cast: Mutex::default(),
        }
    }

    pub fn is_open(&self) -> bool {
        !self.stop.is_cancelled() && !self.ssh.is_closed()
    }

    /// Returns once the connection has ended, whoever ended it.
    pub async fn closed(&self) {
        while self.is_open() {
            tokio::select! {
                _ = self.stop.cancelled() => {}
                _ = tokio::time::sleep(Duration::from_millis(700)) => {}
            }
        }
    }

    pub async fn end(&self) {
        self.stop.cancel();
        let goodbye = self.ssh.disconnect(Disconnect::ByApplication, "", "");
        let _ = timeout(GOODBYE, goodbye).await;
    }
}
