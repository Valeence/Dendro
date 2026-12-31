//! Google Drive uploads.
//!
//! The user supplies their own OAuth desktop client. Linking runs the installed-app flow (a
//! loopback redirect with PKCE) and keeps the refresh token in the OS credential store. Captures
//! are uploaded into one subfolder per day under a `DendroCapture` folder, and OCR text is stored
//! as indexable text so Drive search can find it.

use base64::{
    engine::general_purpose::{STANDARD as BASE64, URL_SAFE_NO_PAD},
    Engine,
};
use rand_core::{OsRng, RngCore};
use reqwest::multipart;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    borrow::Cow,
    collections::HashMap,
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex, OnceLock,
    },
    time::{Duration, Instant},
};
use tauri::AppHandle;

use crate::capture_files::{media_mime_type, normalized_media_kind, safe_local_media_filename};
use crate::credentials::{self, KEYRING_GOOGLE_DRIVE_TOKEN_KEY};
use crate::library::validated_capture_source_path;
use crate::util::err;

const GOOGLE_DRIVE_FOLDER_NAME: &str = "DendroCapture";
const GOOGLE_DRIVE_SCOPE: &str = "https://www.googleapis.com/auth/drive.file openid email profile";
const GOOGLE_AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const GOOGLE_USERINFO_URL: &str = "https://www.googleapis.com/oauth2/v3/userinfo";
const GOOGLE_DRIVE_API_BASE: &str = "https://www.googleapis.com/drive/v3";
const GOOGLE_DRIVE_UPLOAD_BASE: &str = "https://www.googleapis.com/upload/drive/v3";

/// Day folders already found or created, keyed by parent id and name, so later uploads do not
/// search Drive again.
static GOOGLE_DRIVE_DAY_FOLDER_CACHE: OnceLock<Mutex<HashMap<(String, String), GoogleDriveFile>>> =
    OnceLock::new();

/// Numbers linking attempts. A cancel or a newer attempt changes it, which ends the older wait.
static GOOGLE_DRIVE_LINK_ATTEMPT: AtomicU64 = AtomicU64::new(0);

