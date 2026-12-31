//! The Windows recorder, which encodes Windows Graphics Capture frames and WASAPI loopback audio
//! with `windows-capture`.
//!
//! Windows sends a frame only when the screen changes, so the time limit, the stop button and the
//! sound cannot wait for one. Two threads share a [`VideoRecorder`]: the one of the capture hands
//! it the frames, and the one of the recording looks after everything else.

use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use image::{imageops, RgbaImage};
use std::{
    collections::VecDeque,
    fs,
    path::PathBuf,
    sync::{atomic::Ordering, mpsc, Arc},
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter};

use ::windows::Graphics::Capture::{GraphicsCaptureAccess, GraphicsCaptureAccessKind};
use wasapi::{
    deinitialize, initialize_mta, DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat,
};
use windows_capture::capture::{Context, GraphicsCaptureApiHandler};
use windows_capture::encoder::{
    AudioSettingsBuilder, ContainerSettingsBuilder, VideoEncoder, VideoSettingsBuilder,
    VideoSettingsSubType,
};
use windows_capture::frame::Frame;
use windows_capture::graphics_capture_api::{GraphicsCaptureApi, InternalCaptureControl};
use windows_capture::monitor::Monitor;
use windows_capture::settings::{
    ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
    MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
};

use super::{
    clock::{audio_duration, pace_frame, silence_before, AUDIO_RATE},
    even_video_dimension, recording_output_path, Registration, VideoRecordingControl,
    VideoRecordingFinished, VideoRecordingProblem, VideoRecordingRequest, VideoRecordingSession,
};
use crate::capture::{crop_screen_region, encode_png, CaptureRegionRect, Screen, ScreenGeometry};
use crate::capture_files::pending_capture_id;
use crate::util::err;

/// How often the recording thread looks at the clock, the commands and the sound.
const TICK: Duration = Duration::from_millis(15);

/// A capture normally sends its first frame at once.
const FIRST_FRAME_TIMEOUT: Duration = Duration::from_secs(5);

/// Longest wait for a recording to be under way, with the time Windows takes to prepare the encoder.
const START_TIMEOUT: Duration = Duration::from_secs(15);

/// How long a still screen goes without a frame before the last one is sent again. The encoder
/// takes pictures and sound in turn, and must not wait long for either.
const STILL_INTERVAL: Duration = Duration::from_millis(500);

/// How late sound can reach the recorder. Past that, nothing was playing.
const AUDIO_DELAY: Duration = Duration::from_millis(200);

/// Sound is recorded as 16-bit stereo.
const AUDIO_FRAME_BYTES: usize = 4;
const AUDIO_CHUNK_FRAMES: usize = 1024;

/// Region of the display frame to keep.
#[derive(Clone, Copy)]
struct VideoCrop {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

/// A recording request resolved against the current displays.
struct PreparedRecording {
    monitor: Monitor,
    scale_factor: f64,
    origin_x: i32,
    origin_y: i32,
    crop: VideoCrop,
    thumbnail_base64: Option<String>,
}

/// Settings passed to [`VideoRecorder`] when the capture session starts.
struct VideoRecorderFlags {
    output_path: PathBuf,
    crop: VideoCrop,
    frame_rate: u32,
    control: Arc<VideoRecordingControl>,
    /// Told once the first picture is recorded.
    ready: mpsc::Sender<()>,
    /// Absent for a recording without sound.
    audio: Option<mpsc::Receiver<AudioChunk>>,
}

struct AudioChunk {
    samples: Vec<u8>,
    /// Recording time at which it ends.
    end: Duration,
}

/// Capture handler that crops the frames and sends them to the encoder along with the sound.
struct VideoRecorder {
    encoder: Option<VideoEncoder>,
    control: Arc<VideoRecordingControl>,
    ready: mpsc::Sender<()>,
    crop: VideoCrop,
    /// Target time between encoded frames.
    frame_interval: Duration,
    /// Recording time at which the next frame is due to be encoded.
    next_frame_due: Option<Duration>,
    scratch: Vec<u8>,
    /// The last picture, in the layout of the encoder.
    picture: Vec<u8>,
    /// Recording time at which it was last sent.
    picture_sent: Option<Duration>,
    audio: Option<mpsc::Receiver<AudioChunk>>,
    audio_frames_sent: u64,
}

impl VideoRecorder {
    fn send_picture(&mut self, at: Duration) -> Result<(), String> {
        // The encoder needs a later time for each picture.
        if self.picture_sent.is_some_and(|sent| at <= sent) {
            return Ok(());
        }
        if let Some(encoder) = self.encoder.as_mut() {
            // Timestamps are in units of 100 ns.
            encoder
                .send_frame_buffer(&self.picture, (at.as_nanos() / 100) as i64)
                .map_err(err)?;
            self.picture_sent = Some(at);
        }
        Ok(())
    }

