//! Import, on request, of the local captures of the programs that came before this one. Their index
//! and media are only read. Accounts, online links and the upload queue are not carried over.

use super::*;
use std::io::{Read, Seek};

/// Data folders of the previous programs, which sit next to ours. Both kept the same index.
const SOURCES: [&str; 2] = ["com.dendrostudios.dendroapp", "com.dendrostudios.capture"];
/// Folder they both created in the user's Pictures folder.
const SOURCE_FOLDER_NAME: &str = "DendroCapture";
const MAX_ENTRY: u64 = 4 * 1024 * 1024;
const ALLOWED: &[&str] = &[
    "mode",
    "mediaKind",
    "mimeType",
    "capturedAt",
    "width",
    "height",
    "displayWidth",
    "displayHeight",
    "scaleFactor",
    "durationMs",
    "frameRate",
    "hasAudio",
    "appName",
    "windowTitle",
    "sourceName",
    "appVersion",
    "edited",
    "compressed",
    "compressedFrom",
    "ocrText",
    "ocrState",
];

#[derive(Default, Debug, Serialize, PartialEq)]
pub(crate) struct ImportReport {
    copied: u32,
    existing: u32,
    skipped: u32,
}

/// Whether `path` is a real folder, or a real file of at most `limit` bytes. Links and junctions
/// are neither, unlike the files that OneDrive keeps in sync.
fn ordinary(path: &Path, dir: bool, limit: u64) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| {
        if dir {
            meta.is_dir()
        } else {
            meta.is_file() && meta.len() <= limit
        }
    })
}

/// Whether `path` is on a drive of this PC. An index naming a network share must not make the
/// import contact it.
#[cfg(windows)]
fn local(path: &Path) -> bool {
    use std::path::{Component, Prefix};
    path.is_absolute()
        && matches!(
            path.components().next(),
            Some(Component::Prefix(prefix))
                if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
        )
}

#[cfg(not(windows))]
fn local(path: &Path) -> bool {
    path.is_absolute()
}

/// Reads an index entry and keeps only the metadata that makes sense without the old accounts.
fn metadata(path: &Path) -> Option<LibraryEntryFile> {
    if !ordinary(path, false, MAX_ENTRY) || !has_extension(path, "json") {
        return None;
    }
    let mut entry = read_library_entry_file(path)?;
    let fields = entry.meta.as_object_mut()?;
    if fields.get("capturedAt")?.as_str()?.is_empty() {
        return None;
    }
    fields.retain(|name, _| ALLOWED.contains(&name.as_str()));
    fields.insert("id".into(), entry.id.clone().into());
    Some(entry)
}

/// Media kind and extension of a file, when its content matches its name.
fn format(file: &mut fs::File, path: &Path) -> Option<(&'static str, &'static str)> {
    let mut signature = [0u8; 12];
    file.read_exact(&mut signature).ok()?;
    file.rewind().ok()?;
    if signature.starts_with(b"\x89PNG\r\n\x1a\n") && has_extension(path, "png") {
        Some(("image", "png"))
    } else if signature.starts_with(&[255, 216, 255])
        && (has_extension(path, "jpg") || has_extension(path, "jpeg"))
    {
        Some(("image", "jpg"))
    } else if &signature[4..8] == b"ftyp" && has_extension(path, "mp4") {
        Some(("video", "mp4"))
    } else {
        None
    }
}

impl LibraryPaths {
    /// Libraries of the previous programs found on this PC.
    fn previous(&self) -> Vec<Self> {
        let Some(parent) = self.app_data.parent() else {
            return Vec::new();
        };
        SOURCES
            .iter()
            .map(|source| parent.join(source))
            .filter(|app_data| {
                let library = app_data.join("library");
                [app_data, &library, &library.join("entries")]
                    .iter()
                    .all(|folder| ordinary(folder, true, 0))
            })
            .map(|app_data| Self {
                app_data,
                default_dir: self.default_dir.with_file_name(SOURCE_FOLDER_NAME),
            })
            .collect()
    }

    pub(super) fn previous_available(&self) -> bool {
        !self.previous().is_empty()
    }

    fn migrate_previous(&self) -> Result<ImportReport, String> {
        let libraries = self.previous();
        if libraries.is_empty() {
            return Err("No library from a previous version was found".to_string());
        }
        let mut report = ImportReport::default();
        for old in &libraries {
            self.migrate_library(old, &mut report)?;
        }
        Ok(report)
    }

