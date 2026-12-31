//! The key this PC shows to the Mac, and how the Mac learns it.

use russh::keys::{ssh_key::private::Ed25519Keypair, PrivateKey};

use crate::Result;

/// Names the line in the file of the Mac, so that its owner can find it and delete it.
const LABEL: &str = "dendro-remote";

/// Private networks only, and no right to relay other connections: a stolen key would be of no use
/// from the Internet.
const LIMITS: &str = "from=\"10.0.0.0/8,172.16.0.0/12,192.168.0.0/16,100.64.0.0/10,\
                      169.254.0.0/16,fc00::/7\",restrict,pty";

pub fn key(seed: &[u8]) -> Result<PrivateKey> {
    let seed: &[u8; 32] = seed.try_into().map_err(|_| "vault")?;
    Ok(Ed25519Keypair::from_seed(seed).into())
}

/// The line that lets this key in.
pub fn entry(key: &PrivateKey) -> Result<String> {
    let public = key.public_key().to_openssh().map_err(|_| "vault")?;
    // The type and the key, without a comment.
    let mut words = public.split_ascii_whitespace();
    match (words.next(), words.next()) {
        (Some(kind), Some(blob)) => Ok(format!("{LIMITS} {kind} {blob} {LABEL}")),
        _ => Err("vault"),
    }
}

/// What the user pastes in the Terminal of the Mac. It adds the key, then says what to type here.
pub fn command(entry: &str, french: bool) -> String {
    let words = if french {
        [
            "Active d’abord « Session à distance » dans Réglages Système, Général, Partage. \
             Puis colle à nouveau cette commande.",
            "Adresse     ",
            "Utilisateur ",
            "Empreinte   ",
        ]
    } else {
        [
            "First turn on “Remote Login” in System Settings, General, Sharing. \
             Then paste this command again.",
            "Address    ",
            "User       ",
            "Fingerprint",
        ]
    };
    let script = one_line(include_str!("mac/invite.sh"));
    let words = words.map(|word| format!("'{word}'")).join(" ");
    format!("/bin/sh -c '{script}' '{entry}' {words}")
}

/// A terminal runs a line as soon as it is pasted, so there must be a single one.
fn one_line(script: &str) -> String {
    let mut line = String::new();
    for part in script.lines() {
        line.push_str(part);
        let open = ["then", "do"].iter().any(|word| part.ends_with(word));
        line.push_str(if open { " " } else { "; " });
    }
    line.trim_end_matches([' ', ';']).into()
}

/// The same, sent through a session opened with the password of the Mac.
pub fn authorize(entry: &str) -> String {
    format!("entry='{entry}'\n{}", include_str!("mac/authorize.sh"))
}

/// The form in which macOS shows it too.
pub fn is_fingerprint(text: &str) -> bool {
    text.strip_prefix("SHA256:").is_some_and(|hash| {
        hash.len() == 43
            && hash
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"+/".contains(&b))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_is_always_the_same_for_a_seed() {
        let line = entry(&key(&[7; 32]).unwrap()).unwrap();
        assert_eq!(line, entry(&key(&[7; 32]).unwrap()).unwrap());
        assert_ne!(line, entry(&key(&[8; 32]).unwrap()).unwrap());
        assert!(line.starts_with("from=\"10.0.0.0/8,"));
        assert!(line.contains("\",restrict,pty ssh-ed25519 AAAA"));
        assert!(line.ends_with(" dendro-remote"));
        assert!(key(&[7; 31]).is_err());
    }

    #[test]
    fn the_command_fits_on_one_line_and_closes_its_quotes() {
        let line = entry(&key(&[7; 32]).unwrap()).unwrap();
        for french in [true, false] {
            let command = command(&line, french);
            assert_eq!(command.lines().count(), 1);
            // The script, the line and its four texts.
            assert_eq!(command.matches('\'').count(), 12);
            assert!(!command.contains("then;") && !command.contains("do;"));
        }
    }

    #[test]
    fn only_a_fingerprint_is_kept() {
        assert!(is_fingerprint(&format!(
            "SHA256:{}",
            "a+/9".repeat(11).split_at(43).0
        )));
        assert!(!is_fingerprint("SHA256:short"));
        assert!(!is_fingerprint(&format!("SHA256:{}", "\n".repeat(43))));
        assert!(!is_fingerprint(&format!("MD5:{}", "a".repeat(43))));
    }

    /// Runs the scripts on a folder of its own, with stand-ins for what asks the system.
    #[cfg(unix)]
    #[test]
    fn the_command_adds_the_key_once_and_says_what_to_type() {
        use std::{fs, os::unix::fs::PermissionsExt, process::Command};

        let home = tempfile::tempdir().unwrap();
        let tools = tempfile::tempdir().unwrap();
        let tool = |name: &str, says: &str| {
            let path = tools.path().join(name);
            fs::write(&path, format!("#!/bin/sh\n{says}\n")).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        };
        tool("ssh-keyscan", "echo localhost ssh-ed25519 AAAA");
        tool(
            "ssh-keygen",
            "cat >/dev/null; echo 256 SHA256:abc localhost '(ED25519)'",
        );
        tool("route", "echo '  interface: en9'");
        tool("ipconfig", "[ \"$2\" = en0 ] && echo 192.168.1.20");
        tool("uname", "echo Darwin");
        let path = format!("PATH={}:/usr/bin:/bin", tools.path().display());
        let run = |command: String| {
            let command = command.replace("PATH=/usr/bin:/bin:/usr/sbin:/sbin", &path);
            let output = Command::new("/bin/sh")
                .args(["-c", &command])
                .env("HOME", home.path())
                .output()
                .unwrap();
            assert!(output.stderr.is_empty(), "{output:?}");
            (
                output.status.success(),
                String::from_utf8(output.stdout).unwrap(),
            )
        };
        let line = entry(&key(&[7; 32]).unwrap()).unwrap();
        let keys = home.path().join(".ssh/authorized_keys");

        let (done, said) = run(command(&line, false));
        assert!(done);
        assert!(said.contains("Address      192.168.1.20\n"), "{said}");
        assert!(said.contains("Fingerprint  SHA256:abc\n"), "{said}");
        run(command(&line, true));
        assert!(run(authorize(&line)).0);
        assert_eq!(fs::read_to_string(&keys).unwrap(), format!("{line}\n"));
        assert_eq!(
            fs::metadata(&keys).unwrap().permissions().mode() & 0o777,
            0o600
        );

        // A key that was there before, without a new line after it.
        for command in [command(&line, true), authorize(&line)] {
            fs::write(&keys, "ssh-ed25519 BBBB other").unwrap();
            assert!(run(command).0);
            assert_eq!(
                fs::read_to_string(&keys).unwrap(),
                format!("ssh-ed25519 BBBB other\n{line}\n")
            );
        }

        // Nobody answers: Remote Login is off.
        tool("ssh-keygen", "cat >/dev/null");
        let (done, said) = run(command(&line, false));
        assert!(!done && said.contains("Remote Login"), "{said}");
    }
}
