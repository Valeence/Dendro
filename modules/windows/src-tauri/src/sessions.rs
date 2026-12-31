//! Follows the windows that have been placed, and places by themselves those with an automatic rule.

use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

use crate::{
    desktop::{inspect, Window},
    frame::{identity, Placed, Problem, Shape},
    matching::{best, contains, is_cs2},
    rules::Rule,
};

/// How long a window has to stay in front before its rule applies.
const STABLE: Duration = Duration::from_millis(340);
/// How long a window has to answer a placement.
const SETTLE: Duration = Duration::from_millis(600);
/// How long a window that has just been put back is left alone.
const PAUSE: Duration = Duration::from_millis(1500);

#[derive(Clone)]
struct Profile {
    rule: Rule,
    exe: Vec<u16>,
    title: Vec<u16>,
}

impl Profile {
    fn new(rule: &Rule) -> Self {
        Self {
            exe: rule.exe.encode_utf16().collect(),
            title: rule.title.encode_utf16().collect(),
            rule: rule.clone(),
        }
    }

    fn shape(&self) -> Shape {
        Shape {
            width: self.rule.width,
            height: self.rule.height,
            align: self.rule.align,
            borderless: self.rule.borderless,
        }
    }
}

struct Entry {
    placed: Placed,
    profile: Profile,
    moved: Instant,
    /// The window covered its screen before it was placed.
    from_full: bool,
    was_borderless: bool,
    /// The rule stops when the title no longer matches, as for one tab of a browser.
    follow_title: bool,
    tries: u8,
    confirmed: bool,
}

impl Entry {
    /// Whether the window has left full screen by itself.
    fn exited(&self, window: &Window) -> bool {
        self.from_full
            && !window.minimized
            && !window.full()
            && ((self.was_borderless && !window.borderless) || !self.placed.settled())
    }

    fn changed_title(&self, title: &[u16]) -> bool {
        self.follow_title && !title.is_empty() && !contains(title, &self.profile.title)
    }
}

/// A window the user has put back, which its automatic rule must not place again at once.
struct Pause {
    pid: u32,
    rule: String,
    full_only: bool,
    since: Instant,
}

impl Pause {
    fn held(&self, pid: u32, rule: Option<&Rule>, full: bool, now: Instant) -> bool {
        self.pid == pid
            && (now.duration_since(self.since) <= PAUSE
                || rule.is_some_and(|rule| rule.id == self.rule && (!self.full_only || full)))
    }
}

struct Candidate {
    handle: isize,
    pid: u32,
    rule: String,
    since: Instant,
}

#[derive(Default)]
pub struct Sessions {
    profiles: Vec<Profile>,
    active: BTreeMap<isize, Entry>,
    paused: BTreeMap<isize, Pause>,
    candidate: Option<Candidate>,
    cleaned: Option<Instant>,
}

impl Sessions {
    pub fn follow(&mut self, rules: &[Rule]) {
        self.profiles = rules.iter().map(Profile::new).collect();
        self.candidate = None;
        for entry in self.active.values_mut() {
            let id = &entry.profile.rule.id;
            if let Some(profile) = self.profiles.iter().find(|known| known.rule.id == *id) {
                entry.profile = profile.clone();
            }
        }
    }

    pub fn has(&self, window: &Window) -> bool {
        self.active
            .get(&window.handle)
            .is_some_and(|entry| entry.placed.pid() == window.pid && entry.placed.same_window())
    }

    /// The rule made for this window, if there is one.
    pub fn rule_of(&self, window: &Window) -> Option<&Rule> {
        self.profile_of(window).map(|profile| &profile.rule)
    }

    fn profile_of(&self, window: &Window) -> Option<&Profile> {
        let rules = self
            .profiles
            .iter()
            .map(|profile| (profile.exe.as_slice(), profile.title.as_slice()));
        best(&window.exe, &window.title, rules).map(|index| &self.profiles[index])
    }

    pub fn place(&mut self, window: &Window, rule: &Rule) -> Result<(), Problem> {
        self.place_with(window, &Profile::new(rule), false, Instant::now())
    }

    fn place_with(
        &mut self,
        window: &Window,
        profile: &Profile,
        automatic: bool,
        now: Instant,
    ) -> Result<(), Problem> {
        if window.minimized {
            return Err(Problem::Minimized);
        }
        let known = self.has(window);
        if !known {
            self.active.remove(&window.handle);
            // The game only keeps the size it is given in this mode.
            if is_cs2(&window.exe) && !window.full() {
                return Err(Problem::GameMode);
            }
        }
        match self.active.get_mut(&window.handle) {
            // Putting the window back will still lead to where it was at first.
            Some(entry) => {
                entry.placed.again(profile.shape())?;
                entry.follow_title =
                    automatic || (entry.follow_title && entry.profile.rule.id == profile.rule.id);
                entry.profile = profile.clone();
                entry.moved = now;
                entry.tries = 0;
                entry.confirmed = false;
            }
            None => {
                let owner = (window.pid, window.thread);
                let entry = Entry {
                    placed: Placed::first(window.handle, owner, profile.shape())?,
                    profile: profile.clone(),
                    moved: now,
                    from_full: window.full() && (profile.rule.full_only || window.borderless),
                    was_borderless: window.borderless,
                    follow_title: automatic,
                    tries: 0,
                    confirmed: false,
                };
                self.active.insert(window.handle, entry);
            }
        }
        self.paused.remove(&window.handle);
        Ok(())
    }

