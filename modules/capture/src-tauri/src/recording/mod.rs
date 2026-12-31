//! Video recording of a display or an area, available on Windows.
//!
//! Frames come from Windows Graphics Capture and are encoded to H.264 MP4 by `windows-capture`;
//! system audio is recorded through WASAPI loopback. Each recording runs on its own thread and
//! reports how it ended through a `video-recording-*` event.

// Other systems only compile this module for its tests.
#![cfg_attr(not(target_os = "windows"), allow(dead_code))]

use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard, OnceLock, PoisonError,
    },
    time::{Duration, Instant},
};
use tauri::AppHandle;

use crate::capture::CaptureRegionRect;
use crate::capture_files::{app_data_root, pending_capture_id};
use crate::util::err;

mod clock;
#[cfg(target_os = "windows")]
mod windows;

use clock::RecordingClock;

/// Recordings in progress, keyed by capture id.
static VIDEO_RECORDINGS: OnceLock<Mutex<HashMap<String, Arc<VideoRecordingControl>>>> =
    OnceLock::new();

/// Parameters of a recording. `mode` is `fullscreen`, which records `monitor_id`, or an area mode,
/// which records `rect`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct VideoRecordingRequest {
    id: String,
    mode: String,
    monitor_id: Option<u32>,
    rect: Option<CaptureRegionRect>,
    duration_ms: u64,
    frame_rate: u32,
    include_audio: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct VideoRecordingSession {
    id: String,
}

/// Payload of the `video-recording-finished` event.
#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub(crate) struct VideoRecordingFinished {
    id: String,
    file_path: String,
    width: u32,
    height: u32,
    /// A recording is never scaled, so this is its size too.
    display_width: u32,
    display_height: u32,
    scale_factor: f64,
    origin_x: i32,
    origin_y: i32,
    /// Recorded time, without the pauses.
    duration_ms: u64,
    frame_rate: u32,
    has_audio: bool,
    thumbnail_base64: Option<String>,
}

/// Payload of the `video-recording-cancelled` and `video-recording-error` events.
#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub(crate) struct VideoRecordingProblem {
    id: String,
    message: String,
}

/// Shared by the commands that control a recording and the threads that run it.
#[derive(Default)]
struct VideoRecordingControl {
    clock: Mutex<RecordingClock>,
    stopped: AtomicBool,
    cancelled: AtomicBool,
    audio_muted: AtomicBool,
}

impl VideoRecordingControl {
    fn clock(&self) -> MutexGuard<'_, RecordingClock> {
        self.clock.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn elapsed(&self) -> Duration {
        self.clock().elapsed(Instant::now())
    }

    fn ended(&self) -> bool {
        self.stopped.load(Ordering::Relaxed) || self.cancelled.load(Ordering::Relaxed)
    }
}

/// Keeps a recording within reach of the commands until its thread ends, however it ends.
struct Registration {
    id: String,
    control: Arc<VideoRecordingControl>,
}

impl Registration {
    fn new(id: &str) -> Result<Self, String> {
        let control = Arc::<VideoRecordingControl>::default();
        let mut recordings = video_recordings().lock().map_err(err)?;
        if recordings.contains_key(id) {
            return Err("Recording session already exists".to_string());
        }
        recordings.insert(id.to_string(), control.clone());
        Ok(Self {
            id: id.to_string(),
            control,
        })
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        if let Ok(mut recordings) = video_recordings().lock() {
            recordings.remove(&self.id);
        }
    }
}

fn video_recordings() -> &'static Mutex<HashMap<String, Arc<VideoRecordingControl>>> {
    VIDEO_RECORDINGS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn get_video_recording_control(id: &str) -> Result<Arc<VideoRecordingControl>, String> {
    let id = pending_capture_id(id)?;
    let recordings = video_recordings().lock().map_err(err)?;
    recordings
        .get(id)
        .cloned()
        .ok_or_else(|| "Recording session was not found".to_string())
}

#[tauri::command]
pub(crate) fn set_video_recording_paused(id: String, paused: bool) -> Result<(), String> {
    let control = get_video_recording_control(&id)?;
    control.clock().set_paused(paused, Instant::now());
    Ok(())
}

#[tauri::command]
pub(crate) fn stop_video_recording(id: String) -> Result<(), String> {
    let control = get_video_recording_control(&id)?;
    control.stopped.store(true, Ordering::Relaxed);
    Ok(())
}

#[tauri::command]
pub(crate) fn cancel_video_recording(id: String) -> Result<(), String> {
    let control = get_video_recording_control(&id)?;
    // Once stopped, the file is being completed and is kept.
    if !control.stopped.load(Ordering::Relaxed) {
        control.cancelled.store(true, Ordering::Relaxed);
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn set_video_recording_audio_muted(id: String, muted: bool) -> Result<(), String> {
    let control = get_video_recording_control(&id)?;
    control.audio_muted.store(muted, Ordering::Relaxed);
    Ok(())
}

/// Working file of a recording in the app data folder, used until it is saved to the library.
fn recording_output_path(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
    let id = pending_capture_id(id)?;
    let dir = app_data_root(app)?.join("recordings");
    fs::create_dir_all(&dir).map_err(err)?;
    Ok(dir.join(format!("{id}.mp4")))
}

/// Deletes the files of recordings cut short. One that could not be saved to the library is only
/// here, so files stay for a month.
pub(crate) fn clear_old_recordings(app: &AppHandle) {
    const MONTH: Duration = Duration::from_secs(30 * 24 * 60 * 60);
    let Some(items) = app_data_root(app)
        .ok()
        .and_then(|root| fs::read_dir(root.join("recordings")).ok())
    else {
        return;
    };
    for item in items.flatten() {
        let age = item
            .metadata()
            .and_then(|meta| meta.modified())
            .map(|time| time.elapsed().unwrap_or_default());
        if age.is_ok_and(|age| age > MONTH) {
            let _ = fs::remove_file(item.path());
        }
    }
}

/// Rounds a size down to an even number, at least 2, as the H.264 encoder requires.
fn even_video_dimension(value: u32) -> u32 {
    if value <= 2 {
        2
    } else if value.is_multiple_of(2) {
        value
    } else {
        value - 1
    }
}

/// Starts a recording and returns once its first picture is recorded. The outcome arrives later as a
/// `video-recording-finished`, `video-recording-cancelled` or `video-recording-error` event.
#[tauri::command]
pub(crate) async fn start_video_recording(
    app: AppHandle,
    request: VideoRecordingRequest,
) -> Result<VideoRecordingSession, String> {
    #[cfg(target_os = "windows")]
    {
        tauri::async_runtime::spawn_blocking(move || windows::start(app, request))
            .await
            .map_err(err)?
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (app, request);
        Err("Video recording is currently available on Windows only".to_string())
    }
}
