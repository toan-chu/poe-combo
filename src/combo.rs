use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum Button {
    Key(u16),
    Mouse(u8),
}

impl Button {
    pub const ENTER: Self = Self::Key(0x0D);
    pub const ESCAPE: Self = Self::Key(0x1B);
    pub const F9: Self = Self::Key(0x78);
    /// The ` key under Esc, the default arm/pause button.
    pub const BACKTICK: Self = Self::Key(0xC0);

    pub fn bindable(self) -> bool {
        match self {
            Self::Key(code) => {
                (8..=254).contains(&code) && !matches!(code, 0x0D | 0x5B | 0x5C | 0xE7)
            }
            Self::Mouse(code) => (1..=9).contains(&code),
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::Mouse(1) => "Left click".into(),
            Self::Mouse(2) => "Right click".into(),
            Self::Mouse(3) => "Middle click".into(),
            Self::Mouse(6) => "Wheel up".into(),
            Self::Mouse(7) => "Wheel down".into(),
            Self::Mouse(8) => "Tilt left".into(),
            Self::Mouse(9) => "Tilt right".into(),
            Self::Mouse(code) => format!("Mouse {code}"),
            Self::Key(code @ (0x30..=0x39 | 0x41..=0x5A)) => char::from(code as u8).to_string(),
            Self::Key(code @ 0x70..=0x87) => format!("F{}", code - 0x6F),
            Self::Key(code @ 0x60..=0x69) => format!("Numpad {}", code - 0x60),
            Self::Key(0x08) => "Backspace".into(),
            Self::Key(0x09) => "Tab".into(),
            Self::ENTER => "Enter".into(),
            Self::ESCAPE => "Esc".into(),
            Self::Key(0x20) => "Space".into(),
            Self::BACKTICK => "`".into(),
            Self::Key(0x25) => "Left arrow".into(),
            Self::Key(0x26) => "Up arrow".into(),
            Self::Key(0x27) => "Right arrow".into(),
            Self::Key(0x28) => "Down arrow".into(),
            Self::Key(0xA0 | 0xA1) => "Shift".into(),
            Self::Key(0xA2 | 0xA3) => "Ctrl".into(),
            Self::Key(0xA4 | 0xA5) => "Alt".into(),
            Self::Key(code) => format!("Key 0x{code:02X}"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum Game {
    #[default]
    Poe2,
    Poe1,
}

impl Game {
    pub fn label(self) -> &'static str {
        match self {
            Self::Poe2 => "Path of Exile 2",
            Self::Poe1 => "Path of Exile 1",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Step {
    pub button: Button,
    pub delay_ms: u32,
}

pub const MAX_DELAY_MS: u32 = 500;
pub const MAX_STEPS: usize = 32;
/// Each game keeps two combos, shown side by side and able to run at the same time.
pub const SLOTS: usize = 2;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Combo {
    pub name: String,
    pub game: Game,
    /// Which card holds it: 0 for Combo 1, 1 for Combo 2. Older files have none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<usize>,
    pub trigger: Button,
    pub steps: Vec<Step>,
}

impl Combo {
    pub fn valid(&self) -> bool {
        !self.name.trim().is_empty()
            && self.trigger.bindable()
            && (1..=MAX_STEPS).contains(&self.steps.len())
            && self
                .steps
                .iter()
                .all(|step| step.button.bindable() && step.delay_ms <= MAX_DELAY_MS)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct WindowId {
    pub handle: usize,
    pub pid: u32,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Status {
    #[default]
    Paused,
    Ready,
    Running,
    Chat,
    WindowChanged,
    SendFailed,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Paused => "Paused",
            Self::Ready => "Armed",
            Self::Running => "Running combo",
            Self::Chat => "Paused · Enter pressed",
            Self::WindowChanged => "Paused · window changed",
            Self::SendFailed => "Paused · Windows rejected input",
        }
    }
}

#[derive(Clone)]
pub struct Progress {
    pub game: Game,
    pub steps: Vec<Step>,
    pub sent: usize,
    pub canceled: bool,
}

impl Progress {
    pub fn finished(&self) -> bool {
        self.sent >= self.steps.len()
    }
}

#[derive(Default)]
pub struct Session {
    target: Option<WindowId>,
    due: [Option<Instant>; SLOTS],
    /// The latest run of each slot, kept after it ends so the page can show it.
    pub progress: [Option<Progress>; SLOTS],
    generation: u32,
    pub status: Status,
}

impl Session {
    pub fn armed(&self) -> bool {
        self.target.is_some()
    }

    pub fn in_target(&self, active: WindowId) -> bool {
        self.target == Some(active)
    }

    pub fn generation(&self) -> u32 {
        self.generation
    }

    fn running(&self) -> bool {
        self.due.iter().any(Option::is_some)
    }

    fn settle(&mut self) {
        if self.armed() {
            self.status = if self.running() {
                Status::Running
            } else {
                Status::Ready
            };
        }
    }

    pub fn arm(&mut self, window: WindowId) {
        if window.handle != 0 && window.pid != 0 {
            self.generation = self.generation.wrapping_add(1);
            self.due = [None; SLOTS];
            self.target = Some(window);
            self.status = Status::Ready;
        }
    }

    /// Stops arming and cancels every waiting step in both slots.
    pub fn pause(&mut self, reason: Status) {
        self.generation = self.generation.wrapping_add(1);
        self.target = None;
        for (due, progress) in self.due.iter_mut().zip(&mut self.progress) {
            if due.take().is_some()
                && let Some(progress) = progress.as_mut()
            {
                progress.canceled = true;
            }
        }
        self.status = reason;
    }

    pub fn foreground_changed(&mut self, handle: usize) {
        if self.target.is_some_and(|window| window.handle != handle) {
            self.pause(Status::WindowChanged);
        }
    }

    /// Starts a slot's combo unless that slot is still running.
    pub fn trigger(&mut self, slot: usize, combo: &Combo, now: Instant) {
        if !self.armed() || slot >= SLOTS || self.due[slot].is_some() {
            return;
        }
        if let Some(first) = combo.steps.first() {
            self.due[slot] = Some(due_at(now, first));
            self.progress[slot] = Some(Progress {
                game: combo.game,
                steps: combo.steps.clone(),
                sent: 0,
                canceled: false,
            });
            self.settle();
        }
    }

    /// The next due step of any slot, earliest first.
    pub fn next(&mut self, foreground: WindowId, now: Instant) -> Option<(usize, Button)> {
        if self.armed() && !self.in_target(foreground) {
            self.pause(Status::WindowChanged);
        }
        let slot = (0..SLOTS)
            .filter(|slot| self.due[*slot].is_some_and(|due| due <= now))
            .min_by_key(|slot| self.due[*slot])?;
        let progress = self.progress[slot].as_ref()?;
        progress
            .steps
            .get(progress.sent)
            .map(|step| (slot, step.button))
    }

    pub fn record_sent(&mut self, slot: usize, now: Instant) {
        if self.due.get(slot).is_none_or(Option::is_none) {
            return;
        }
        if let Some(progress) = self.progress[slot].as_mut() {
            progress.sent += 1;
            self.due[slot] = progress
                .steps
                .get(progress.sent)
                .map(|step| due_at(now, step));
        }
        self.settle();
    }
}

fn due_at(now: Instant, step: &Step) -> Instant {
    now + Duration::from_millis(u64::from(step.delay_ms))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TXT: WindowId = WindowId { handle: 1, pid: 10 };
    const OTHER: WindowId = WindowId { handle: 2, pid: 20 };
    const Q: Button = Button::Key(b'Q' as u16);
    const E: Button = Button::Key(b'E' as u16);

    fn example() -> Combo {
        Combo {
            name: "Sample".into(),
            game: Game::Poe2,
            slot: Some(0),
            trigger: Button::Mouse(4),
            steps: vec![
                Step {
                    button: Q,
                    delay_ms: 0,
                },
                Step {
                    button: E,
                    delay_ms: 500,
                },
            ],
        }
    }

    fn send_first(session: &mut Session, now: Instant) {
        session.trigger(0, &example(), now);
        assert_eq!(session.next(TXT, now), Some((0, Q)));
        session.record_sent(0, now);
    }

    #[test]
    fn runs_once_in_order_and_waits_after_each_step() {
        let now = Instant::now();
        let mut session = Session::default();
        session.arm(TXT);
        send_first(&mut session, now);
        session.trigger(0, &example(), now);
        assert_eq!(session.next(TXT, now + Duration::from_millis(499)), None);
        assert_eq!(
            session.next(TXT, now + Duration::from_millis(500)),
            Some((0, E))
        );
        session.record_sent(0, now + Duration::from_millis(500));
        assert_eq!(session.next(TXT, now + Duration::from_secs(1)), None);
        assert!(session.progress[0].as_ref().unwrap().finished());
        assert_eq!(session.status, Status::Ready);
    }

    #[test]
    fn alternate_window_receives_no_pending_output() {
        let now = Instant::now();
        let mut session = Session::default();
        session.arm(TXT);
        send_first(&mut session, now);
        assert_eq!(session.next(OTHER, now + Duration::from_secs(1)), None);
        assert_eq!(session.status, Status::WindowChanged);
    }

    #[test]
    fn switching_away_and_back_still_discards_pending_steps() {
        let now = Instant::now();
        let mut session = Session::default();
        session.arm(TXT);
        send_first(&mut session, now);
        let old_generation = session.generation();
        session.foreground_changed(OTHER.handle);
        session.foreground_changed(TXT.handle);
        session.arm(TXT);
        assert_ne!(session.generation(), old_generation);
        assert_eq!(session.next(TXT, now + Duration::from_secs(1)), None);
    }

    #[test]
    fn enter_pause_requires_a_fresh_arm_and_trigger() {
        let now = Instant::now();
        let mut session = Session::default();
        session.arm(TXT);
        send_first(&mut session, now);
        session.pause(Status::Chat);
        let progress = session.progress[0].as_ref().unwrap();
        assert_eq!(progress.sent, 1);
        assert!(progress.canceled);
        session.trigger(0, &example(), now);
        assert_eq!(session.next(TXT, now + Duration::from_secs(1)), None);
        session.arm(TXT);
        session.trigger(0, &example(), now);
        assert_eq!(session.next(TXT, now), Some((0, Q)));
    }

    #[test]
    fn two_slots_run_side_by_side_and_enter_cancels_both() {
        let now = Instant::now();
        let mut session = Session::default();
        session.arm(TXT);
        let flask = Combo {
            name: "Flask".into(),
            game: Game::Poe2,
            slot: Some(1),
            trigger: Button::Key(b'R' as u16),
            steps: vec![
                Step {
                    button: Button::Key(b'D' as u16),
                    delay_ms: 100,
                },
                Step {
                    button: Button::Key(0x20),
                    delay_ms: 300,
                },
            ],
        };
        session.trigger(0, &example(), now);
        session.trigger(1, &flask, now);
        assert_eq!(session.next(TXT, now), Some((0, Q)));
        session.record_sent(0, now);
        let soon = now + Duration::from_millis(100);
        assert_eq!(session.next(TXT, soon), Some((1, Button::Key(b'D' as u16))));
        session.record_sent(1, soon);
        assert_eq!(session.status, Status::Running);
        // A second press of a running slot is ignored; the other slot is unaffected.
        session.trigger(1, &flask, soon);
        assert_eq!(session.progress[1].as_ref().unwrap().sent, 1);
        session.pause(Status::Chat);
        assert!(session.progress[0].as_ref().unwrap().canceled);
        assert!(session.progress[1].as_ref().unwrap().canceled);
        assert_eq!(session.next(TXT, now + Duration::from_secs(2)), None);
    }
}
