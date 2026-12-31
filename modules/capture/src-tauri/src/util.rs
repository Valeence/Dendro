//! Error conversion and small file helpers shared across modules.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Converts an error into the `String` that commands return to the frontend.
pub(crate) fn err<E: std::fmt::Display>(error: E) -> String {
    error.to_string()
}

/// Returns a number that is unique within this process, for naming temporary files.
pub(crate) fn unique_stamp() -> u64 {
    TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed)
}

pub(crate) fn path_string(path: &Path) -> String {
    path.to_string_lossy().to_string()
}

/// Writes through a sibling temp file so a crash cannot leave a half-written index entry,
/// config or capture behind.
pub(crate) fn write_file_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "Invalid file path".to_string())?;
    let temp = path.with_file_name(format!(
        ".{name}.{}-{}.tmp",
        std::process::id(),
        unique_stamp()
    ));
    fs::write(&temp, bytes).map_err(err)?;
    if fs::rename(&temp, path).is_ok() {
        return Ok(());
    }
    // On Windows, renaming over a file that another program holds open fails, while writing in
    // place still works for readers that share write access.
    let result = fs::write(path, bytes).map_err(err);
    let _ = fs::remove_file(&temp);
    result
}

pub(crate) fn remove_file_if_present(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}

pub(crate) fn has_extension(path: &Path, extension: &str) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .is_some_and(|value| value.eq_ignore_ascii_case(extension))
}

/// Compares two paths by their canonical form, or as given when either cannot be resolved.
pub(crate) fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// Returns an unused path next to `path`, named after its stem plus `suffix`, with `extension`.
/// When that name is taken, `-2`, `-3`, ... is added before the extension.
pub(crate) fn free_sibling(path: &Path, extension: &str, suffix: &str) -> PathBuf {
    let stem = path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("capture")
        .to_string();
    let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
    for attempt in 1..=9999 {
        let name = if attempt == 1 {
            format!("{stem}{suffix}.{extension}")
        } else {
            format!("{stem}{suffix}-{attempt}.{extension}")
        };
        let candidate = dir.join(name);
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(format!("{stem}{suffix}-{}.{extension}", std::process::id()))
}

/// Moves a file. Across volumes it is copied first, beside `to`, whose content stays whole until
/// the copy is complete.
pub(crate) fn move_file(from: &Path, to: &Path) -> Result<(), String> {
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    let copy = to.with_extension("part");
    if let Err(error) = fs::copy(from, &copy).and_then(|_| fs::rename(&copy, to)) {
        let _ = fs::remove_file(&copy);
        return Err(err(error));
    }
    let _ = fs::remove_file(from);
    Ok(())
}