    fn send_samples(&mut self, samples: &[u8]) -> Result<(), String> {
        if let Some(encoder) = self.encoder.as_mut() {
            encoder.send_audio_buffer(samples, 0).map_err(err)?;
            self.audio_frames_sent += (samples.len() / AUDIO_FRAME_BYTES) as u64;
        }
        Ok(())
    }

    fn send_silence(&mut self, until: Duration) -> Result<(), String> {
        match silence_before(self.audio_frames_sent, until) {
            0 => Ok(()),
            frames => self.send_samples(&vec![0; frames as usize * AUDIO_FRAME_BYTES]),
        }
    }

    /// Sends the sound received so far, then silence up to `until`.
    fn send_audio(&mut self, until: Duration) -> Result<(), String> {
        if self.audio.is_none() {
            return Ok(());
        }
        while let Some(mut chunk) = self.audio.as_ref().and_then(|audio| audio.try_recv().ok()) {
            if self.control.audio_muted.load(Ordering::Relaxed) {
                chunk.samples.fill(0);
            }
            let frames = (chunk.samples.len() / AUDIO_FRAME_BYTES) as u64;
            self.send_silence(chunk.end.saturating_sub(audio_duration(frames)))?;
            self.send_samples(&chunk.samples)?;
        }
        self.send_silence(until)
    }

    /// Feeds the encoder between two frames.
    fn keep_up(&mut self) -> Result<(), String> {
        let elapsed = self.control.elapsed();
        self.send_audio(elapsed.saturating_sub(AUDIO_DELAY))?;
        match self.picture_sent {
            Some(sent) if elapsed >= sent + STILL_INTERVAL => self.send_picture(elapsed),
            _ => Ok(()),
        }
    }

    /// Completes the file. The last picture stays until the end.
    fn finish(&mut self, duration: Duration) -> Result<(), String> {
        if self.picture_sent.is_none() {
            return Err("The display sent no picture to record".to_string());
        }
        self.send_audio(duration)?;
        // The encoder shows the last picture for as long as the one before it.
        self.send_picture(duration.saturating_sub(self.frame_interval))?;
        self.send_picture(duration)?;
        match self.encoder.take() {
            Some(encoder) => encoder.finish().map_err(err),
            None => Ok(()),
        }
    }
}

/// Copies a BGRA frame into `output` with its rows in reverse order, since the encoder takes
/// bottom-up frames.
fn copy_bgra_top_down_to_bottom_up(
    source: &[u8],
    width: u32,
    height: u32,
    output: &mut Vec<u8>,
) -> Result<(), String> {
    let row_len = width as usize * 4;
    let frame_len = row_len
        .checked_mul(height as usize)
        .ok_or_else(|| "Captured video frame is too large".to_string())?;
    if source.len() < frame_len {
        return Err("Captured video frame buffer was shorter than expected".to_string());
    }
    output.resize(frame_len, 0);
    for y in 0..height as usize {
        let source_start = y * row_len;
        let output_start = (height as usize - 1 - y) * row_len;
        output[output_start..output_start + row_len]
            .copy_from_slice(&source[source_start..source_start + row_len]);
    }
    Ok(())
}

impl GraphicsCaptureApiHandler for VideoRecorder {
    type Flags = VideoRecorderFlags;
    type Error = String;

    fn new(ctx: Context<Self::Flags>) -> Result<Self, Self::Error> {
        let flags = ctx.flags;
        let video_settings = VideoSettingsBuilder::new(flags.crop.width, flags.crop.height)
            .sub_type(VideoSettingsSubType::H264)
            .frame_rate(flags.frame_rate)
            .bitrate(12_000_000);
        let audio_settings = AudioSettingsBuilder::default().disabled(flags.audio.is_none());
        let encoder = VideoEncoder::new(
            video_settings,
            audio_settings,
            ContainerSettingsBuilder::default(),
            &flags.output_path,
        )
        .map_err(err)?;

        Ok(Self {
            encoder: Some(encoder),
            control: flags.control,
            ready: flags.ready,
            crop: flags.crop,
            frame_interval: Duration::from_secs(1) / flags.frame_rate,
            next_frame_due: None,
            scratch: Vec::new(),
            picture: Vec::new(),
            picture_sent: None,
            audio: flags.audio,
            audio_frames_sent: 0,
        })
    }

