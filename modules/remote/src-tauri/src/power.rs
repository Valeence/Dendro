//! Puts the Mac to sleep, restarts it or shuts it down, when asked and confirmed.

use std::time::Duration;

use serde::Deserialize;
use tokio::time::timeout;
use zeroize::Zeroizing;

use crate::{
    session::{self, Session},
    Result,
};

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Sleep,
    Restart,
    Stop,
}

impl Action {
    /// Nothing the user typed is in it.
    fn command(self) -> String {
        let ask = match self {
            Self::Sleep => "/usr/bin/pmset sleepnow",
            // macOS only lets an administrator do these. `sudo` reads the password on its input.
            Self::Restart => "/usr/bin/sudo -k -S -p \"\" -- /sbin/shutdown -r now",
            Self::Stop => "/usr/bin/sudo -k -S -p \"\" -- /sbin/shutdown -h now",
        };
        format!("/bin/sh -c '[ \"$(/usr/bin/uname -s)\" = Darwin ] || exit 3; exec {ask}'")
    }
}

/// The password goes to the input of `sudo`, and nowhere else. A request that was cut short is
/// never sent again.
pub async fn ask(session: &Session, action: Action, password: Zeroizing<String>) -> Result<()> {
    let mut input = Zeroizing::new(Vec::with_capacity(password.len() + 1));
    if action != Action::Sleep {
        if password.is_empty() || password.len() > 1024 || password.contains(['\n', '\r', '\0']) {
            return Err("power-password");
        }
        input.extend_from_slice(password.as_bytes());
        input.push(b'\n');
    }
    let command = action.command();
    let ended = timeout(
        Duration::from_secs(20),
        session::run(&session.ssh, &command, &input),
    )
    .await
    .map_err(|_| "power-unknown")?
    .map_err(|_| "power-unknown")?;
    match ended.status {
        Some(0) => Ok(()),
        // The Mac left before it could answer, which is what was asked.
        None if action == Action::Sleep => Ok(()),
        None => Err("power-unknown"),
        Some(3) => Err("macos"),
        Some(_) if action == Action::Sleep => Err("power"),
        Some(_) => Err("power-password"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_three_things_can_be_asked() {
        assert!(Action::Sleep
            .command()
            .contains("exec /usr/bin/pmset sleepnow'"));
        assert!(Action::Restart.command().contains("/sbin/shutdown -r now'"));
        assert!(Action::Stop.command().contains("/sbin/shutdown -h now'"));
        assert_eq!(
            serde_json::from_str::<Action>("\"stop\"").unwrap(),
            Action::Stop
        );
        assert!(serde_json::from_str::<Action>("\"erase\"").is_err());
    }
}
