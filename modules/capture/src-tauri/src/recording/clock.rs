//! Recording time, and what keeps picture and sound on it.

use std::time::{Duration, Instant};

pub(super) const AUDIO_RATE: u32 = 48_000;

/// Gaps shorter than this between two pieces of sound come from the clocks, not from silence.
const AUDIO_TOLERANCE: Duration = Duration::from_millis(60);

/// Time recorded so far, without the pauses. It starts with the first picture, so that picture and
/// sound count from the same moment.
#[derive(Default)]
pub(super) struct RecordingClock {
    started: Option<Instant>,
    paused_since: Option<Instant>,
    paused_total: Duration,
}

impl RecordingClock {
    pub(super) fn start(&mut self, now: Instant) {
        if self.started.is_some() {
            return;
        }
        self.started = Some(now);
        // A pause asked for before the first picture lasts from the start.
        self.paused_since = self.paused_since.map(|_| now);
    }

    pub(super) fn set_paused(&mut self, paused: bool, now: Instant) {
        if paused {
            self.paused_since.get_or_insert(now);
        } else if let Some(since) = self.paused_since.take() {
            if self.started.is_some() {
                self.paused_total += now.saturating_duration_since(since);
            }
        }
    }

    pub(super) fn running(&self) -> bool {
        self.started.is_some() && self.paused_since.is_none()
    }

    /// Stands still during a pause.
    pub(super) fn elapsed(&self, now: Instant) -> Duration {
        let Some(started) = self.started else {
            return Duration::ZERO;
        };
        self.paused_since
            .unwrap_or(now)
            .saturating_duration_since(started)
            .saturating_sub(self.paused_total)
    }
}

/// Length of `frames` audio frames.
pub(super) fn audio_duration(frames: u64) -> Duration {
    Duration::from_nanos(frames * 1_000_000_000 / u64::from(AUDIO_RATE))
}

/// Audio frames of silence to add after the `sent` ones so that the next sound starts at `start`.
///
/// The encoder places sound by counting what it was given. Windows sends none while nothing plays,
/// so without this every later sound would come too early.
pub(super) fn silence_before(sent: u64, start: Duration) -> u64 {
    let missing = start.saturating_sub(audio_duration(sent));
    if missing <= AUDIO_TOLERANCE {
        return 0;
    }
    (missing.as_nanos() * u128::from(AUDIO_RATE) / 1_000_000_000) as u64
}

/// Decides whether a frame arriving at `elapsed` is encoded, and moves `next_due` along.
///
/// Deadlines follow a fixed grid of `interval`, so a display refreshing faster than the frame
/// rate averages out to the frame rate. A quarter interval of slack keeps frames that arrive
/// slightly early. After a gap (a still screen sends no frames) the grid restarts from the frame
/// that ends it.
pub(super) fn pace_frame(
    elapsed: Duration,
    next_due: &mut Option<Duration>,
    interval: Duration,
) -> bool {
    match *next_due {
        Some(due) if elapsed + interval / 4 < due => false,
        Some(due) => {
            let next = due + interval;
            *next_due = Some(if next + interval < elapsed {
                elapsed + interval
            } else {
                next
            });
            true
        }
        None => {
            *next_due = Some(elapsed + interval);
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    #[test]
    fn the_clock_starts_with_the_first_picture() {
        let origin = Instant::now();
        let mut clock = RecordingClock::default();
        assert!(!clock.running());
        assert_eq!(clock.elapsed(origin + ms(900)), Duration::ZERO);
        clock.start(origin + ms(1_000));
        clock.start(origin + ms(1_500));
        assert!(clock.running());
        assert_eq!(clock.elapsed(origin + ms(3_000)), ms(2_000));
    }

    #[test]
    fn pauses_do_not_count() {
        let origin = Instant::now();
        let mut clock = RecordingClock::default();
        clock.start(origin);
        clock.set_paused(true, origin + ms(1_000));
        clock.set_paused(true, origin + ms(1_800));
        assert!(!clock.running());
        assert_eq!(clock.elapsed(origin + ms(5_000)), ms(1_000));
        clock.set_paused(false, origin + ms(6_000));
        clock.set_paused(false, origin + ms(6_500));
        assert_eq!(clock.elapsed(origin + ms(7_000)), ms(2_000));
        clock.set_paused(true, origin + ms(8_000));
        assert_eq!(clock.elapsed(origin + ms(9_000)), ms(3_000));
        clock.set_paused(false, origin + ms(10_000));
        assert_eq!(clock.elapsed(origin + ms(10_500)), ms(3_500));
    }

    #[test]
    fn a_pause_before_the_first_picture_lasts_from_the_start() {
        let origin = Instant::now();
        let mut clock = RecordingClock::default();
        clock.set_paused(true, origin);
        clock.start(origin + ms(400));
        assert!(!clock.running());
        assert_eq!(clock.elapsed(origin + ms(900)), Duration::ZERO);
        clock.set_paused(false, origin + ms(1_000));
        assert_eq!(clock.elapsed(origin + ms(1_200)), ms(200));

        let mut clock = RecordingClock::default();
        clock.set_paused(true, origin);
        clock.set_paused(false, origin + ms(300));
        clock.start(origin + ms(400));
        assert_eq!(clock.elapsed(origin + ms(500)), ms(100));
    }

    #[test]
    fn silence_fills_the_gaps_in_the_sound() {
        // Sound that follows on, give or take the clocks.
        assert_eq!(silence_before(0, Duration::ZERO), 0);
        assert_eq!(silence_before(48_000, ms(1_000)), 0);
        assert_eq!(silence_before(48_000, ms(1_050)), 0);
        assert_eq!(silence_before(48_000, ms(900)), 0);
        // Nothing played for two seconds.
        assert_eq!(silence_before(48_000, ms(3_000)), 96_000);
        assert_eq!(audio_duration(48_000 + 96_000), ms(3_000));
    }

    /// Frames kept out of one second of a display refreshing `hz` times per second.
    fn kept_per_second(hz: u32) -> u32 {
        let interval = Duration::from_secs(1) / 30;
        let mut next_due = None;
        (0..hz)
            .filter(|&index| {
                pace_frame(Duration::from_secs(1) * index / hz, &mut next_due, interval)
            })
            .count() as u32
    }

    #[test]
    fn frames_are_paced_to_the_frame_rate() {
        for hz in [30, 60, 75, 120, 144, 165, 240] {
            let kept = kept_per_second(hz);
            assert!((29..=31).contains(&kept), "{hz} Hz: kept {kept} frames");
        }
    }

    #[test]
    fn pacing_restarts_after_a_still_screen() {
        let interval = Duration::from_secs(1) / 30;
        let mut next_due = None;
        assert!(pace_frame(ms(0), &mut next_due, interval));
        assert!(!pace_frame(ms(10), &mut next_due, interval));
        // Nothing for two seconds, then frames at 60 Hz again: the first one is kept, and the
        // following ones are not all kept to catch up on the missed deadlines.
        assert!(pace_frame(ms(2000), &mut next_due, interval));
        assert!(!pace_frame(ms(2017), &mut next_due, interval));
        assert!(pace_frame(ms(2034), &mut next_due, interval));
    }
}