static HTTP_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GoogleDriveStatus {
    configured: bool,
    linked: bool,
    has_client_secret: bool,
    client_id: Option<String>,
    email: Option<String>,
    folder_id: Option<String>,
    folder_name: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GoogleDriveLinkResult {
    email: Option<String>,
    folder_id: String,
    folder_name: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GoogleDriveUploadCapture {
    filename: String,
    png_base64: Option<String>,
    file_path: Option<String>,
    media_kind: Option<String>,
    mime_type: Option<String>,
    duration_ms: Option<u64>,
    frame_rate: Option<u32>,
    has_audio: Option<bool>,
    day_folder_name: Option<String>,
    capture_id: String,
    captured_at: String,
    mode: String,
    width: u32,
    height: u32,
    display_width: u32,
    display_height: u32,
    scale_factor: f64,
    app_name: Option<String>,
    window_title: Option<String>,
    ocr_text: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GoogleDriveUploadResult {
    file_id: String,
    web_view_link: Option<String>,
    folder_view_link: Option<String>,
    ocr_indexed: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GoogleDriveOcrUpdate {
    file_id: String,
    capture_id: String,
    captured_at: String,
    mode: String,
    width: u32,
    height: u32,
    display_width: u32,
    display_height: u32,
    scale_factor: f64,
    app_name: Option<String>,
    window_title: Option<String>,
    ocr_text: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GoogleDriveOcrUpdateResult {
    ocr_indexed: bool,
}

/// What is kept in the credential store for a linked Google Drive account.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoogleDriveStoredState {
    #[serde(default)]
    client_id: String,
    #[serde(default)]
    client_secret: String,
    refresh_token: String,
    email: Option<String>,
    folder_id: String,
    folder_name: String,
}

#[derive(Debug, Deserialize)]
struct GoogleTokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    scope: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GoogleUserInfo {
    email: Option<String>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct GoogleDriveFile {
    id: String,
    name: Option<String>,
    web_view_link: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GoogleDriveFolderState {
    trashed: bool,
}

#[derive(Debug, Deserialize)]
struct GoogleDriveFilesList {
    files: Vec<GoogleDriveFile>,
}

fn clean_google_client_id(client_id: &str) -> Result<String, String> {
    let clean = client_id.replace('\0', "").trim().to_string();
    if clean.is_empty() {
        return Err(
            "Paste a Google OAuth desktop client ID in Google Drive settings first".to_string(),
        );
    }
    if clean.len() > 260 {
        return Err("Google OAuth client ID is too long".to_string());
    }
    Ok(clean)
}

fn clean_google_client_secret(client_secret: &str) -> Result<String, String> {
    let clean = client_secret.replace('\0', "").trim().to_string();
    if clean.is_empty() {
        return Err(
            "Paste the Google OAuth desktop client secret in Google Drive settings first"
                .to_string(),
        );
    }
    if clean.ends_with(".apps.googleusercontent.com") {
        return Err(
            "Paste the OAuth Client Secret, not the Client ID, in the secret field".to_string(),
        );
    }
    if clean.len() > 260 {
        return Err("Google OAuth client secret is too long".to_string());
    }
    Ok(clean)
}

/// Validates a Drive file id sent by the frontend before it is put into a request URL.
fn clean_google_drive_file_id(file_id: &str) -> Result<String, String> {
    let clean = file_id.replace('\0', "").trim().to_string();
    if clean.is_empty() {
        return Err("Google Drive file id is missing".to_string());
    }
    if clean.len() > 160 {
        return Err("Google Drive file id is too long".to_string());
    }
    if !clean
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
    {
        return Err("Google Drive file id contains unexpected characters".to_string());
    }
    Ok(clean)
}

/// The client of every request to Google and Discord. A request may last one minute, and an upload
/// sets its own limit with `upload_timeout`.
pub(crate) fn http_client() -> &'static reqwest::Client {
    HTTP_CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(60))
            .build()
            .expect("the HTTP client could not be created")
    })
}

/// Longest time for an upload, enough for a line of 10 kB/s. The `read_timeout` of reqwest would
/// also count the time spent sending, and cut long uploads.
pub(crate) fn upload_timeout(bytes: u64) -> Duration {
    Duration::from_secs(60 + bytes / 10_000)
}

fn load_google_drive_state() -> Result<Option<GoogleDriveStoredState>, String> {
    credentials::load_json(KEYRING_GOOGLE_DRIVE_TOKEN_KEY)
}

fn save_google_drive_state(state: &GoogleDriveStoredState) -> Result<(), String> {
    credentials::save_json(KEYRING_GOOGLE_DRIVE_TOKEN_KEY, state)
}

fn clear_google_drive_state() -> Result<(), String> {
    credentials::delete(KEYRING_GOOGLE_DRIVE_TOKEN_KEY)
}

fn google_drive_day_folder_cache() -> &'static Mutex<HashMap<(String, String), GoogleDriveFile>> {
    GOOGLE_DRIVE_DAY_FOLDER_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn oauth_random_urlsafe(byte_count: usize) -> String {
    let mut bytes = vec![0_u8; byte_count];
    OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Returns a PKCE code verifier and its S256 challenge.
fn oauth_pkce_pair() -> (String, String) {
    let verifier = oauth_random_urlsafe(48);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    (verifier, challenge)
}

fn decode_query_value(value: &str) -> String {
    urlencoding::decode(value)
        .map(Cow::into_owned)
        .unwrap_or_else(|_| value.to_string())
}

/// Parses the query string of a request target into decoded key/value pairs.
fn parse_oauth_query(target: &str) -> Vec<(String, String)> {
    let query = target.split_once('?').map(|(_, query)| query).unwrap_or("");
    query
        .split('&')
        .filter_map(|part| {
            if part.is_empty() {
                return None;
            }
            let (key, value) = part.split_once('=').unwrap_or((part, ""));
            Some((decode_query_value(key), decode_query_value(value)))
        })
        .collect()
}

/// Answers the browser's redirect with a short page that closes itself.
fn write_oauth_response(mut stream: TcpStream, french: &str, english: &str) {
    let html = format!(
        "<!doctype html><html lang=\"fr\"><head><meta charset=\"utf-8\"><title>Dendro</title></head><body style=\"font-family:system-ui,sans-serif;padding:32px\"><h1>Google Drive</h1><p>{french}</p><p lang=\"en\">{english}</p><script>setTimeout(() => window.close(), 800);</script></body></html>"
    );
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        html.len(),
        html
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

/// The address asked for by an HTTP request, empty when the request never came. The headers are read
/// as well: closing a connection with some left unread can lose the answer.
fn requested_target(stream: &TcpStream) -> String {
    let mut reader = BufReader::new(stream.take(64 * 1024));
    let mut request = String::new();
    let _ = reader.read_line(&mut request);
    let mut header = String::new();
    while reader.read_line(&mut header).is_ok_and(|read| read > 2) {
        header.clear();
    }
    request
        .split_whitespace()
        .nth(1)
        .unwrap_or_default()
        .to_string()
}

fn check_link_attempt(attempt: u64) -> Result<(), String> {
    if GOOGLE_DRIVE_LINK_ATTEMPT.load(Ordering::SeqCst) == attempt {
        Ok(())
    } else {
        Err("Google Drive linking was cancelled".to_string())
    }
}

/// Waits up to three minutes for Google's redirect on the loopback listener and returns the
/// authorization code. The listener is polled so the wait can time out, and the `state` parameter
/// has to match the one sent with the request.
fn wait_for_oauth_callback(
    listener: TcpListener,
    expected_state: String,
    attempt: u64,
) -> Result<String, String> {
    listener.set_nonblocking(true).map_err(err)?;
    let started = Instant::now();
    loop {
        check_link_attempt(attempt)?;
        match listener.accept() {
            Ok((stream, _)) => {
                // On Windows the connection inherits the listener's mode, and the first read would
                // fail whenever the request has not arrived yet.
                stream.set_nonblocking(false).map_err(err)?;
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .map_err(err)?;
                let params = parse_oauth_query(&requested_target(&stream));
                let param = |name: &str| {
                    params
                        .iter()
                        .find(|(key, _)| key == name)
                        .map(|(_, value)| value.clone())
                };
                let (code, error) = (param("code"), param("error"));
                // Browsers also ask for an icon and open connections they never use.
                if code.is_none() && error.is_none() {
                    continue;
                }
                if param("state").as_deref() != Some(expected_state.as_str()) {
                    write_oauth_response(
                        stream,
                        "Cette réponse ne correspond pas à la demande de Dendro. Tu peux fermer cet onglet.",
                        "This answer does not match the request from Dendro. You can close this tab.",
                    );
                    return Err("Google OAuth state did not match".to_string());
                }
                if let Some(code) = code {
                    write_oauth_response(
                        stream,
                        "Compte autorisé. Retourne dans Dendro pour terminer.",
                        "Account approved. Go back to Dendro to finish.",
                    );
                    return Ok(code);
                }
                write_oauth_response(
                    stream,
                    "La liaison est annulée. Tu peux fermer cet onglet.",
                    "Linking was cancelled. You can close this tab.",
                );
                return Err(format!(
                    "Google OAuth failed: {}",
                    error.unwrap_or_default()
                ));
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                if started.elapsed() > Duration::from_secs(180) {
                    return Err("Google Drive linking timed out".to_string());
                }
                std::thread::sleep(Duration::from_millis(80));
            }
            Err(error) => return Err(error.to_string()),
        }
    }
}

fn google_reach(error: reqwest::Error) -> String {
    format!("Could not reach Google: {error}")
}

/// Google's own description of an error. Its account endpoints put a code and a description at the
/// top of the answer, and Drive a message inside an `error` object.
fn google_error_reason(answer: &serde_json::Value) -> Option<String> {
    let error = answer.get("error")?;
    let Some(code) = error.as_str() else {
        return error.get("message")?.as_str().map(str::to_string);
    };
    Some(match answer.get("error_description") {
        Some(serde_json::Value::String(description)) => format!("{code}: {description}"),
        _ => code.to_string(),
    })
}

/// Reads a Google API response as JSON. An error status becomes a message that includes Google's
/// own error description when there is one.
async fn google_json<T: DeserializeOwned>(
    response: reqwest::Response,
    label: &str,
) -> Result<T, String> {
    let status = response.status();
    let text = response.text().await.map_err(google_reach)?;
    if !status.is_success() {
        let reason = serde_json::from_str::<serde_json::Value>(&text)
            .ok()
            .and_then(|value| google_error_reason(&value))
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| format!("Google returned HTTP {status}"));
        return Err(format!("{label} failed: {reason}"));
    }
    serde_json::from_str::<T>(&text)
        .map_err(|error| format!("{label} returned unreadable JSON: {error}"))
}

async fn exchange_google_oauth_code(
    client: &reqwest::Client,
    client_id: &str,
    client_secret: &str,
    code: &str,
    verifier: &str,
    redirect_uri: &str,
) -> Result<GoogleTokenResponse, String> {
    let response = client
        .post(GOOGLE_TOKEN_URL)
        .form(&[
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("code", code),
            ("code_verifier", verifier),
            ("grant_type", "authorization_code"),
            ("redirect_uri", redirect_uri),
        ])
        .send()
        .await
        .map_err(google_reach)?;
    google_json(response, "Google sign-in").await
}

async fn refresh_google_access_token(
    client: &reqwest::Client,
    client_id: &str,
    client_secret: &str,
    refresh_token: &str,
) -> Result<String, String> {
    let response = client
        .post(GOOGLE_TOKEN_URL)
        .form(&[
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
        ])
        .send()
        .await
        .map_err(google_reach)?;
    let token: GoogleTokenResponse = google_json(response, "Google sign-in").await?;
    Ok(token.access_token)
}

/// Exchanges the stored refresh token for a new access token. The link is forgotten when Google says
/// that it is over.
async fn google_drive_access_token(
    client: &reqwest::Client,
    state: &GoogleDriveStoredState,
) -> Result<String, String> {
    let client_id = clean_google_client_id(&state.client_id)?;
    let client_secret = clean_google_client_secret(&state.client_secret)
        .map_err(|_| "Google Drive was linked without a client secret. Unlink Google Drive, paste the Client ID and Client Secret, then link again.".to_string())?;
    let token =
        refresh_google_access_token(client, &client_id, &client_secret, &state.refresh_token).await;
    if token
        .as_ref()
        .is_err_and(|error| error.starts_with("Google sign-in failed: invalid_grant"))
    {
        clear_google_drive_state()?;
        return Err("Google Drive is not linked any more. Link it again.".to_string());
    }
    token
}

async fn google_user_email(
    client: &reqwest::Client,
    access_token: &str,
) -> Result<Option<String>, String> {
    let response = client
        .get(GOOGLE_USERINFO_URL)
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(google_reach)?;
    let info: GoogleUserInfo = google_json(response, "Google account profile").await?;
    Ok(info.email)
}

async fn find_or_create_google_drive_folder(
    client: &reqwest::Client,
    access_token: &str,
) -> Result<GoogleDriveFile, String> {
    find_or_create_google_drive_folder_named(client, access_token, GOOGLE_DRIVE_FOLDER_NAME, None)
        .await
}

/// Whether a folder still exists and is not in the bin, where Drive would take the captures as well.
async fn google_drive_folder_usable(
    client: &reqwest::Client,
    access_token: &str,
    folder_id: &str,
) -> Result<bool, String> {
    let response = client
        .get(format!(
            "{GOOGLE_DRIVE_API_BASE}/files/{}",
            urlencoding::encode(folder_id)
        ))
        .bearer_auth(access_token)
        .query(&[("fields", "trashed")])
        .send()
        .await
        .map_err(google_reach)?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(false);
    }
    let folder: GoogleDriveFolderState =
        google_json(response, "Google Drive folder lookup").await?;
    Ok(!folder.trashed)
}

/// Folder that receives the captures. Another one replaces it when it cannot be used any more.
async fn google_drive_capture_folder(
    client: &reqwest::Client,
    access_token: &str,
    state: GoogleDriveStoredState,
) -> Result<String, String> {
    if google_drive_folder_usable(client, access_token, &state.folder_id).await? {
        return Ok(state.folder_id);
    }
    let folder = find_or_create_google_drive_folder(client, access_token).await?;
    save_google_drive_state(&GoogleDriveStoredState {
        folder_id: folder.id.clone(),
        ..state
    })?;
    Ok(folder.id)
}

/// Finds or creates a subfolder, caching the result for the life of the process.
async fn find_or_create_google_drive_child_folder(
    client: &reqwest::Client,
    access_token: &str,
    parent_id: &str,
    name: &str,
) -> Result<GoogleDriveFile, String> {
    let cache_key = (parent_id.to_string(), name.to_string());
    let known = google_drive_day_folder_cache()
        .lock()
        .ok()
        .and_then(|cache| cache.get(&cache_key).cloned());
    if let Some(folder) = known {
        if google_drive_folder_usable(client, access_token, &folder.id).await? {
            return Ok(folder);
        }
    }

    let folder =
        find_or_create_google_drive_folder_named(client, access_token, name, Some(parent_id))
            .await?;
    if let Ok(mut cache) = google_drive_day_folder_cache().lock() {
        cache.insert(cache_key, folder.clone());
    }
    Ok(folder)
}

async fn find_or_create_google_drive_folder_named(
    client: &reqwest::Client,
    access_token: &str,
    folder_name: &str,
    parent_id: Option<&str>,
) -> Result<GoogleDriveFile, String> {
    let mut query_parts = vec![
        "mimeType='application/vnd.google-apps.folder'".to_string(),
        format!("name='{}'", drive_query_literal(folder_name)),
        "trashed=false".to_string(),
    ];
    if let Some(parent_id) = parent_id {
        query_parts.push(format!("'{}' in parents", drive_query_literal(parent_id)));
    }
    let query = query_parts.join(" and ");
    let response = client
        .get(format!("{GOOGLE_DRIVE_API_BASE}/files"))
        .bearer_auth(access_token)
        .query(&[
            ("q", query.as_str()),
            ("spaces", "drive"),
            ("fields", "files(id,name)"),
            ("pageSize", "1"),
        ])
        .send()
        .await
        .map_err(google_reach)?;
    let list: GoogleDriveFilesList = google_json(response, "Google Drive folder lookup").await?;
    if let Some(folder) = list.files.into_iter().next() {
        return Ok(folder);
    }

    let mut metadata = json!({
        "name": folder_name,
        "mimeType": "application/vnd.google-apps.folder"
    });
    if let Some(parent_id) = parent_id {
        metadata["parents"] = json!([parent_id]);
    }

    let response = client
        .post(format!("{GOOGLE_DRIVE_API_BASE}/files"))
        .bearer_auth(access_token)
        .query(&[("fields", "id,name")])
        .json(&metadata)
        .send()
        .await
        .map_err(google_reach)?;
    google_json(response, "Google Drive folder creation").await
}

/// Escapes a value for use inside a quoted string in a Drive search query.
fn drive_query_literal(value: &str) -> String {
    value.replace('\\', "\\\\").replace('\'', "\\'")
}

fn google_drive_folder_url(folder_id: &str) -> String {
    format!(
        "https://drive.google.com/drive/u/0/folders/{}",
        urlencoding::encode(folder_id)
    )
}

/// Day folder name used when the frontend does not send one, built from the `YYYY-MM-DD` prefix of
/// the capture timestamp.
fn fallback_drive_day_folder_name(captured_at: &str) -> String {
    let date = captured_at
        .get(0..10)
        .filter(|value| {
            let bytes = value.as_bytes();
            bytes.len() == 10
                && bytes[4] == b'-'
                && bytes[7] == b'-'
                && bytes
                    .iter()
                    .enumerate()
                    .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit())
        })
        .unwrap_or("unknown-date");
    format!("dendrocapture-{date}")
}

fn safe_drive_folder_name(folder_name: Option<&str>, captured_at: &str) -> String {
    let candidate = folder_name
        .map(|value| value.replace('\0', " ").trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| fallback_drive_day_folder_name(captured_at));
    candidate.chars().take(120).collect()
}

/// Trims text and truncates it to at most `max_bytes` bytes on a character boundary. Returns `None`
/// when the text is empty.
fn clean_and_truncate_text(text: &str, max_bytes: usize) -> Option<String> {
    let clean = text.replace('\0', " ").trim().to_string();
    if clean.is_empty() {
        return None;
    }
    if clean.len() <= max_bytes {
        return Some(clean);
    }
    let mut truncated = String::with_capacity(max_bytes);
    for ch in clean.chars() {
        if truncated.len() + ch.len_utf8() > max_bytes {
            break;
        }
        truncated.push(ch);
    }
    Some(truncated)
}

/// Caps OCR text to the 128 KB that Drive accepts as `indexableText`.
fn truncate_indexable_text(text: &str) -> Option<String> {
    clean_and_truncate_text(text, 128 * 1024)
}

fn clean_drive_app_property(value: impl ToString, max_len: usize) -> String {
    value
        .to_string()
        .replace('\0', " ")
        .chars()
        .take(max_len)
        .collect()
}

/// Builds the Drive file description from the capture details and OCR text, kept under 24,000
/// bytes.
fn google_drive_description_parts(
    captured_at: &str,
    mode: &str,
    width: u32,
    height: u32,
    app_name: Option<&str>,
    window_title: Option<&str>,
    ocr_text: Option<&str>,
) -> String {
    let mut lines = vec![
        "Dendro Capture".to_string(),
        format!("Captured at: {captured_at}"),
        format!("Mode: {mode}"),
        format!("Dimensions: {width} x {height}"),
    ];

    if let Some(app_name) = app_name.map(str::trim).filter(|value| !value.is_empty()) {
        lines.push(format!("Source app: {app_name}"));
    }

    if let Some(window_title) = window_title
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        lines.push(format!("Window title: {window_title}"));
    }

    if let Some(text) = ocr_text.and_then(|value| clean_and_truncate_text(value, 22_000)) {
        lines.push(String::new());
        lines.push("OCR text:".to_string());
        lines.push(text);
    }

    clean_and_truncate_text(&lines.join("\n"), 24_000)
        .unwrap_or_else(|| "Dendro Capture".to_string())
}

