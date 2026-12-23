//! Writes amounts with the picture of their orb instead of its name.

use super::text::Unit;
use crate::appearance::{MUTED, TEXT};
use eframe::egui::{Color32, FontId, Image, Label, RichText, Ui, Vec2, load::SizedTexture};

/// The pictures of both orbs, each None until it has been fetched.
#[derive(Clone, Copy, Default)]
pub struct Orbs {
    pub divine: Option<SizedTexture>,
    pub chaos: Option<SizedTexture>,
}

/// How a text is written.
#[derive(Clone, Copy)]
pub struct Ink {
    pub size: f32,
    pub color: Color32,
    /// Struck through, for what is no longer there.
    pub struck: bool,
}

/// The texts in the lists and most others.
pub const BODY: Ink = Ink {
    size: 15.0,
    color: TEXT,
    struck: false,
};
pub const SMALL: Ink = Ink {
    size: 12.0,
    color: MUTED,
    struck: false,
};

impl Ink {
    fn text(self, text: String) -> RichText {
        let text = RichText::new(text).size(self.size).color(self.color);
        if self.struck {
            text.strikethrough()
        } else {
            text
        }
    }

    /// A picture stands a little higher than the digits beside it.
    fn orb(self) -> f32 {
        (self.size * 1.3).round()
    }

    fn space(self) -> f32 {
        (self.size * 0.25).round()
    }
}

/// A part of a text, the way it is drawn.
enum Piece {
    Text(String),
    Orb(Unit, SizedTexture),
    Space,
}

impl Orbs {
    pub fn picture(&self, unit: Unit) -> Option<SizedTexture> {
        match unit {
            Unit::Divine => self.divine,
            Unit::Chaos => self.chaos,
        }
    }

    /// Adds a text to its line. The sign of an orb becomes the picture, or the name while there is
    /// no picture.
    pub fn write(&self, ui: &mut Ui, text: &str, ink: Ink) {
        let mut pieces = self.pieces(text);
        if ui.layout().prefer_right_to_left() {
            pieces.reverse();
        }
        ui.spacing_mut().item_spacing.x = 0.0;
        for piece in pieces {
            match piece {
                // A click goes through it to the row below.
                Piece::Text(text) => {
                    ui.add(Label::new(ink.text(text)).truncate().selectable(false));
                }
                Piece::Orb(unit, picture) => {
                    let alpha = if ink.struck { 90 } else { 255 };
                    let picture = Image::from_texture(picture)
                        .fit_to_exact_size(Vec2::splat(ink.orb()))
                        .tint(Color32::from_white_alpha(alpha));
                    ui.add(picture).on_hover_text(unit.label());
                }
                Piece::Space => ui.add_space(ink.space()),
            }
        }
    }

    /// How wide that text gets.
    pub fn width(&self, ui: &Ui, text: &str, ink: Ink) -> f32 {
        let width = |piece| match piece {
            Piece::Text(text) => {
                let font = FontId::proportional(ink.size);
                ui.painter().layout_no_wrap(text, font, ink.color).size().x
            }
            Piece::Orb(..) => ink.orb(),
            Piece::Space => ink.space(),
        };
        self.pieces(text).into_iter().map(width).sum()
    }

    fn pieces(&self, text: &str) -> Vec<Piece> {
        let mut pieces = Vec::new();
        let mut plain = String::new();
        for sign in text.chars() {
            let Some(unit) = Unit::of_sign(sign) else {
                plain.push(sign);
                continue;
            };
            let Some(picture) = self.picture(unit) else {
                plain.push_str(unit.label());
                continue;
            };
            add_text(&mut pieces, &plain);
            plain.clear();
            pieces.push(Piece::Orb(unit, picture));
        }
        add_text(&mut pieces, &plain);
        pieces
    }
}

/// Spaces beside a picture are kept apart from the text, so that they are as wide everywhere.
fn add_text(pieces: &mut Vec<Piece>, text: &str) {
    let trimmed = text.trim();
    if text.starts_with(' ') {
        pieces.push(Piece::Space);
    }
    if !trimmed.is_empty() {
        pieces.push(Piece::Text(trimmed.to_owned()));
        if text.ends_with(' ') {
            pieces.push(Piece::Space);
        }
    }
}
