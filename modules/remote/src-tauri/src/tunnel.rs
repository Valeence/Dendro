//! The helper that speaks WireGuard, `DendroWireGuard.exe`. It lives as long as one connection and
//! hands over the bytes of the Mac: no network card, no route and no rights are asked of Windows.

use std::{
    io,
    path::Path,
    pin::Pin,
    process::Stdio,
    task::{Context, Poll},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf},
    process::{Child, ChildStdin, ChildStdout, Command},
    time::timeout,
};
use zeroize::Zeroizing;

use crate::{
    wireguard::{Keys, Outside},
    Result,
};

const OPENING: Duration = Duration::from_secs(16);

/// The Mac ends its terminals only once it has seen the connection close, which takes the helper a
/// moment after its own pipes are closed.
const GOODBYE: Duration = Duration::from_secs(2);

#[derive(Serialize)]
struct Request<'a> {
    endpoint: &'a str,
    peer: &'a str,
    address: String,
    target: String,
    port: u16,
    key: &'a str,
    psk: &'a str,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Reply {
    error: Option<String>,
}

pub struct Tunnel {
    from: ChildStdout,
    to: Option<ChildStdin>,
    /// Killed with the tunnel, unless the connection was opened.
    child: Option<Child>,
    open: bool,
}

pub async fn open(helper: &Path, outside: &Outside, keys: &Keys) -> Result<Tunnel> {
    let mut command = Command::new(helper);
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    // Without a window for its console.
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    let mut child = command.spawn().map_err(|_| "helper")?;
    let mut tunnel = Tunnel {
        from: child.stdout.take().ok_or("helper")?,
        to: child.stdin.take(),
        child: Some(child),
        open: false,
    };
    timeout(OPENING, tunnel.ask(outside, keys))
        .await
        .map_err(|_| "outside-unreachable")??;
    tunnel.open = true;
    Ok(tunnel)
}

impl Tunnel {
    async fn ask(&mut self, outside: &Outside, keys: &Keys) -> Result<()> {
        let request = Request {
            endpoint: &outside.endpoint,
            peer: &outside.peer,
            address: outside.address.to_string(),
            target: outside.target.to_string(),
            port: crate::session::PORT,
            key: &keys.key,
            psk: &keys.psk,
        };
        let mut line = Zeroizing::new(serde_json::to_vec(&request).map_err(|_| "helper")?);
        line.push(b'\n');
        let to = self.to.as_mut().ok_or("helper")?;
        to.write_all(&line).await.map_err(|_| "helper")?;
        to.flush().await.map_err(|_| "helper")?;

        // Byte by byte: what follows the line already comes from the Mac.
        let mut line = Vec::new();
        loop {
            match self.from.read_u8().await.map_err(|_| "helper")? {
                b'\n' => break,
                _ if line.len() >= 256 => return Err("helper"),
                byte => line.push(byte),
            }
        }
        let reply: Reply = serde_json::from_slice(&line).map_err(|_| "helper")?;
        match reply.error.as_deref() {
            None => Ok(()),
            Some("endpoint") => Err("outside-endpoint"),
            Some("unreachable") => Err("outside-unreachable"),
            Some(_) => Err("outside"),
        }
    }
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        // Closing its input tells the helper to finish.
        drop(self.to.take());
        let (true, Some(mut child)) = (self.open, self.child.take()) else {
            return;
        };
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move { timeout(GOODBYE, child.wait()).await.is_ok() });
        }
    }
}

impl AsyncRead for Tunnel {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.from).poll_read(cx, buffer)
    }
}

impl AsyncWrite for Tunnel {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        match &mut self.to {
            Some(to) => Pin::new(to).poll_write(cx, bytes),
            None => Poll::Ready(Err(io::ErrorKind::BrokenPipe.into())),
        }
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match &mut self.to {
            Some(to) => Pin::new(to).poll_flush(cx),
            None => Poll::Ready(Ok(())),
        }
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match &mut self.to {
            Some(to) => Pin::new(to).poll_shutdown(cx),
            None => Poll::Ready(Ok(())),
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::{fs, os::unix::fs::PermissionsExt};

    use super::*;

    /// A stand-in for the helper.
    async fn ask(does: &str) -> Result<Tunnel> {
        let folder = tempfile::tempdir().unwrap();
        let helper = folder.path().join("helper");
        fs::write(&helper, format!("#!/bin/sh\nread request\n{does}\n")).unwrap();
        fs::set_permissions(&helper, fs::Permissions::from_mode(0o755)).unwrap();
        let outside = Outside {
            endpoint: "example.org:4123".into(),
            peer: "peer".into(),
            address: "10.1.0.2".parse().unwrap(),
            target: "10.1.0.9".parse().unwrap(),
        };
        let keys = Keys {
            key: "private".into(),
            psk: String::new(),
        };
        open(&helper, &outside, &keys).await
    }

    #[tokio::test]
    async fn the_bytes_of_the_mac_follow_the_answer() {
        let mut tunnel = ask("printf '{\"millis\":3}\\nSSH-2.0'; cat").await.unwrap();
        tunnel.write_all(b" hello").await.unwrap();
        tunnel.flush().await.unwrap();
        let mut bytes = [0; 13];
        tunnel.read_exact(&mut bytes).await.unwrap();
        assert_eq!(&bytes, b"SSH-2.0 hello");
    }

    #[tokio::test]
    async fn the_helper_is_told_everything_on_its_input() {
        let mut tunnel = ask("echo '{}'; echo \"$request\"").await.unwrap();
        let mut said = String::new();
        tunnel.read_to_string(&mut said).await.unwrap();
        let said: serde_json::Value = serde_json::from_str(&said).unwrap();
        assert_eq!(said["target"], "10.1.0.9");
        assert_eq!(said["port"], 22);
        assert_eq!(said["key"], "private");
    }

    #[tokio::test]
    async fn a_failure_is_named() {
        let error = |code: &str| format!("echo '{{\"error\":\"{code}\"}}'");
        for (does, expected) in [
            (error("unreachable"), "outside-unreachable"),
            (error("endpoint"), "outside-endpoint"),
            (error("other"), "outside"),
            ("exit 1".into(), "helper"),
            ("echo nonsense".into(), "helper"),
            ("yes x | tr -d '\\n'".into(), "helper"),
        ] {
            assert_eq!(ask(&does).await.err(), Some(expected), "{does}");
        }
        let missing = Path::new("/nowhere/helper");
        let outside = serde_json::from_str(
            r#"{"endpoint":"a:1","peer":"","address":"10.0.0.1","target":"10.0.0.2"}"#,
        );
        let keys = Keys::from_bytes(br#"{"key":"","psk":""}"#).unwrap();
        let opened = open(missing, &outside.unwrap(), &keys).await;
        assert_eq!(opened.err(), Some("helper"));
    }
}