fn google_drive_description(payload: &GoogleDriveUploadCapture, ocr_text: Option<&str>) -> String {
    google_drive_description_parts(
        &payload.captured_at,
        &payload.mode,
        payload.width,
        payload.height,
        payload.app_name.as_deref(),
        payload.window_title.as_deref(),
        ocr_text,
    )
}

fn google_drive_ocr_description(payload: &GoogleDriveOcrUpdate, ocr_text: Option<&str>) -> String {
    google_drive_description_parts(
        &payload.captured_at,
        &payload.mode,
        payload.width,
        payload.height,
        payload.app_name.as_deref(),
        payload.window_title.as_deref(),
        ocr_text,
    )
}

/// Status queries never pass secrets to or from the WebView.
#[tauri::command]
pub(crate) async fn google_drive_status() -> Result<GoogleDriveStatus, String> {
    let state = load_google_drive_state()?;
    let stored_has_client_id = state
        .as_ref()
        .map(|value| clean_google_client_id(&value.client_id).is_ok())
        .unwrap_or(false);
    let stored_has_client_secret = state
        .as_ref()
        .map(|value| clean_google_client_secret(&value.client_secret).is_ok())
        .unwrap_or(false);
    let linked = stored_has_client_id && stored_has_client_secret;
    Ok(GoogleDriveStatus {
        configured: linked,
        linked,
        has_client_secret: stored_has_client_secret,
        client_id: state.as_ref().map(|value| value.client_id.clone()),
        email: state.as_ref().and_then(|value| value.email.clone()),
        folder_id: state.as_ref().map(|value| value.folder_id.clone()),
        folder_name: state.as_ref().map(|value| value.folder_name.clone()),
    })
}

