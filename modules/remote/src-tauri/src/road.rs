//! The ways to the Mac: its address at home, the name it has there when the address has changed,
//! then WireGuard when the user has set it up.

use std::path::PathBuf;

use russh::keys::PrivateKey;

use crate::{
    session::{self, Session, Ssh, PORT},
    store::Mac,
    tunnel,
    wireguard::Keys,
    Result,
};

/// What it takes to come from outside.
pub struct Outer {
    pub helper: PathBuf,
    pub keys: Keys,
}

pub async fn open(mac: &Mac, key: PrivateKey, outer: Option<Outer>) -> Result<Session> {
    let (mut ssh, outside) = match (home(mac).await, outer, &mac.outside) {
        (Ok(ssh), ..) => (ssh, false),
        (Err(_), Some(outer), Some(outside)) => {
            let tunnel = tunnel::open(&outer.helper, outside, &outer.keys).await?;
            (session::connect(tunnel, &mac.fingerprint).await?, true)
        }
        (Err(problem), ..) => return Err(problem),
    };
    session::login(&mut ssh, &mac.user, key).await?;
    Ok(Session::new(ssh, outside))
}

pub async fn home(mac: &Mac) -> Result<Ssh> {
    let first = try_at(mac, &mac.address).await;
    // Another machine can have taken its address.
    match first {
        Err(problem) if !mac.host.is_empty() && mac.host != mac.address => {
            try_at(mac, &mac.host).await.map_err(|_| problem)
        }
        first => first,
    }
}

async fn try_at(mac: &Mac, address: &str) -> Result<Ssh> {
    session::connect(session::reach(address, PORT).await?, &mac.fingerprint).await
}
