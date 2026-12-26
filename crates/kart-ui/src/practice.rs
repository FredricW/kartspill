//! Øvingssiden: det som skal repeteres i dag, og hvor mye som sitter.

use kart_core::game::{Clue, Mode};
use kart_core::pack::Pack;
use kart_core::practice::Set;

use crate::emblem::Gallery;
use crate::text::Lang;
use crate::{App, Choice, Column, home, motion, playable, theme};

/// Alle svar gjelder steder av et slag, og «steder» dekker land og fjell og
/// flagg like godt.
fn places(count: usize, lang: Lang) -> String {
    let noun = match count {
        1 => lang.pick("sted", "place"),
        _ => lang.pick("steder", "places"),
    };
    format!("{count} {noun}")
}

fn in_days(days: u32, lang: Lang) -> String {
    match days {
        1 => lang.pick("i morgen", "tomorrow").to_string(),
        _ => format!(
            "{} {days} {}",
            lang.pick("om", "in"),
            lang.pick("dager", "days")
        ),
    }
}

/// Om et brett kan øves på slik.
fn fits(gallery: &Gallery, pack: &Pack, board: usize, mode: Mode, clue: Clue) -> bool {
    let pictured = || gallery.kind(pack, pack.boards[board].level).is_some();
    playable(pack, board, mode) == mode && (clue == Clue::Map || pictured())
}

impl App {
    /// Dagen i dag som et løpenummer. Plattformen har klokken, og sier fra
    /// for hvert bilde, så en app som står åpen over natten følger med.
    pub fn set_day(&mut self, day: u32) {
        if self.day != day {
            self.day = day;
            self.plan_practice();
        }
    }

    /// Finner rundene som bør øves på i dag.
    pub(crate) fn plan_practice(&mut self) {
        let gallery = &self.gallery;
        let fits = |pack: &Pack, board, mode, clue| fits(gallery, pack, board, mode, clue);
        self.sets = self.settings.progress.sets(&self.packs, self.day, fits);
    }

    /// Så mange steder skal repeteres i dag.
    pub(crate) fn due(&self) -> usize {
        self.sets.iter().map(|set| set.drill.features.len()).sum()
    }

    /// Når det neste skal repeteres, for den som er ferdig i dag.
    fn next_practice(&self, lang: Lang) -> String {
        let done = lang.pick("Ingenting å repetere i dag", "Nothing to review today");
        match self.settings.progress.next_in(self.day) {
            Some(days) => format!(
                "{done} · {} {}",
                lang.pick("neste", "next"),
                in_days(days, lang)
            ),
            None => done.to_string(),
        }
    }

    /// Linjen under «Øving» på forsiden.
    pub(crate) fn practice_note(&self, lang: Lang) -> String {
        match self.due() {
            0 => self.next_practice(lang),
            due => format!(
                "{} {}",
                places(due, lang),
                lang.pick("å repetere i dag", "to review today")
            ),
        }
    }

    fn set_note(&self, set: &Set, lang: Lang) -> String {
        let pack = &self.packs[set.pack];
        let board = &pack.boards[set.board];
        let mut parts = Vec::new();
        // «Europa» sier ikke om det er land, hovedsteder eller flagg, men
        // «Fylker» sier det selv.
        if let Some(theme) = home::Theme::played(pack, board, set.clue)
            && theme.title(lang) != lang.name(&board.name)
        {
            parts.push(theme.title(lang).to_string());
        }
        parts.push(home::mode_name(set.mode, lang).to_string());
        parts.push(places(set.drill.features.len(), lang));
        parts.join(" · ")
    }

    pub(crate) fn practice_page(&mut self, ui: &mut egui::Ui) -> Option<Choice> {
        let lang = self.settings.lang;
        let palette = theme::palette(ui.ctx());
        let mut choice = None;
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            choice = Some(Choice::Back);
        }
        let mut column = Column::new(ui, palette, "practice");
        column.head(ui, |ui| {
            let title = lang.pick("Øving", "Practice");
            let count = Some(&mut self.settings.count);
            if home::head(ui, palette, lang, None, title, count) {
                choice = Some(Choice::Back);
            }
        });
        column.scroll(ui, |ui| {
            let soft = |text: String| egui::RichText::new(text).small().color(palette.ink_soft);
            let hint = lang.pick(
                "Det du bommer på, kommer igjen i morgen. Det du kan, kommer igjen etter 3, 7, 21 og 60 dager.",
                "What you miss comes back tomorrow. What you know comes back after 3, 7, 21 and 60 days.",
            );
            ui.label(soft(hint.to_string()));
            let (solid, learning) = self.settings.progress.tally();
            ui.label(soft(format!(
                "{solid} {} · {learning} {}",
                lang.pick("sitter", "learned"),
                lang.pick("øves inn", "in progress"),
            )));
            if self.sets.is_empty() {
                ui.add_space(8.0);
                ui.label(self.next_practice(lang));
                return;
            }
            let start = egui::RichText::new(lang.pick("START", "START")).color(palette.on_accent);
            let button = egui::Button::new(start)
                .fill(palette.accent)
                .min_size(egui::vec2(ui.available_width(), theme::TOUCH + 4.0));
            if ui.add(button).clicked() {
                choice = Some(Choice::Practice(0));
            }
            ui.add_space(8.0);
            motion::cascade(ui, |ui| {
                ui.label(theme::label(lang.pick("I dag", "Today"), palette.ink_soft));
            });
            ui.spacing_mut().item_spacing.y = 6.0;
            for (index, set) in self.sets.iter().enumerate() {
                let title = lang.name(&self.packs[set.pack].boards[set.board].name);
                if home::board_row(ui, palette, title, &self.set_note(set, lang), None) {
                    choice = Some(Choice::Practice(index));
                }
            }
        });
        choice
    }
}