    fn on_frame_arrived(
        &mut self,
        frame: &mut Frame,
        _: InternalCaptureControl,
    ) -> Result<(), Self::Error> {
        let first = self.picture_sent.is_none();
        if self.control.ended() || !(first || self.control.clock().running()) {
            return Ok(());
        }
        let crop = self.crop;
        let (end_x, end_y) = (crop.x + crop.width, crop.y + crop.height);
        if end_x > frame.width() || end_y > frame.height() {
            // The display can change size during a recording. The last picture then stays.
            return if first {
                Err("Selected video region is outside the captured display".to_string())
            } else {
                Ok(())
            };
        }
        if first {
            self.control.clock().start(Instant::now());
        }
        let elapsed = self.control.elapsed();
        if !pace_frame(elapsed, &mut self.next_frame_due, self.frame_interval) {
            return Ok(());
        }

        let buffer = frame
            .buffer_crop(crop.x, crop.y, end_x, end_y)
            .map_err(err)?;
        copy_bgra_top_down_to_bottom_up(
            buffer.as_nopadding_buffer(&mut self.scratch),
            crop.width,
            crop.height,
            &mut self.picture,
        )?;
        self.send_picture(elapsed)?;
        if first {
            let _ = self.ready.send(());
        }
        Ok(())
    }
}

/// Optional Graphics Capture settings, each requested only when the running Windows build
/// supports it. `windows-capture` rejects a setting the system lacks, and the recording would not
/// start at all.
///
/// - Hiding the capture border needs Windows 11 or Windows Server 2022 (build 20348), and
///   [`allow_borderless`]. On Windows 10 the system draws its yellow border around the display
///   while recording.
/// - The minimum update interval needs Windows 11 24H2 (build 26100). Without it,
///   only `pace_frame` holds frames back.
/// - Choosing whether the cursor is captured needs Windows 10 2004 (build 19041). Older builds
///   capture it by default.
struct CaptureOptions {
    cursor: CursorCaptureSettings,
    border: DrawBorderSettings,
    update_interval: MinimumUpdateIntervalSettings,
}

impl CaptureOptions {
    fn supported(frame_rate: u32) -> Self {
        // A failed check counts as unsupported: the default settings are always accepted.
        Self::with_support(
            GraphicsCaptureApi::is_cursor_settings_supported().unwrap_or(false),
            GraphicsCaptureApi::is_border_settings_supported().unwrap_or(false),
            GraphicsCaptureApi::is_minimum_update_interval_supported().unwrap_or(false),
            frame_rate,
        )
    }

