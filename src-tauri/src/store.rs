//! What is published on GitHub, compared with what is on this computer.

use std::time::Duration;

use base64::{prelude::BASE64_STANDARD, Engine};
use minisign_verify::{PublicKey, Signature};
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Wry};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::modules::{Manifest, Text};

/// Replaces the address of the published files, to try an installation without publishing.
/// Signatures are checked all the same.
const FEED: &str = "DENDRO_FEED";

/// The page shows a sentence and a way out for each of them, see `src/lib/store.ts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Problem {
    Offline,
    Signature,
    Busy,
    Newer,
    Stopped,
    Files,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Step {
    Download,
    Install,
    Remove,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Entry {
    pub id: String,
    pub latest: Option<String>,
    pub installed: Option<String>,
    pub size: u64,
    pub step: Option<Step>,
    pub progress: f32,
    pub problem: Option<Problem>,
    pub fr: Text,
    pub en: Text,
}

impl Entry {
    /// The versions differ, whichever is greater: what is published is what is meant to be used.
    pub fn has_update(&self) -> bool {
        self.installed.is_some() && self.latest.is_some() && self.installed != self.latest
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Store {
    pub version: String,
    pub latest: Option<String>,
    pub updating: Option<f32>,
    pub checking: bool,
    /// Milliseconds since 1970.
    pub checked: Option<u64>,
    pub problem: Option<Problem>,
    pub modules: Vec<Entry>,
}

impl Store {
    pub fn new(version: String) -> Self {
        Self {
            version,
            latest: None,
            updating: None,
            checking: false,
            checked: None,
            problem: None,
            modules: Vec::new(),
        }
    }

    pub fn entry(&mut self, id: &str) -> Option<&mut Entry> {
        self.modules.iter_mut().find(|entry| entry.id == id)
    }

    pub fn has_update(&self) -> bool {
        self.latest.is_some() || self.modules.iter().any(Entry::has_update)
    }

    /// Lists what is published then what is only installed. Work in progress is kept.
    pub fn list(&mut self, published: &[Published], installed: &[Manifest]) {
        let before = std::mem::take(&mut self.modules);
        let own = installed
            .iter()
            .filter(|own| published.iter().all(|new| new.manifest.id != own.id));
        let all = published
            .iter()
            .map(|new| (&new.manifest, Some(new)))
            .chain(own.map(|own| (own, None)));
        self.modules = all
            .map(|(manifest, new)| {
                let previous = before.iter().find(|entry| entry.id == manifest.id);
                Entry {
                    id: manifest.id.clone(),
                    latest: new.map(|new| new.manifest.version.clone()),
                    installed: installed
                        .iter()
                        .find(|own| own.id == manifest.id)
                        .map(|own| own.version.clone()),
                    size: new.map_or(0, |new| new.size),
                    step: previous.and_then(|entry| entry.step),
                    progress: previous.map_or(0.0, |entry| entry.progress),
                    problem: previous.and_then(|entry| entry.problem),
                    fr: manifest.fr.clone(),
                    en: manifest.en.clone(),
                }
            })
            .collect();
    }
}

/// `modules.json`, published with every version of Dendro.
#[derive(Deserialize)]
struct Catalogue {
    modules: Vec<serde_json::Value>,
}

/// A module that can be installed.
#[derive(Clone, Debug, Deserialize)]
pub struct Published {
    #[serde(flatten)]
    pub manifest: Manifest,
    /// Size of the package, in bytes.
    pub size: u64,
    signature: String,
    /// Address of the package.
    url: Option<String>,
    /// Its name beside `modules.json`, when there is no address.
    file: Option<String>,
}

fn read_catalogue(bytes: &[u8]) -> Option<Vec<Published>> {
    let catalogue: Catalogue = serde_json::from_slice(bytes).ok()?;
    let read = |value| serde_json::from_value::<Published>(value).ok();
    // An entry this version cannot read is left out, and the others stay available.
    Some(
        catalogue
            .modules
            .into_iter()
            .filter_map(read)
            .filter(|new| new.manifest.is_sound())
            .collect(),
    )
}

/// What a check brings back. Each half can fail on its own.
pub struct Findings {
    pub modules: Result<Vec<Published>, Problem>,
    /// The newer version of Dendro, if there is one.
    pub latest: Result<Option<String>, Problem>,
}

/// Where the files are published, and the key they are signed with.
#[derive(Clone)]
pub struct Source {
    feed: Url,
    key: String,
    client: Client,
}

impl Source {
    /// Uses the address and the key of the updater, in `tauri.conf.json`.
    pub fn new(app: &AppHandle<Wry>) -> Result<Self, String> {
        let config = app.config().plugins.0.get("updater");
        let read = |pointer: &str| {
            config
                .and_then(|updater| updater.pointer(pointer)?.as_str())
                .ok_or_else(|| format!("{pointer} is missing from the updater configuration"))
        };
        let mut feed = std::env::var(FEED).unwrap_or(read("/endpoints/0")?.to_owned());
        // What follows the last slash is the name of a file, replaced by `join`.
        if std::env::var_os(FEED).is_some() && !feed.ends_with('/') {
            feed.push('/');
        }
        Ok(Self {
            feed: Url::parse(&feed).map_err(|error| error.to_string())?,
            key: read("/pubkey")?.to_owned(),
            client: Client::builder()
                .user_agent(concat!("Dendro/", env!("CARGO_PKG_VERSION")))
                .connect_timeout(Duration::from_secs(15))
                .read_timeout(Duration::from_secs(30))
                .build()
                .map_err(|error| error.to_string())?,
        })
    }

    pub async fn check(&self, app: &AppHandle<Wry>) -> Findings {
        Findings {
            modules: self.catalogue().await,
            latest: self
                .update(app)
                .await
                .map(|update| update.map(|update| update.version)),
        }
    }

    async fn catalogue(&self) -> Result<Vec<Published>, Problem> {
        let address = self.feed.join("modules.json").map_err(|_| Problem::Files)?;
        let answer = async {
            let response = self.client.get(address).send().await?;
            response.error_for_status()?.bytes().await
        };
        let bytes = answer.await.map_err(|_| Problem::Offline)?;
        // Public networks answer with a page of their own until one signs in.
        read_catalogue(&bytes).ok_or(Problem::Offline)
    }

    /// The newer version of Dendro, if there is one.
    pub async fn update(&self, app: &AppHandle<Wry>) -> Result<Option<Update>, Problem> {
        let address = self.feed.join("latest.json").map_err(|_| Problem::Files)?;
        let updater = app
            .updater_builder()
            .endpoints(vec![address])
            .and_then(|builder| builder.build())
            .map_err(|_| Problem::Files)?;
        updater.check().await.map_err(|_| Problem::Offline)
    }

    /// Downloads a module and checks its signature. `progress` receives a share from 0 to 1.
    pub async fn download(
        &self,
        module: &Published,
        progress: impl Fn(f32),
    ) -> Result<Vec<u8>, Problem> {
        let address = match (&module.url, &module.file) {
            (Some(url), _) => Url::parse(url).ok(),
            (None, Some(file)) => self.feed.join(file).ok(),
            (None, None) => None,
        }
        .ok_or(Problem::Files)?;
        let mut package = Vec::new();
        let transfer = async {
            let mut response = self.client.get(address).send().await?.error_for_status()?;
            while let Some(part) = response.chunk().await? {
                package.extend_from_slice(&part);
                if package.len() as u64 > module.size {
                    break;
                }
                progress(package.len() as f32 / module.size as f32);
            }
            Ok::<_, reqwest::Error>(())
        };
        transfer.await.map_err(|_| Problem::Offline)?;
        if package.len() as u64 != module.size || !is_signed(&package, &module.signature, &self.key)
        {
            return Err(Problem::Signature);
        }
        Ok(package)
    }
}

/// Whether `signature`, as written by `tauri signer sign`, was made for these bytes.
fn is_signed(bytes: &[u8], signature: &str, key: &str) -> bool {
    let text = |encoded: &str| {
        let bytes = BASE64_STANDARD.decode(encoded.trim()).ok()?;
        String::from_utf8(bytes).ok()
    };
    let check = || {
        let key = PublicKey::decode(&text(key)?).ok()?;
        let signature = Signature::decode(&text(signature)?).ok()?;
        key.verify(bytes, &signature, true).ok()
    };
    check().is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CATALOGUE: &str = r#"{"protocol":1,"modules":[
        {"id":"capture","version":"1.1.0","protocol":1,"exe":"DendroCapture.exe",
         "fr":{"title":"Capture","tag":"a","body":"b"},"en":{"title":"Capture","tag":"a","body":"b"},
         "size":12,"signature":"","url":"https://example.com/capture-1.1.0.zip"},
        {"id":"../elsewhere","version":"1.0.0","protocol":1,"exe":"a.exe",
         "fr":{"title":"","tag":"","body":""},"en":{"title":"","tag":"","body":""},
         "size":1,"signature":"","file":"a.zip"},
        {"id":"later","shape":"unknown"}
    ]}"#;

    #[test]
    fn unknown_or_unsound_entries_are_left_out() {
        let published = read_catalogue(CATALOGUE.as_bytes()).unwrap();
        assert_eq!(published.len(), 1);
        assert_eq!(published[0].manifest.id, "capture");
        assert!(read_catalogue(b"<html>").is_none());
    }

    #[test]
    fn modules_describe_themselves_as_expected() {
        for (id, text) in [
            ("capture", include_str!("../../modules/capture/module.json")),
            ("windows", include_str!("../../modules/windows/module.json")),
            ("pc", include_str!("../../modules/pc/module.json")),
            (
                "components",
                include_str!("../../modules/components/module.json"),
            ),
            ("devices", include_str!("../../modules/devices/module.json")),
            ("remote", include_str!("../../modules/remote/module.json")),
        ] {
            let manifest: Manifest = serde_json::from_str(text).unwrap();
            assert_eq!(manifest.id, id);
            assert!(manifest.is_sound());
            assert_eq!(manifest.protocol, dendro_link::PROTOCOL);
        }
    }

    #[test]
    fn the_list_joins_published_and_installed_modules() {
        let published = read_catalogue(CATALOGUE.as_bytes()).unwrap();
        let mut old = published[0].manifest.clone();
        old.version = "1.0.0".into();
        let mut own = old.clone();
        own.id = "own".into();

        let mut store = Store::new("1.0.0".into());
        store.list(&published, &[]);
        assert!(!store.has_update());
        store.entry("capture").unwrap().step = Some(Step::Download);

        store.list(&published, &[old, own]);
        assert!(store.has_update());
        let [capture, own] = &store.modules[..] else {
            panic!("two modules expected");
        };
        assert_eq!(capture.installed.as_deref(), Some("1.0.0"));
        assert_eq!(capture.latest.as_deref(), Some("1.1.0"));
        assert_eq!(capture.step, Some(Step::Download));
        assert_eq!((own.id.as_str(), &own.latest), ("own", &None));
        assert!(!own.has_update());
    }

    // Made with `tauri signer`, from a key that was thrown away.
    const KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEZDODdCOTgwQkQwNTgxMTMKUldRVGdRVzlnTG1IL0lObzErcGJhYkZuVEF0WmNydVlTSEplcVdrL29wUm1CTW1PVGJmK1JkWkYK";
    const SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVRVGdRVzlnTG1IL01hR2lnYjBveE04QWxJcU0yUDZRcHp3WmxHekV5ZktQS1BLMWtteFk3eTBDSGlObEl0YXlvcGZ6NHpBdHMxVjhZM3ZhL1JRa01SUXYwWTdGVUhBbnc4PQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4NjgyODE5CWZpbGU6ZgpUVHFaVUxWemkrWk9CcU9uNTNwY3k0OG1UREJ2NythbkVvRG5jeUx2YmF3YWRWb3pGbmNIeU1xTjY3dm5jUVgzclRySUZCcksxeXdHdXhCNUk1Mm1Ddz09Cg==";

    #[test]
    fn only_the_signed_bytes_are_accepted() {
        assert!(is_signed(b"dendro", SIGNATURE, KEY));
        assert!(!is_signed(b"Dendro", SIGNATURE, KEY));
        assert!(!is_signed(b"dendro", "", KEY));
        assert!(!is_signed(b"dendro", SIGNATURE, ""));
    }
}
