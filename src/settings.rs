use crate::combo::{Button, Combo, Game, MAX_DELAY_MS, SLOTS, Step};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub setup_complete: bool,
    #[serde(default)]
    pub active_game: Game,
    pub toggle: Button,
    pub poe2_path: Option<PathBuf>,
    pub poe1_path: Option<PathBuf>,
    pub combos: Vec<Combo>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            setup_complete: false,
            active_game: Game::Poe2,
            toggle: Button::BACKTICK,
            poe2_path: None,
            poe1_path: None,
            combos: vec![Combo {
                name: "Combo 1".into(),
                game: Game::Poe2,
                slot: Some(0),
                trigger: Button::Mouse(4),
                steps: vec![
                    Step {
                        button: Button::Key(b'Q' as u16),
                        delay_ms: 0,
                    },
                    Step {
                        button: Button::Key(b'E' as u16),
                        delay_ms: MAX_DELAY_MS,
                    },
                ],
            }],
        }
    }
}

impl Settings {
    pub fn game_path(&self, game: Game) -> Option<&Path> {
        match game {
            Game::Poe2 => self.poe2_path.as_deref(),
            Game::Poe1 => self.poe1_path.as_deref(),
        }
    }

    pub fn set_game_path(&mut self, game: Game, path: PathBuf) {
        match game {
            Game::Poe2 => self.poe2_path = Some(path),
            Game::Poe1 => self.poe1_path = Some(path),
        }
    }

    /// The saved Combo 1 and Combo 2 of a game, in order.
    pub fn slots(&self, game: Game) -> [Option<&Combo>; SLOTS] {
        let mut slots: [Option<&Combo>; SLOTS] = [None; SLOTS];
        let combos: Vec<&Combo> = self.combos.iter().filter(|c| c.game == game).collect();
        let mut placed = vec![false; combos.len()];
        // Combos that name their card go there; the rest fill the free cards in order.
        for (index, combo) in combos.iter().enumerate() {
            if let Some(slot) = combo.slot.filter(|slot| *slot < SLOTS)
                && slots[slot].is_none()
            {
                slots[slot] = Some(combo);
                placed[index] = true;
            }
        }
        for (index, combo) in combos.iter().enumerate() {
            if !placed[index]
                && let Some(free) = slots.iter_mut().find(|slot| slot.is_none())
            {
                *free = Some(combo);
            }
        }
        slots
    }

    /// Replaces a game's combos with the given slots, keeping other games as they are.
    pub fn set_slots(&mut self, game: Game, slots: [Option<Combo>; SLOTS]) {
        self.combos.retain(|combo| combo.game != game);
        for (index, combo) in slots.into_iter().enumerate() {
            if let Some(mut combo) = combo {
                combo.slot = Some(index);
                self.combos.push(combo);
            }
        }
    }

    pub fn validate(&self) -> bool {
        let mut assignments = HashSet::new();
        self.toggle.bindable()
            && self.combos.iter().all(|combo| {
                combo.valid()
                    && combo.trigger != self.toggle
                    && assignments.insert((combo.game, combo.trigger))
            })
    }

    pub fn load() -> io::Result<Self> {
        match fs::read(settings_file()?) {
            Ok(bytes) => Self::from_saved(&bytes),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error),
        }
    }

    fn from_saved(bytes: &[u8]) -> io::Result<Self> {
        let mut loaded: Self = serde_json::from_slice(bytes)?;
        for step in loaded.combos.iter_mut().flat_map(|combo| &mut combo.steps) {
            step.delay_ms = step.delay_ms.min(MAX_DELAY_MS);
        }
        // Older builds allowed left click here, which swallows ordinary clicks in the game,
        // and defaulted to F9 before ` became the default.
        if matches!(loaded.toggle, Button::Mouse(1) | Button::F9) {
            loaded.toggle = Button::BACKTICK;
        }
        // Older builds kept any number of combos per game; the page has two slots.
        for game in [Game::Poe2, Game::Poe1] {
            let kept = loaded.slots(game).map(|slot| slot.cloned());
            loaded.set_slots(game, kept);
        }
        if loaded.validate() {
            Ok(loaded)
        } else {
            Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Invalid saved bindings",
            ))
        }
    }

    pub fn save(&self) -> io::Result<()> {
        let path = settings_file()?;
        let parent = path
            .parent()
            .ok_or_else(|| io::Error::other("Missing settings folder"))?;
        fs::create_dir_all(parent)?;
        let temp = path.with_extension("tmp");
        fs::write(&temp, serde_json::to_vec_pretty(self)?)?;
        let result = fs::rename(&temp, path);
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        result
    }
}

pub fn settings_file() -> io::Result<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|folder| folder.join("PoECombo").join("settings.json"))
        .ok_or_else(|| io::Error::other("Missing Local AppData folder"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trigger_conflicts_are_rejected_per_game() {
        let mut settings = Settings::default();
        let mut second = settings.combos[0].clone();
        settings.combos.push(second.clone());
        assert!(!settings.validate());
        second.game = Game::Poe1;
        settings.combos[1] = second;
        assert!(settings.validate());
        settings.toggle = settings.combos[1].trigger;
        assert!(!settings.validate());
    }

    #[test]
    fn a_saved_left_click_or_f9_arm_button_becomes_backtick() {
        let saved = Settings {
            toggle: Button::Mouse(1),
            ..Settings::default()
        };
        let loaded = Settings::from_saved(&serde_json::to_vec(&saved).unwrap()).unwrap();
        assert_eq!(loaded.toggle, Button::BACKTICK);
        let saved = Settings {
            toggle: Button::F9,
            ..Settings::default()
        };
        let loaded = Settings::from_saved(&serde_json::to_vec(&saved).unwrap()).unwrap();
        assert_eq!(loaded.toggle, Button::BACKTICK);
    }

    #[test]
    fn each_game_keeps_its_first_two_combos() {
        let mut saved = Settings::default();
        let mut extra = saved.combos[0].clone();
        for key in *b"AB" {
            extra.trigger = Button::Key(u16::from(key));
            saved.combos.push(extra.clone());
        }
        let mut other = extra.clone();
        other.game = Game::Poe1;
        saved.combos.push(other);
        let loaded = Settings::from_saved(&serde_json::to_vec(&saved).unwrap()).unwrap();
        let [first, second] = loaded.slots(Game::Poe2);
        assert_eq!(first.unwrap().trigger, Button::Mouse(4));
        assert_eq!(second.unwrap().trigger, Button::Key(u16::from(b'A')));
        assert_eq!(loaded.combos.len(), 3);
        assert!(loaded.slots(Game::Poe1)[0].is_some());
    }

    #[test]
    fn older_waits_are_capped_and_short_waits_are_preserved() {
        let mut saved = Settings::default();
        saved.combos[0].steps[0].delay_ms = 125;
        saved.combos[0].steps[1].delay_ms = 15_000;
        assert!(!saved.validate());
        let loaded = Settings::from_saved(&serde_json::to_vec(&saved).unwrap()).unwrap();
        assert_eq!(loaded.combos[0].steps[0].delay_ms, 125);
        assert_eq!(loaded.combos[0].steps[1].delay_ms, 500);
    }
}