    fn with_support(cursor: bool, border: bool, update_interval: bool, frame_rate: u32) -> Self {
        Self {
            cursor: if cursor {
                CursorCaptureSettings::WithCursor
            } else {
                CursorCaptureSettings::Default
            },
            border: if border {
                DrawBorderSettings::WithoutBorder
            } else {
                DrawBorderSettings::Default
            },
            update_interval: if update_interval {
                MinimumUpdateIntervalSettings::Custom(Duration::from_secs(1) / frame_rate.max(1))
            } else {
                MinimumUpdateIntervalSettings::Default
            },
        }
    }
}

/// Resolves the display and crop of a request, and takes the thumbnail sent with the finished
/// recording.
fn prepare_request(request: &VideoRecordingRequest) -> Result<PreparedRecording, String> {
    let screens = Screen::all().map_err(err)?;
    let (screen, rect) = if request.mode == "fullscreen" {
        let screen = screens
            .iter()
            .find(|screen| {
                request
                    .monitor_id
                    .is_none_or(|id| screen.display_info.id == id)
            })
            .ok_or("Selected display was not found")?;
        (screen, None)
    } else {
        let rect = request.rect.as_ref().ok_or("Video area is missing")?;
        let screen = screens
            .iter()
            .find(|screen| {
                let info = screen.display_info;
                rect.x >= info.x
                    && rect.y >= info.y
                    && rect.x < info.x + info.width as i32
                    && rect.y < info.y + info.height as i32
            })
            .ok_or("Selected area is not on a display")?;
        (screen, Some(rect))
    };

    let info = screen.display_info;
    let (origin_x, origin_y) = rect.map_or((info.x, info.y), |rect| (rect.x, rect.y));
    let (x, y) = ((origin_x - info.x) as u32, (origin_y - info.y) as u32);
    let (width, height) = rect.map_or((info.width, info.height), |rect| (rect.width, rect.height));
    Ok(PreparedRecording {
        monitor: screen.capture_monitor()?,
        scale_factor: f64::from(info.scale_factor),
        origin_x,
        origin_y,
        crop: VideoCrop {
            x,
            y,
            width: even_video_dimension(width.min(info.width - x)),
            height: even_video_dimension(height.min(info.height - y)),
        },
        thumbnail_base64: thumbnail(screen, rect).ok(),
    })
}

/// Records system audio through WASAPI loopback until the recording ends. Sound is dropped during
/// a pause.
fn record_loopback(
    chunks: &mpsc::SyncSender<AudioChunk>,
    control: &VideoRecordingControl,
) -> Result<(), Box<dyn std::error::Error>> {
    let device = DeviceEnumerator::new()?.get_default_device(&Direction::Render)?;
    let mut client = device.get_iaudioclient()?;
    let format = WaveFormat::new(16, 16, &SampleType::Int, AUDIO_RATE as usize, 2, None);
    let (_, min_time) = client.get_device_period()?;
    client.initialize_client(
        &format,
        &Direction::Capture,
        &StreamMode::EventsShared {
            autoconvert: true,
            buffer_duration_hns: min_time,
        },
    )?;
    let event = client.set_get_eventhandle()?;
    let capture = client.get_audiocaptureclient()?;
    let mut samples = VecDeque::<u8>::new();
    client.start_stream()?;

    while !control.ended() {
        while capture
            .get_next_packet_size()?
            .is_some_and(|frames| frames > 0)
        {
            capture.read_from_device_to_deque(&mut samples)?;
        }
        let (running, now) = {
            let clock = control.clock();
            (clock.running(), clock.elapsed(Instant::now()))
        };
        if !running {
            samples.clear();
        }
        while samples.len() >= AUDIO_CHUNK_FRAMES * AUDIO_FRAME_BYTES {
            let chunk = samples
                .drain(..AUDIO_CHUNK_FRAMES * AUDIO_FRAME_BYTES)
                .collect();
            let waiting = audio_duration((samples.len() / AUDIO_FRAME_BYTES) as u64);
            // The recorder puts silence where a chunk is missing.
            let _ = chunks.try_send(AudioChunk {
                samples: chunk,
                end: now.saturating_sub(waiting),
            });
        }
        // Not signaled while nothing plays.
        let _ = event.wait_for_event(100);
    }
    client.stop_stream()?;
    Ok(())
}

/// Asks Windows for the right to record without its yellow border. It is granted without a question,
/// but the border stays when nobody asks.
fn allow_borderless() {
    // Older versions of Windows do not know the request.
    let _ = GraphicsCaptureAccess::RequestAccessAsync(GraphicsCaptureAccessKind::Borderless)
        .and_then(|request| request.join());
}

/// Runs a recording until it is stopped, canceled or `limit` long, and returns its duration.
fn record(
    monitor: Monitor,
    flags: VideoRecorderFlags,
    limit: Duration,
) -> Result<Duration, String> {
    let control = flags.control.clone();
    allow_borderless();
    let options = CaptureOptions::supported(flags.frame_rate);
    let capture = VideoRecorder::start_free_threaded(Settings::new(
        monitor,
        options.cursor,
        options.border,
        SecondaryWindowSettings::Default,
        options.update_interval,
        DirtyRegionSettings::Default,
        ColorFormat::Bgra8,
        flags,
    ))
    .map_err(err)?;
    let recorder = capture.callback();
    let started = Instant::now();
    let mut watched = Ok(());
    // The capture ends by itself after an error, or when its display is unplugged.
    while watched.is_ok() && !control.ended() && !capture.is_finished() && control.elapsed() < limit
    {
        let mut recorder = recorder.lock();
        if recorder.picture_sent.is_none() && started.elapsed() > FIRST_FRAME_TIMEOUT {
            break;
        }
        watched = recorder.keep_up();
        drop(recorder);
        thread::sleep(TICK);
    }

    let duration = control.elapsed().min(limit);
    control.stopped.store(true, Ordering::Relaxed);
    let stopped = capture.stop().map_err(err);
    watched.and(stopped)?;
    // Without `finish`, the encoder is dropped and its file thrown away.
    if !control.cancelled.load(Ordering::Relaxed) {
        recorder.lock().finish(duration)?;
    }
    Ok(duration)
}

/// Runs `work` with COM available to its thread.
fn with_com<T>(work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    initialize_mta().ok().map_err(err)?;
    let result = work();
    deinitialize();
    result
}

/// Starts a recording on its own thread, and returns once it is under way: stopped before its first
/// picture, it would be empty. The duration is clamped to 1 to 120 seconds and the frame rate to 1
/// to 30 fps.
pub(super) fn start(
    app: AppHandle,
    request: VideoRecordingRequest,
) -> Result<VideoRecordingSession, String> {
    let id = pending_capture_id(&request.id)?.to_string();
    let limit = Duration::from_millis(request.duration_ms.clamp(1_000, 120_000));
    let frame_rate = request.frame_rate.clamp(1, 30);
    let registration = Registration::new(&id)?;
    let PreparedRecording {
        monitor,
        scale_factor,
        origin_x,
        origin_y,
        crop,
        thumbnail_base64,
    } = prepare_request(&request)?;
    let output_path = recording_output_path(&app, &id)?;
    let _ = fs::remove_file(&output_path);

    let session = VideoRecordingSession { id: id.clone() };
    let control = registration.control.clone();
    let (ready, first_picture) = mpsc::channel();
    thread::Builder::new()
        .name("Capture recorder".to_string())
        .spawn(move || {
            let mut audio = None;
            let mut audio_thread = None;
            if request.include_audio {
                let (sender, receiver) = mpsc::sync_channel(64);
                let control = control.clone();
                audio = Some(receiver);
                // Without a sound device, the recording goes on in silence.
                audio_thread = thread::Builder::new()
                    .name("Capture loopback".to_string())
                    .spawn(move || with_com(|| record_loopback(&sender, &control).map_err(err)))
                    .ok();
            }
            let flags = VideoRecorderFlags {
                output_path: output_path.clone(),
                crop,
                frame_rate,
                control: control.clone(),
                // This thread keeps the original, so a failure is announced before `start` returns.
                ready: ready.clone(),
                audio,
            };
            let result = with_com(|| record(monitor, flags, limit));

            // Ends the audio thread however the capture ended.
            control.stopped.store(true, Ordering::Relaxed);
            if let Some(thread) = audio_thread {
                let _ = thread.join();
            }
            // Over before anyone is told, so that controls still loading find nothing to control.
            drop(registration);
            let (event, message) = match result {
                _ if control.cancelled.load(Ordering::Relaxed) => (
                    "video-recording-cancelled",
                    "Recording cancelled".to_string(),
                ),
                Err(error) => ("video-recording-error", error),
                Ok(duration) => {
                    let _ = app.emit(
                        "video-recording-finished",
                        VideoRecordingFinished {
                            id,
                            file_path: output_path.to_string_lossy().to_string(),
                            width: crop.width,
                            height: crop.height,
                            display_width: crop.width,
                            display_height: crop.height,
                            scale_factor,
                            origin_x,
                            origin_y,
                            duration_ms: (duration.as_millis() as u64).max(1),
                            frame_rate,
                            has_audio: request.include_audio,
                            thumbnail_base64,
                        },
                    );
                    return;
                }
            };
            let _ = fs::remove_file(&output_path);
            let _ = app.emit(event, VideoRecordingProblem { id, message });
        })
        .map_err(|error| format!("Could not start video recording: {error}"))?;
    // Fails at once when the recording has already ended. Its event tells why.
    let _ = first_picture.recv_timeout(START_TIMEOUT);
    Ok(session)
}

/// Picture of the recorded display or area, taken when the recording starts.
fn thumbnail(screen: &Screen, rect: Option<&CaptureRegionRect>) -> Result<String, String> {
    let image = screen.capture()?;
    let image = match rect {
        Some(rect) => crop_screen_region(&image, ScreenGeometry::of(screen), rect),
        None => image,
    };
    thumbnail_base64(image, 420)
}

/// Scales an image down to `max_width` (never up) and encodes it as a base64 PNG.
fn thumbnail_base64(image: RgbaImage, max_width: u32) -> Result<String, String> {
    let scale = (max_width as f64 / image.width().max(1) as f64).min(1.0);
    let thumb = if scale < 0.999 {
        imageops::resize(
            &image,
            ((image.width() as f64) * scale).round().max(1.0) as u32,
            ((image.height() as f64) * scale).round().max(1.0) as u32,
            imageops::FilterType::Triangle,
        )
    } else {
        image
    };
    let (png, _, _) = encode_png(thumb, 1.0)?;
    Ok(BASE64.encode(png))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsupported_capture_options_fall_back_to_the_defaults() {
        let options = CaptureOptions::with_support(false, false, false, 30);
        assert!(options.cursor == CursorCaptureSettings::Default);
        assert!(options.border == DrawBorderSettings::Default);
        assert!(options.update_interval == MinimumUpdateIntervalSettings::Default);

        let options = CaptureOptions::with_support(true, true, true, 30);
        assert!(options.cursor == CursorCaptureSettings::WithCursor);
        assert!(options.border == DrawBorderSettings::WithoutBorder);
        assert!(
            options.update_interval
                == MinimumUpdateIntervalSettings::Custom(Duration::from_secs(1) / 30)
        );
    }
}
