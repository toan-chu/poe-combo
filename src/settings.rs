use crate::combo::{Button, Combo, Game, Step};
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
            toggle: Button::F9,
            poe2_path: None,
            poe1_path: None,
            combos: vec![Combo {
                name: "Sample combo".into(),
                game: Game::Poe2,
                trigger: Button::Mouse(4),
                keep_original: false,
                steps: vec![
                    Step {
                        button: Button::Key(b'Q' as u16),
                        delay_ms: 0,
                    },
                    Step {
                        button: Button::Key(b'E' as u16),
                        delay_ms: 500,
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
            Ok(bytes) => {
                let loaded: Self = serde_json::from_slice(&bytes)?;
                if loaded.validate() {
                    Ok(loaded)
                } else {
                    Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "Invalid saved bindings",
                    ))
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error),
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
}
