//! The safe of Windows. What it holds only opens in the session of the user, on this PC.

use std::{
    fs, io,
    path::Path,
    ptr::{null, null_mut},
};

use russh::keys::PrivateKey;
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    },
};
use zeroize::{Zeroize, Zeroizing};

use crate::{identity, store, wireguard::Keys, Result};

const KEY: &str = "key.dpapi";
const WIREGUARD: &str = "wireguard.dpapi";

/// The key of this PC, if it was made already.
pub fn key(folder: &Path) -> Result<PrivateKey> {
    identity::key(&open(folder, KEY)?)
}

/// The same, made if it is missing or can no longer be read. Only for a Mac still to be added: one
/// already added would not know the new key.
pub fn key_or_new(folder: &Path) -> Result<PrivateKey> {
    if let Ok(key) = key(folder) {
        return Ok(key);
    }
    let mut seed = Zeroizing::new([0; 32]);
    getrandom::fill(seed.as_mut()).map_err(|_| "vault")?;
    close(folder, KEY, seed.as_ref())?;
    identity::key(seed.as_ref())
}

pub fn wireguard(folder: &Path) -> Result<Keys> {
    Keys::from_bytes(&open(folder, WIREGUARD)?)
}

pub fn keep_wireguard(folder: &Path, keys: &Keys) -> Result<()> {
    close(folder, WIREGUARD, &keys.to_bytes()?)
}

pub fn forget_wireguard(folder: &Path) -> io::Result<()> {
    store::remove(&folder.join(WIREGUARD))
}

pub fn forget(folder: &Path) -> io::Result<()> {
    forget_wireguard(folder)?;
    store::remove(&folder.join(KEY))
}

fn open(folder: &Path, file: &str) -> Result<Zeroizing<Vec<u8>>> {
    let kept = fs::read(folder.join(file)).map_err(|_| "vault")?;
    dpapi(&kept, file, false)
}

fn close(folder: &Path, file: &str, secret: &[u8]) -> Result<()> {
    let kept = dpapi(secret, file, true)?;
    store::write(&folder.join(file), &kept).map_err(|_| "vault")
}

fn dpapi(input: &[u8], file: &str, protect: bool) -> Result<Zeroizing<Vec<u8>>> {
    fn blob(bytes: &[u8]) -> Result<CRYPT_INTEGER_BLOB> {
        Ok(CRYPT_INTEGER_BLOB {
            cbData: bytes.len().try_into().map_err(|_| "vault")?,
            pbData: bytes.as_ptr().cast_mut(),
        })
    }
    // One file cannot be passed off as the other.
    let scope = format!("Dendro Remote 1 {file}");
    let (data, scope) = (blob(input)?, blob(scope.as_bytes())?);
    let mut out = CRYPT_INTEGER_BLOB::default();
    // Both buffers are only read, and only during the call.
    unsafe {
        let done = if protect {
            CryptProtectData(
                &data,
                null(),
                &scope,
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &data,
                null_mut(),
                &scope,
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if done == 0 || out.pbData.is_null() {
            return Err("vault");
        }
        let slice = std::slice::from_raw_parts_mut(out.pbData, out.cbData as usize);
        let result = Zeroizing::new(slice.to_vec());
        slice.zeroize();
        LocalFree(out.pbData.cast());
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_is_kept_and_unreadable() {
        let folder = tempfile::tempdir().unwrap();
        close(folder.path(), KEY, &[7; 32]).unwrap();
        assert_eq!(*open(folder.path(), KEY).unwrap(), [7; 32]);
        let kept = fs::read(folder.path().join(KEY)).unwrap();
        assert!(!kept.windows(32).any(|part| part == [7; 32]));
        fs::write(folder.path().join(WIREGUARD), kept).unwrap();
        assert!(open(folder.path(), WIREGUARD).is_err());
        forget(folder.path()).unwrap();
        assert!(key(folder.path()).is_err());
    }
}
