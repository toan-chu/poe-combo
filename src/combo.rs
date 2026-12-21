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

pub const MAX_DELAY_MS: u32 = 60_000;
pub const MAX_STEPS: usize = 32;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Combo {
    pub name: String,
    pub game: Game,
    pub trigger: Button,
    pub keep_original: bool,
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
    pub name: String,
    pub game: Game,
    pub steps: Vec<Step>,
    pub sent: usize,
    pub canceled: bool,
}

#[derive(Default)]
pub struct Session {
    target: Option<WindowId>,
    due: Option<Instant>,
    pub progress: Option<Progress>,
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

    pub fn arm(&mut self, window: WindowId) {
        if window.handle != 0 && window.pid != 0 {
            self.generation = self.generation.wrapping_add(1);
            self.due = None;
            self.target = Some(window);
            self.status = Status::Ready;
        }
    }

    pub fn pause(&mut self, reason: Status) {
        self.generation = self.generation.wrapping_add(1);
        self.target = None;
        if self.due.take().is_some()
            && let Some(progress) = self.progress.as_mut()
        {
            progress.canceled = true;
        }
        self.status = reason;
    }

    pub fn foreground_changed(&mut self, handle: usize) {
        if self.target.is_some_and(|window| window.handle != handle) {
            self.pause(Status::WindowChanged);
        }
    }

    pub fn trigger(&mut self, combo: &Combo, now: Instant) {
        if !self.armed() || self.due.is_some() {
            return;
        }
        if let Some(first) = combo.steps.first() {
            self.due = Some(due_at(now, first));
            self.progress = Some(Progress {
                name: combo.name.clone(),
                game: combo.game,
                steps: combo.steps.clone(),
                sent: 0,
                canceled: false,
            });
            self.status = Status::Running;
        }
    }

    pub fn next(&mut self, foreground: WindowId, now: Instant) -> Option<Button> {
        if self.armed() && !self.in_target(foreground) {
            self.pause(Status::WindowChanged);
        }
        if now < self.due? {
            return None;
        }
        let progress = self.progress.as_ref()?;
        progress.steps.get(progress.sent).map(|step| step.button)
    }

    pub fn record_sent(&mut self, now: Instant) {
        if self.due.is_none() {
            return;
        }
        if let Some(progress) = self.progress.as_mut() {
            progress.sent += 1;
            self.due = progress
                .steps
                .get(progress.sent)
                .map(|step| due_at(now, step));
        }
        if self.due.is_none() {
            self.status = Status::Ready;
        }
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
            trigger: Button::Mouse(4),
            keep_original: false,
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
        session.trigger(&example(), now);
        assert_eq!(session.next(TXT, now), Some(Q));
        session.record_sent(now);
    }

    #[test]
    fn runs_once_in_order_and_waits_after_each_step() {
        let now = Instant::now();
        let mut session = Session::default();
        session.arm(TXT);
        send_first(&mut session, now);
        session.trigger(&example(), now);
        assert_eq!(session.next(TXT, now + Duration::from_millis(499)), None);
        assert_eq!(session.next(TXT, now + Duration::from_millis(500)), Some(E));
        session.record_sent(now + Duration::from_millis(500));
        assert_eq!(session.next(TXT, now + Duration::from_secs(1)), None);
        assert_eq!(session.progress.as_ref().unwrap().sent, 2);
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
        let progress = session.progress.as_ref().unwrap();
        assert_eq!(progress.sent, 1);
        assert!(progress.canceled);
        session.trigger(&example(), now);
        assert_eq!(session.next(TXT, now + Duration::from_secs(1)), None);
        session.arm(TXT);
        session.trigger(&example(), now);
        assert_eq!(session.next(TXT, now), Some(Q));
    }
}