/// Links a Google account. Opens Google's consent page in the browser, waits for the redirect, then
/// creates the `DendroCapture` folder if needed and stores the refresh token.
#[tauri::command]
pub(crate) async fn google_drive_link(
    client_id: String,
    client_secret: String,
) -> Result<GoogleDriveLinkResult, String> {
    let client_id = clean_google_client_id(&client_id)?;
    let client_secret = clean_google_client_secret(&client_secret)?;
    let attempt = GOOGLE_DRIVE_LINK_ATTEMPT.fetch_add(1, Ordering::SeqCst) + 1;
    let listener = TcpListener::bind("127.0.0.1:0").map_err(err)?;
    let port = listener.local_addr().map_err(err)?.port();
    let redirect_uri = format!("http://127.0.0.1:{port}/");
    let state = oauth_random_urlsafe(32);
    let (verifier, challenge) = oauth_pkce_pair();
    let auth_url = format!(
        "{GOOGLE_AUTH_URL}?client_id={}&redirect_uri={}&response_type=code&scope={}&code_challenge={}&code_challenge_method=S256&state={}&access_type=offline&prompt=consent",
        urlencoding::encode(&client_id),
        urlencoding::encode(&redirect_uri),
        urlencoding::encode(GOOGLE_DRIVE_SCOPE),
        urlencoding::encode(&challenge),
        urlencoding::encode(&state),
    );

    tauri_plugin_opener::open_url(auth_url, None::<&str>)
        .map_err(|error| format!("Could not open Google sign-in in your browser: {error}"))?;

    let code = tauri::async_runtime::spawn_blocking(move || {
        wait_for_oauth_callback(listener, state, attempt)
    })
    .await
    .map_err(err)??;
    let client = http_client();
    let token = exchange_google_oauth_code(
        client,
        &client_id,
        &client_secret,
        &code,
        &verifier,
        &redirect_uri,
    )
    .await?;
    // Google lets the person approve the account without Drive.
    let scope = token.scope.as_deref();
    if scope.is_some_and(|scope| !scope.contains("/auth/drive.file")) {
        return Err("Google OAuth failed: access_denied".to_string());
    }
    let refresh_token = token.refresh_token.ok_or_else(|| {
        "Google did not return a refresh token. Unlink Google Drive and try linking again."
            .to_string()
    })?;
    let email = google_user_email(client, &token.access_token)
        .await
        .unwrap_or(None);
    let folder = find_or_create_google_drive_folder(client, &token.access_token).await?;
    let folder_name = folder
        .name
        .unwrap_or_else(|| GOOGLE_DRIVE_FOLDER_NAME.to_string());
    let stored = GoogleDriveStoredState {
        client_id,
        client_secret,
        refresh_token,
        email: email.clone(),
        folder_id: folder.id.clone(),
        folder_name: folder_name.clone(),
    };
    check_link_attempt(attempt)?;
    save_google_drive_state(&stored)?;

    Ok(GoogleDriveLinkResult {
        email,
        folder_id: folder.id,
        folder_name,
    })
}