    fn pause(&mut self, window: &Window, rule: &Rule, now: Instant) {
        self.paused.insert(
            window.handle,
            Pause {
                pid: window.pid,
                rule: rule.id.clone(),
                full_only: rule.full_only,
                since: now,
            },
        );
    }

    /// Stops following a window. `pause` leaves it alone for a while.
    fn release(
        &mut self,
        handle: isize,
        frame_only: bool,
        pause: Option<&Window>,
        now: Instant,
    ) -> Result<(), Problem> {
        let Some(mut entry) = self.active.remove(&handle) else {
            return Ok(());
        };
        if let Err(problem) = entry.placed.restore(frame_only) {
            self.active.insert(handle, entry);
            return Err(problem);
        }
        if let Some(window) = pause {
            self.pause(window, &entry.profile.rule, now);
        }
        Ok(())
    }

    pub fn restore(&mut self, handle: isize) -> Result<(), Problem> {
        self.restore_one(handle, false, Instant::now())
    }

    fn restore_one(&mut self, handle: isize, all: bool, now: Instant) -> Result<(), Problem> {
        let Some(entry) = self.active.get(&handle) else {
            return Ok(());
        };
        let window = inspect(handle).filter(|window| window.pid == entry.placed.pid());
        // A full screen window that is hidden manages its own return to the desktop.
        let exited = match &window {
            Some(window) => entry.exited(window),
            None => all && entry.from_full,
        };
        let pause = !exited || !entry.profile.rule.full_only;
        self.release(handle, exited, window.as_ref().filter(|_| pause), now)
    }

    /// Puts back every window, or only those placed by one rule.
    pub fn restore_all(&mut self, rule: Option<&str>) -> Result<(), Problem> {
        let handles: Vec<_> = self
            .active
            .iter()
            .filter(|(_, entry)| rule.is_none_or(|id| entry.profile.rule.id == id))
            .map(|(&handle, _)| handle)
            .collect();
        let now = Instant::now();
        handles
            .into_iter()
            .map(|handle| self.restore_one(handle, true, now))
            .fold(Ok(()), Result::and)
    }

    /// Checks a window that has been placed and is in front.
    fn verify(&mut self, window: &Window, now: Instant) -> Result<(), Problem> {
        let Some(entry) = self.active.get_mut(&window.handle) else {
            return Ok(());
        };
        if entry.changed_title(&window.title) {
            return self.restore_one(window.handle, false, now);
        }
        if now.duration_since(entry.moved) < SETTLE {
            return Ok(());
        }
        let full_only = entry.profile.rule.full_only;
        if entry.exited(window) {
            return self.release(window.handle, true, (!full_only).then_some(window), now);
        }
        if entry.placed.settled() {
            entry.confirmed = true;
            return Ok(());
        }
        // A game can go back to full screen when it gets the focus. Two attempts at most, so its
        // size is never forced over and over.
        let full = window.full();
        if full && entry.tries < 2 && (entry.profile.rule.auto || !entry.confirmed) {
            entry.tries += 1;
            entry.moved = now;
            let result = entry.placed.again(entry.profile.shape());
            if result.is_err() {
                entry.tries = 2;
            }
            return result;
        }
        let surprising = !entry.confirmed || full;
        if !entry.placed.bare() || full || !window.borderless {
            let pause = (full || !full_only).then_some(window);
            self.release(window.handle, true, pause, now)?;
        } else {
            entry.confirmed = true;
        }
        if surprising {
            Err(Problem::Resized)
        } else {
            Ok(())
        }
    }

    fn stable(&mut self, handle: isize, pid: u32, rule: &str, now: Instant) -> bool {
        if let Some(known) = &self.candidate {
            if (known.handle, known.pid, known.rule.as_str()) == (handle, pid, rule) {
                let ready = now.duration_since(known.since) >= STABLE;
                if ready {
                    self.candidate = None;
                }
                return ready;
            }
        }
        self.candidate = Some(Candidate {
            handle,
            pid,
            rule: rule.into(),
            since: now,
        });
        false
    }