    fn migrate_library(&self, old: &Self, report: &mut ImportReport) -> Result<(), String> {
        let mut roots = vec![
            old.default_dir.clone(),
            old.cache_dir(),
            old.app_data.join("captures"),
            old.app_data.join("local-captures"),
        ];
        if ordinary(&old.app_data.join("config.json"), false, MAX_ENTRY) {
            roots.extend(old.roots());
        }
        let roots: Vec<_> = roots
            .into_iter()
            .filter(|r| local(r) && r.parent().is_some())
            .filter_map(|r| r.canonicalize().ok())
            .filter(|r| local(r) && r.parent().is_some())
            .collect();
        for row in fs::read_dir(old.app_data.join("library/entries")).map_err(err)? {
            let Some(mut item) = row.ok().and_then(|r| metadata(&r.path())) else {
                report.skipped += 1;
                continue;
            };
            let _guard = library_lock();
            if self.entry_path(&item.id)?.try_exists().map_err(err)? {
                report.existing += 1;
                continue;
            }
            let origin = item
                .file_path
                .as_deref()
                .map(Path::new)
                .filter(|p| local(p))
                .filter(|p| ordinary(p, false, u64::MAX))
                .and_then(|p| p.canonicalize().ok())
                .filter(|p| roots.iter().any(|r| p.starts_with(r)));
            let Some(origin) = origin else {
                report.skipped += 1;
                continue;
            };
            let Ok(mut input) = fs::File::open(&origin) else {
                report.skipped += 1;
                continue;
            };
            let Some((kind, ext)) = format(&mut input, &origin) else {
                report.skipped += 1;
                continue;
            };
            item.meta["mediaKind"] = kind.into();
            item.meta["mimeType"] = match ext {
                "jpg" => "image/jpeg",
                "mp4" => "video/mp4",
                _ => "image/png",
            }
            .into();
            let folder = self.kept_media_dir(kind).join("Import-Dendro");
            fs::create_dir_all(&folder).map_err(err)?;
            let mut dest = folder.join(format!("dendro-{}.{}", item.id, ext));
            if dest.exists() {
                dest = folder.join(format!("dendro-{}-{}.{}", item.id, unique_stamp(), ext));
            }
            let mut output = fs::File::create_new(&dest).map_err(err)?;
            let copied = std::io::copy(&mut input, &mut output).and_then(|_| output.sync_all());
            drop(output);
            if let Err(e) = copied {
                let _ = fs::remove_file(dest);
                return Err(err(e));
            }
            item.file_path = Some(path_string(&dest));
            item.thumb_path = None;
            let thumb = old
                .app_data
                .join("library/thumbs")
                .join(format!("{}.jpg", item.id));
            if ordinary(&old.app_data.join("library/thumbs"), true, 0)
                && ordinary(&thumb, false, MAX_ENTRY)
            {
                if let Ok(bytes) = fs::read(&thumb) {
                    if bytes.starts_with(&[255, 216, 255]) {
                        if let Ok(target) = self.thumb_path(&item.id) {
                            if !target.exists() && write_file_atomic(&target, &bytes).is_ok() {
                                item.thumb_path = Some(path_string(&target));
                            }
                        }
                    }
                }
            }
            if let Err(e) = self.write_entry(&item) {
                let _ = fs::remove_file(dest);
                if let Some(t) = item.thumb_path {
                    let _ = fs::remove_file(t);
                }
                return Err(e);
            }
            report.copied += 1;
        }
        Ok(())
    }
}

#[tauri::command]
pub(crate) async fn import_dendro_library(app: AppHandle) -> Result<ImportReport, String> {
    let paths = LibraryPaths::of(&app)?;
    let report = tauri::async_runtime::spawn_blocking(move || paths.migrate_previous())
        .await
        .map_err(err)?;
    allow_library_asset_dirs(&app);
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn copies_local_media_and_ocr_without_accounts_unsafe_paths_or_duplicates() {
        let folder = std::env::temp_dir().join(format!(
            "dendro-migration-{}-{}",
            std::process::id(),
            unique_stamp()
        ));
        let target = LibraryPaths {
            app_data: folder.join("com.dendrostudios.dendro.capture"),
            default_dir: folder.join("pictures").join(LIBRARY_FOLDER_NAME),
        };
        let [old, older] = SOURCES.map(|source| LibraryPaths {
            app_data: folder.join(source),
            default_dir: folder.join("pictures").join(SOURCE_FOLDER_NAME),
        });
        assert!(!target.previous_available());
        assert!(target.migrate_previous().is_err());
        let mut samples = Vec::new();
        for (from, id, keep) in [
            (&old, "local-1", true),
            (&old, "cache", false),
            // A capture both programs know is copied once.
            (&older, "local-1", true),
            (&older, "local-2", true),
        ] {
            let capture=from.save_image(LibrarySaveImage{
                id:id.to_string(),filename:"sample.png".into(),subfolder:"test".into(),
                png_base64:BASE64.encode(include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/icons/32x32.png"))),
                metadata_json:json!({"capturedAt":"2026-01-03","id":id,"ocrText":"bonjour","googleDriveFileId":"example","assetUrl":"ignored"}).to_string(),
                keep_file:keep,
            }).unwrap();
            let f = capture.file_path.unwrap();
            samples.push((fs::read(&f).unwrap(), f));
        }
        assert!(target.previous_available());
        let other = folder.join("outside.png");
        fs::copy(&samples[0].1, &other).unwrap();
        let mut invalid = old.read_entry("cache").unwrap();
        invalid.id = "foreign".into();
        invalid.file_path = Some(path_string(&other));
        old.write_entry(&invalid).unwrap();
        fs::write(old.entry_path("broken").unwrap(), b"{}").unwrap();
        assert_eq!(
            target.migrate_previous().unwrap(),
            ImportReport {
                copied: 3,
                existing: 1,
                skipped: 2
            }
        );
        assert_eq!(
            target.migrate_previous().unwrap(),
            ImportReport {
                copied: 0,
                existing: 4,
                skipped: 2
            }
        );
        for row in target.list().unwrap() {
            assert!(row.file_exists && !row.cached && row.thumb_path.is_some());
            assert!(
                row.metadata_json.contains("bonjour") && !row.metadata_json.contains("googleDrive")
            );
            target.delete_entry(&row.id, true).unwrap();
        }
        for (bytes, path) in samples {
            assert_eq!(fs::read(path).unwrap(), bytes);
        }
        fs::remove_dir_all(folder).unwrap();
    }
}
