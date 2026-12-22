//! Asks whose stash to read, and warns before the player shows it to everyone.

use super::boxes::line;
use super::*;
use crate::appearance::{self, GOLD, MUTED, RED};
use eframe::egui::{Align, Button, ComboBox, Label, Layout, RichText, TextEdit, Ui, vec2};

const WIDTH: f32 = 660.0;
const MARGIN: i8 = 20;
const LABEL: f32 = 124.0;
const FIELD: f32 = 330.0;
const WARNINGS: [&str; 4] = [
    "Ai cũng xem được đồ trong đó trên trang giao dịch, kèm tên tài khoản của bạn.",
    "Người khác có thể nhắn hỏi mua, kể cả món bạn không định bán.",
    "Đừng dùng Merchant's Tab để theo dõi đồ muốn giữ. Món trong đó có giá và có thể bị mua thẳng, kể cả khi bạn không ở trong game.",
    "Muốn dừng, bỏ chọn ô \"Public\" của kho đó trong game.",
];

/// The form as the player has filled it in so far.
#[derive(Default)]
pub struct Setup {
    pub account: String,
    pub league: String,
    pub understood: bool,
    /// None while the list is still on its way.
    pub leagues: Option<Answer<Vec<String>>>,
    /// Why the last try to save failed.
    pub problem: Option<String>,
}

/// What the player decided in this frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choice {
    None,
    Save { account: String, league: String },
    Cancel,
    Retry,
}

impl Setup {
    /// Keeps the chosen league while it is still played, and takes the current one otherwise.
    pub fn listed(&mut self, answer: Answer<Vec<String>>) {
        if let Ok(leagues) = &answer
            && !leagues.contains(&self.league)
        {
            self.league = leagues.first().cloned().unwrap_or_default();
        }
        self.leagues = Some(answer);
    }

    /// `can_cancel` is false for the very first account.
    pub fn show(&mut self, ui: &mut Ui, can_cancel: bool) -> Choice {
        let width = WIDTH.min(ui.available_width() - 2.0 * f32::from(MARGIN));
        let beside = (ui.available_width() - width) / 2.0 - f32::from(MARGIN);
        let form = ui.horizontal_top(|ui| {
            ui.add_space(beside);
            let panel = appearance::settings_panel().inner_margin(MARGIN);
            let form = panel.show(ui, |ui| {
                ui.set_width(width);
                ui.vertical(|ui| self.form(ui, can_cancel)).inner
            });
            form.inner
        });
        form.inner
    }

    fn form(&mut self, ui: &mut Ui, can_cancel: bool) -> Choice {
        let mut choice = Choice::None;
        field(ui, "Tên tài khoản", |ui| {
            let account = TextEdit::singleline(&mut self.account)
                .hint_text("TenTaiKhoan#1234")
                .desired_width(FIELD)
                .char_limit(100);
            ui.add(account);
        });
        field(ui, "Mùa giải", |ui| {
            if self.season(ui) {
                choice = Choice::Retry;
            }
        });
        ui.add_space(4.0);
        ui.label(
            RichText::new("Trước khi để kho ở chế độ công khai")
                .font(appearance::heading_vi(20.0))
                .color(GOLD),
        );
        for warning in WARNINGS {
            ui.horizontal_top(|ui| {
                ui.label("·");
                ui.add(Label::new(warning).wrap());
            });
        }
        if let Some(problem) = &self.problem {
            ui.label(RichText::new(problem).color(RED));
        }
        ui.add_space(4.0);
        line(ui, 36.0, |ui| {
            ui.checkbox(&mut self.understood, "Tôi đã hiểu");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let account = self.account.trim();
                let ready = self.understood && !account.is_empty() && !self.league.is_empty();
                let save = appearance::primary("Lưu và tải kho");
                if ui.add_enabled(ready, save).clicked() {
                    choice = Choice::Save {
                        account: account.to_owned(),
                        league: self.league.clone(),
                    };
                }
                let cancel = Button::new("Hủy").min_size(vec2(80.0, 36.0));
                if can_cancel && ui.add(cancel).clicked() {
                    choice = Choice::Cancel;
                }
            });
        });
        choice
    }

    /// True when the player asks for the list of leagues again.
    fn season(&mut self, ui: &mut Ui) -> bool {
        if let Some(Ok(leagues)) = &self.leagues {
            ComboBox::from_id_salt("season")
                .selected_text(&self.league)
                .width(FIELD)
                .show_ui(ui, |ui| {
                    for league in leagues {
                        ui.selectable_value(&mut self.league, league.clone(), league);
                    }
                });
            return false;
        }
        if !self.league.is_empty() {
            ui.label(&self.league);
        }
        if self.leagues.is_none() {
            ui.label(RichText::new("Đang lấy danh sách mùa giải").color(MUTED));
            return false;
        }
        ui.label(RichText::new("Không lấy được danh sách mùa giải").color(RED));
        ui.button("Thử lại").clicked()
    }
}

/// One line of the form. The fields start below each other.
fn field(ui: &mut Ui, label: &str, contents: impl FnOnce(&mut Ui)) {
    line(ui, 30.0, |ui| {
        let start = ui.cursor().left() + LABEL;
        ui.label(label);
        ui.add_space(start - ui.cursor().left());
        contents(ui);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_season_that_ended_gives_way_to_the_current_one() {
        let mut setup = Setup {
            league: "Standard".into(),
            ..Default::default()
        };
        let answer = || Ok(vec!["Current".to_owned(), "Standard".to_owned()]);
        setup.listed(answer());
        assert_eq!(setup.league, "Standard");
        setup.league = "Ended".into();
        setup.listed(Err(SourceError::Offline("down".into())));
        assert_eq!(setup.league, "Ended", "without a list nothing is known yet");
        setup.listed(answer());
        assert_eq!(setup.league, "Current");
    }
}
