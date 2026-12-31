//! The four sounds the headset adds to Windows, and how to change them without leaving half of the
//! change behind.

use serde::{Deserialize, Serialize};

use crate::problem::{Problem, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Value {
    /// In percent.
    pub level: u8,
    pub muted: bool,
}

/// Game, voices, microphone and stream. `None` when Windows does not show it.
pub type Levels = [Option<Value>; 4];

pub trait Controls {
    fn get(&self, i: usize) -> Result<Value>;
    fn volume(&self, i: usize, level: u8) -> Result<()>;
    fn mute(&self, i: usize, muted: bool) -> Result<()>;
}

/// Which of the four a name such as « Speakers (2- A50 X Game) » is.
pub fn channel(name: &str, capture: bool) -> Option<usize> {
    let name = name.to_ascii_lowercase();
    let part = name
        .rsplit_once('(')
        .map_or(name.as_str(), |(_, inside)| inside.trim_end_matches(')'));
    let label = part
        .split_once("- ")
        .filter(|(count, _)| count.chars().all(|c| c.is_ascii_digit()))
        .map_or(part, |(_, label)| label);
    match (label.trim(), capture) {
        ("a50 x game", false) => Some(0),
        ("a50 x voice", false) => Some(1),
        ("a50 x mic" | "a50 x mic out", true) => Some(2),
        ("a50 x stream out", true) => Some(3),
        _ => None,
    }
}

fn set(controls: &impl Controls, i: usize, old: Value, next: Value) -> Result<()> {
    // In an order that never lets a louder sound through.
    if next.muted && !old.muted {
        controls.mute(i, true)?;
    }
    if old.level != next.level {
        controls.volume(i, next.level)?;
    }
    if old.muted && !next.muted {
        controls.mute(i, false)?;
    }
    if controls.get(i)? == next {
        Ok(())
    } else {
        Err(Problem::ChannelRefused)
    }
}

pub fn apply(controls: &impl Controls, shown: Levels, wanted: Levels) -> Result<()> {
    let mut changes = Vec::new();
    for (i, (old, next)) in shown.into_iter().zip(wanted).enumerate() {
        if old == next {
            continue;
        }
        let (Some(old), Some(next)) = (old, next) else {
            return Err(Problem::NoChannels);
        };
        if next.level > 100 {
            return Err(Problem::Invalid);
        }
        if controls.get(i)? != old {
            return Err(Problem::Changed);
        }
        changes.push((i, old, next));
    }
    for (done, &(i, old, next)) in changes.iter().enumerate() {
        let Err(problem) = set(controls, i, old, next) else {
            continue;
        };
        let mut restored = true;
        for &(j, old, next) in changes[..=done].iter().rev() {
            restored &= controls.get(j).is_ok_and(|now| {
                // Someone else is moving it: leave it to them.
                now == old
                    || ([old.level, next.level].contains(&now.level)
                        && set(controls, j, now, old).is_ok())
            });
        }
        return Err(if restored { problem } else { Problem::Partial });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn only_the_channels_of_the_headset() {
        assert_eq!(channel("Casque (2- A50 X Game)", false), Some(0));
        assert_eq!(channel("A50 X Voice", false), Some(1));
        assert_eq!(channel("Microphone (A50 X Mic Out)", true), Some(2));
        assert_eq!(channel("Ligne (3- A50 X Stream Out)", true), Some(3));
        assert_eq!(channel("A50 X Game", true), None);
        assert_eq!(channel("A50 X Mic test", true), None);
        assert_eq!(channel("Autre A50 X Mic", true), None);
    }

    struct Virtual {
        values: Cell<[Value; 4]>,
        fail: Cell<bool>,
    }

    impl Virtual {
        fn change(&self, i: usize, change: impl Fn(&mut Value)) {
            let mut values = self.values.get();
            change(&mut values[i]);
            self.values.set(values);
        }
    }

    impl Controls for Virtual {
        fn get(&self, i: usize) -> Result<Value> {
            Ok(self.values.get()[i])
        }

        fn volume(&self, i: usize, level: u8) -> Result<()> {
            self.change(i, |value| value.level = level);
            Ok(())
        }

        fn mute(&self, i: usize, muted: bool) -> Result<()> {
            if self.fail.replace(false) {
                return Err(Problem::ChannelRefused);
            }
            self.change(i, |value| value.muted = muted);
            Ok(())
        }
    }

    #[test]
    fn levels_are_checked_and_put_back() {
        let old = [Value {
            level: 42,
            muted: false,
        }; 4];
        let controls = Virtual {
            values: Cell::new(old),
            fail: Cell::new(true),
        };
        let mut next = old;
        next[0].level = 30;
        next[2].muted = true;
        let change = || apply(&controls, old.map(Some), next.map(Some));
        assert_eq!(change(), Err(Problem::ChannelRefused));
        assert_eq!(controls.values.get(), old);
        assert_eq!(change(), Ok(()));
        assert_eq!(controls.values.get(), next);
        assert_eq!(change(), Err(Problem::Changed));
        assert_eq!(controls.values.get(), next);
    }
}