/// Stops waiting for the browser.
#[tauri::command]
pub(crate) async fn google_drive_cancel_link() {
    GOOGLE_DRIVE_LINK_ATTEMPT.fetch_add(1, Ordering::SeqCst);
}

#[tauri::command]
pub(crate) async fn google_drive_unlink() -> Result<(), String> {
    clear_google_drive_state()
}

/// Uploads a capture to its day folder. Images arrive as base64 PNG; recordings are read from their
/// file.
#[tauri::command]
pub(crate) async fn google_drive_upload_capture(
    app: AppHandle,
    payload: GoogleDriveUploadCapture,
) -> Result<GoogleDriveUploadResult, String> {
    let state =
        load_google_drive_state()?.ok_or_else(|| "Google Drive is not linked".to_string())?;
    let client = http_client();
    let access_token = google_drive_access_token(client, &state).await?;
    let media_kind = normalized_media_kind(payload.media_kind.as_deref());
    let mime_type = payload
        .mime_type
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| media_mime_type(media_kind));

    let filename = safe_local_media_filename(&payload.filename, media_kind);
    let day_folder_name =
        safe_drive_folder_name(payload.day_folder_name.as_deref(), &payload.captured_at);
    let folder_id = google_drive_capture_folder(client, &access_token, state).await?;
    let day_folder = find_or_create_google_drive_child_folder(
        client,
        &access_token,
        &folder_id,
        &day_folder_name,
    )
    .await?;
    let day_folder_id = day_folder.id.clone();
    let indexable_text = if media_kind == "image" {
        payload
            .ocr_text
            .as_deref()
            .and_then(truncate_indexable_text)
    } else {
        None
    };
    let ocr_indexed = indexable_text.is_some();
    let description = google_drive_description(&payload, indexable_text.as_deref());
    let mut metadata = json!({
        "name": filename.clone(),
        "mimeType": mime_type,
        "parents": [day_folder_id],
        "description": description,
        "appProperties": {
            "dendroCaptureId": clean_drive_app_property(&payload.capture_id, 120),
            "capturedAt": clean_drive_app_property(&payload.captured_at, 64),
            "driveDayFolder": clean_drive_app_property(&day_folder_name, 120),
            "mode": clean_drive_app_property(&payload.mode, 24),
            "mediaKind": clean_drive_app_property(media_kind, 24),
            "mimeType": clean_drive_app_property(mime_type, 64),
            "width": payload.width.to_string(),
            "height": payload.height.to_string(),
            "displayWidth": payload.display_width.to_string(),
            "displayHeight": payload.display_height.to_string(),
            "scaleFactor": clean_drive_app_property(payload.scale_factor, 24),
        }
    });
    if let Some(duration_ms) = payload.duration_ms {
        metadata["appProperties"]["durationMs"] = json!(duration_ms.to_string());
    }
    if let Some(frame_rate) = payload.frame_rate {
        metadata["appProperties"]["frameRate"] = json!(frame_rate.to_string());
    }
    if let Some(has_audio) = payload.has_audio {
        metadata["appProperties"]["hasAudio"] = json!(has_audio.to_string());
    }
    if let Some(text) = indexable_text.as_deref() {
        metadata["contentHints"] = json!({ "indexableText": text });
    }

    let metadata_part = multipart::Part::bytes(serde_json::to_vec(&metadata).map_err(err)?)
        .mime_str("application/json; charset=UTF-8")
        .map_err(err)?;
    let (media_part, size) = if media_kind == "video" {
        let source_path = payload
            .file_path
            .as_deref()
            .ok_or_else(|| "Video file path is missing".to_string())?;
        let path = validated_capture_source_path(&app, source_path)?;
        let size = fs::metadata(&path).map_err(err)?.len();
        let part = multipart::Part::file(path)
            .await
            .map_err(|error| format!("Could not read video for Google Drive upload: {error}"))?
            .file_name(filename)
            .mime_str(mime_type)
            .map_err(err)?;
        (part, size)
    } else {
        let png_base64 = payload
            .png_base64
            .as_deref()
            .ok_or_else(|| "PNG data is missing".to_string())?;
        let png = BASE64.decode(png_base64.as_bytes()).map_err(err)?;
        let size = png.len() as u64;
        let part = multipart::Part::bytes(png)
            .file_name(filename)
            .mime_str(mime_type)
            .map_err(err)?;
        (part, size)
    };
    let form = multipart::Form::new()
        .part("metadata", metadata_part)
        .part("media", media_part);
    let response = client
        .post(format!("{GOOGLE_DRIVE_UPLOAD_BASE}/files"))
        .bearer_auth(access_token)
        .query(&[
            ("uploadType", "multipart"),
            ("fields", "id,name,webViewLink"),
        ])
        .timeout(upload_timeout(size))
        .multipart(form)
        .send()
        .await
        .map_err(google_reach)?;
    let uploaded: GoogleDriveFile = google_json(response, "Google Drive capture upload").await?;
    Ok(GoogleDriveUploadResult {
        file_id: uploaded.id,
        web_view_link: uploaded.web_view_link,
        folder_view_link: Some(google_drive_folder_url(&day_folder.id)),
        ocr_indexed,
    })
}

