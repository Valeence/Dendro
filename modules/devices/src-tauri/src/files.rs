//! Small JSON files, written beside then renamed: a power cut leaves the previous file or the new
//! one.

use std::{fs, io, path::Path};

use serde::{de::DeserializeOwned, Serialize};

/// Far above what any of them holds.
const LIMIT: u64 = 256 * 1024;

pub fn write<T: Serialize>(folder: &Path, name: &str, value: &T) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let fresh = folder.join(format!("{name}.new"));
    fs::write(&fresh, serde_json::to_vec_pretty(value)?)?;
    fs::rename(fresh, folder.join(name))
}

/// `None` when there is no such file.
pub fn read<T: DeserializeOwned>(path: &Path) -> io::Result<Option<T>> {
    match fs::metadata(path) {
        Ok(file) if file.len() > LIMIT => Err(io::ErrorKind::FileTooLarge.into()),
        Ok(_) => Ok(Some(serde_json::from_slice(&fs::read(path)?)?)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}