    /// Looks at the window in front.
    pub fn tick(&mut self, front: Option<&Window>, now: Instant) -> Result<(), Problem> {
        if self
            .cleaned
            .is_none_or(|last| now.duration_since(last) > Duration::from_secs(3))
        {
            self.cleaned = Some(now);
            self.active.retain(|_, entry| entry.placed.same_window());
            self.paused
                .retain(|&handle, pause| identity(handle).0 == pause.pid);
        }
        let Some(window) = front.filter(|window| !window.minimized) else {
            self.candidate = None;
            return Ok(());
        };
        if self.has(window) {
            self.candidate = None;
            return self.verify(window, now);
        }
        let profile = self.profile_of(window).cloned();
        if let Some(pause) = self.paused.get(&window.handle) {
            let rule = profile.as_ref().map(|profile| &profile.rule);
            if pause.held(window.pid, rule, window.full(), now) {
                self.candidate = None;
                return Ok(());
            }
            self.paused.remove(&window.handle);
        }
        let Some(profile) = profile.filter(|Profile { rule, .. }| {
            rule.auto && (!(rule.full_only || is_cs2(&window.exe)) || window.full())
        }) else {
            self.candidate = None;
            return Ok(());
        };
        if !self.stable(window.handle, window.pid, &profile.rule.id, now) {
            return Ok(());
        }
        let result = self.place_with(window, &profile, true, now);
        if result.is_err() {
            self.pause(window, &profile.rule, now);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        desktop::tests::sample,
        frame::{geometry, tests::HiddenWindow},
        placement::{Align, Rect},
        rules::{Rules, DEFAULT},
    };

    fn rule(id: &str, exe: &str) -> Rule {
        let folder = tempfile::tempdir().unwrap();
        Rule {
            id: id.into(),
            exe: exe.into(),
            width: 640,
            height: 360,
            align: Align::Center,
            ..Rules::load(folder.path(), Rect::default())
                .get(DEFAULT)
                .unwrap()
                .clone()
        }
    }

    #[test]
    fn a_window_has_to_stay_in_front() {
        let mut sessions = Sessions::default();
        let now = Instant::now();
        assert!(!sessions.stable(1, 2, "a", now));
        assert!(!sessions.stable(1, 2, "a", now + Duration::from_millis(339)));
        assert!(!sessions.stable(1, 3, "a", now + STABLE));
        assert!(!sessions.stable(1, 3, "b", now + 2 * STABLE));
        assert!(!sessions.stable(4, 3, "b", now + 3 * STABLE));
        assert!(sessions.stable(4, 3, "b", now + 4 * STABLE));
    }

    #[test]
    fn a_window_put_back_is_left_alone_until_it_leaves_full_screen() {
        let now = Instant::now();
        let pause = Pause {
            pid: 2,
            rule: "a".into(),
            full_only: true,
            since: now,
        };
        assert!(pause.held(2, None, false, now + PAUSE));
        let later = now + Duration::from_secs(2);
        assert!(pause.held(2, Some(&rule("a", "")), true, later));
        assert!(!pause.held(2, Some(&rule("a", "")), false, later));
        assert!(!pause.held(7, Some(&rule("a", "")), true, now));
        assert!(!pause.held(2, Some(&rule("b", "")), true, later));
    }

    #[test]
    fn counter_strike_has_to_be_in_the_right_mode() {
        let mut sessions = Sessions::default();
        let result = sessions.place(
            &sample("cs2.exe", "Counter-Strike 2"),
            &rule("a", "cs2.exe"),
        );
        assert_eq!(result, Err(Problem::GameMode));
        let mut minimized = sample("app.exe", "App");
        minimized.minimized = true;
        let result = sessions.place(&minimized, &rule("a", "app.exe"));
        assert_eq!(result, Err(Problem::Minimized));
    }

    #[test]
    fn an_automatic_rule_places_the_window_then_gives_it_back() {
        let hidden = HiddenWindow::new();
        let window = inspect(hidden.0).unwrap();
        let start = window.bounds;
        let mut sessions = Sessions::default();
        let mut automatic = rule("own", &String::from_utf16(&window.exe).unwrap());
        automatic.auto = true;
        sessions.follow(&[rule(DEFAULT, ""), automatic]);
        assert_eq!(sessions.rule_of(&window).unwrap().id, "own");
        let now = Instant::now();
        assert_eq!(sessions.tick(Some(&window), now), Ok(()));
        assert!(!sessions.has(&window));
        assert_eq!(sessions.tick(Some(&window), now + STABLE), Ok(()));
        assert!(sessions.has(&window));
        assert_eq!(geometry(hidden.0).unwrap().bounds.width, 640);

        assert_eq!(sessions.restore_all(Some("other")), Ok(()));
        assert!(sessions.has(&window));
        assert_eq!(sessions.restore_all(None), Ok(()));
        assert!(!sessions.has(&window));
        assert_eq!(geometry(hidden.0).unwrap().bounds, start);
        // Not placed again at once.
        let now = Instant::now();
        for step in 0..4 {
            assert_eq!(sessions.tick(Some(&window), now + step * STABLE), Ok(()));
        }
        assert!(!sessions.has(&window));
    }
}