/// Adds OCR text to the description and indexable text of an uploaded capture.
#[tauri::command]
pub(crate) async fn google_drive_update_capture_ocr(
    payload: GoogleDriveOcrUpdate,
) -> Result<GoogleDriveOcrUpdateResult, String> {
    let state =
        load_google_drive_state()?.ok_or_else(|| "Google Drive is not linked".to_string())?;
    let file_id = clean_google_drive_file_id(&payload.file_id)?;
    let indexable_text = match truncate_indexable_text(&payload.ocr_text) {
        Some(text) => text,
        None => return Ok(GoogleDriveOcrUpdateResult { ocr_indexed: false }),
    };
    let client = http_client();
    let access_token = google_drive_access_token(client, &state).await?;
    let description = google_drive_ocr_description(&payload, Some(&indexable_text));
    let metadata = json!({
        "description": description,
        "contentHints": {
            "indexableText": indexable_text,
        },
        "appProperties": {
            "dendroCaptureId": clean_drive_app_property(&payload.capture_id, 120),
            "capturedAt": clean_drive_app_property(&payload.captured_at, 64),
            "mode": clean_drive_app_property(&payload.mode, 24),
            "width": payload.width.to_string(),
            "height": payload.height.to_string(),
            "displayWidth": payload.display_width.to_string(),
            "displayHeight": payload.display_height.to_string(),
            "scaleFactor": clean_drive_app_property(payload.scale_factor, 24),
        }
    });
    let response = client
        .patch(format!(
            "{GOOGLE_DRIVE_API_BASE}/files/{}",
            urlencoding::encode(&file_id)
        ))
        .bearer_auth(access_token)
        .query(&[("fields", "id")])
        .json(&metadata)
        .send()
        .await
        .map_err(google_reach)?;
    let _: GoogleDriveFile = google_json(response, "Google Drive OCR metadata update").await?;
    Ok(GoogleDriveOcrUpdateResult { ocr_indexed: true })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(port: u16, target: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        // A request can come late, and in pieces.
        for piece in ["GET ", target, " HTTP/1.1\r\nHost: 127.0", ".0.1\r\n\r\n"] {
            std::thread::sleep(Duration::from_millis(20));
            stream.write_all(piece.as_bytes()).unwrap();
        }
        let mut answer = String::new();
        let _ = stream.read_to_string(&mut answer);
        answer
    }

    /// The attempt in progress is the number 0, as no test starts one.
    fn callback() -> (u16, std::thread::JoinHandle<Result<String, String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let waiting = std::thread::spawn(move || {
            wait_for_oauth_callback(listener, "expected".to_string(), 0)
        });
        (port, waiting)
    }

    #[test]
    fn the_wait_ends_when_its_attempt_is_no_longer_the_current_one() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        assert_eq!(
            wait_for_oauth_callback(listener, "expected".to_string(), 1).unwrap_err(),
            "Google Drive linking was cancelled"
        );
    }

    #[test]
    fn the_callback_ignores_other_requests_and_returns_the_code() {
        let (port, waiting) = callback();
        drop(TcpStream::connect(("127.0.0.1", port)).unwrap());
        assert_eq!(request(port, "/favicon.ico"), "");
        assert!(request(port, "/?state=expected&code=4%2Fabc").starts_with("HTTP/1.1 200 OK"));
        assert_eq!(waiting.join().unwrap().unwrap(), "4/abc");
    }

    #[test]
    fn the_callback_refuses_a_foreign_state_and_reports_a_refusal() {
        let (port, waiting) = callback();
        request(port, "/?state=other&code=abc");
        assert!(waiting.join().unwrap().is_err());

        let (port, waiting) = callback();
        request(port, "/?state=expected&error=access_denied");
        assert!(waiting
            .join()
            .unwrap()
            .unwrap_err()
            .contains("access_denied"));
    }

    #[test]
    fn google_errors_are_read_in_every_form() {
        for (answer, reason) in [
            (
                json!({ "error": "invalid_grant", "error_description": "reason" }),
                "invalid_grant: reason",
            ),
            (
                json!({ "error": { "code": 403, "message": "reason" } }),
                "reason",
            ),
            (json!({ "error": "reason" }), "reason"),
        ] {
            assert_eq!(google_error_reason(&answer).as_deref(), Some(reason));
        }
    }
}
