//! Skjermer og komponenter. Kjenner egui, men ikke eframe eller plattformen.

mod game;
pub mod text;
pub mod theme;

use std::collections::BTreeMap;
use std::sync::Arc;

use egui::{Color32, vec2};
use kart_core::game::{Mode, SessionConfig};
use kart_core::pack::Pack;
use serde::{Deserialize, Serialize};

pub use kart_render::MapRenderer;
use text::Lang;

/// Det som huskes mellom øktene.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub lang: Lang,
    /// Antall spørsmål per runde. 0 betyr alle.
    pub count: usize,
    /// Skriv svaret i stedet for å velge blant fire.
    pub typing: bool,
    /// Beste resultat per brett og modus: riktige på første forsøk og antall spørsmål.
    pub best: BTreeMap<String, (usize, usize)>,
}

enum Screen {
    Home,
    Game(Box<game::Game>),
    Result(game::Summary),
}

pub struct App {
    packs: Vec<Arc<Pack>>,
    pub settings: Settings,
    screen: Screen,
    rounds_started: u64,
    themed: bool,
}

impl App {
    /// `saved` er det [`App::save`] ga sist, hvis noe.
    pub fn new(packs: Vec<Pack>, saved: Option<&str>) -> Self {
        let mut settings: Settings = saved
            .and_then(|text| serde_json::from_str(text).ok())
            .unwrap_or_default();
        if saved.is_none() {
            settings.count = 10;
        }
        Self {
            packs: packs.into_iter().map(Arc::new).collect(),
            settings,
            screen: Screen::Home,
            rounds_started: 0,
            themed: false,
        }
    }

    pub fn save(&self) -> String {
        serde_json::to_string(&self.settings).unwrap_or_default()
    }

    /// Bakgrunnen bak kartet.
    pub fn clear_color(&self) -> [f32; 4] {
        theme::SEA
    }

    fn start(&mut self, pack: usize, board: usize, mode: Mode, now: f64) {
        self.rounds_started += 1;
        let config = SessionConfig {
            board,
            mode,
            count: (self.settings.count > 0).then_some(self.settings.count),
            // Klokken og en teller gir en ny rekkefølge hver runde.
            seed: now.to_bits() ^ self.rounds_started.wrapping_mul(0x9e37_79b9),
            choices: 4,
            strict_spelling: false,
        };
        if let Some(game) =
            game::Game::new(pack, self.packs[pack].clone(), config, self.settings.typing)
        {
            self.screen = Screen::Game(Box::new(game));
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        if !self.themed {
            theme::apply(ui.ctx());
            self.themed = true;
        }
        let lang = self.settings.lang;
        let now = ui.input(|i| i.time);
        let mut next: Option<Screen> = None;
        let mut start: Option<(usize, usize, Mode)> = None;

        match &mut self.screen {
            Screen::Home => start = self.home(ui),
            Screen::Game(game) => match game.ui(ui, lang) {
                game::Outcome::Playing => {}
                game::Outcome::Quit => next = Some(Screen::Home),
                game::Outcome::Finished(summary) => {
                    let key = best_key(&self.packs[summary.pack], &summary.config);
                    let best = self.settings.best.entry(key).or_insert((0, summary.total));
                    if summary.total >= best.1 && summary.first_try >= best.0
                        || summary.total > best.1
                    {
                        *best = (summary.first_try, summary.total);
                    }
                    next = Some(Screen::Result(summary));
                }
            },
            Screen::Result(summary) => match result(ui, summary, lang) {
                Some(true) => {
                    start = Some((summary.pack, summary.config.board, summary.config.mode))
                }
                Some(false) => next = Some(Screen::Home),
                None => {}
            },
        }

        if let Some(screen) = next {
            self.screen = screen;
        }
        if let Some((pack, board, mode)) = start {
            self.start(pack, board, mode, now);
        }
    }

    /// Startskjermen. Gir brettet og modusen spilleren valgte.
    fn home(&mut self, ui: &mut egui::Ui) -> Option<(usize, usize, Mode)> {
        let lang = self.settings.lang;
        let mut start = None;
        page(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading(lang.pick("Kartspill", "Map game"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.selectable_label(lang == Lang::En, "English").clicked() {
                        self.settings.lang = Lang::En;
                    }
                    if ui.selectable_label(lang == Lang::Nb, "Norsk").clicked() {
                        self.settings.lang = Lang::Nb;
                    }
                });
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(lang.pick("Spørsmål per runde:", "Questions per round:"));
                for (count, label) in [(10, "10"), (20, "20"), (0, lang.pick("Alle", "All"))] {
                    if ui
                        .selectable_label(self.settings.count == count, label)
                        .clicked()
                    {
                        self.settings.count = count;
                    }
                }
            });
            ui.checkbox(
                &mut self.settings.typing,
                lang.pick(
                    "Skriv svaret selv i «Hva heter dette?»",
                    "Type the answer in “What is this called?”",
                ),
            );
            ui.add_space(6.0);

            for (pack_index, pack) in self.packs.iter().enumerate() {
                let (main, sub): (Vec<_>, Vec<_>) = pack
                    .boards
                    .iter()
                    .enumerate()
                    .partition(|(_, board)| !board.id.contains("-i-"));
                for (board_index, board) in main {
                    board_row(
                        ui,
                        lang,
                        pack,
                        pack_index,
                        board_index,
                        board,
                        &self.settings,
                        &mut start,
                    );
                }
                if !sub.is_empty() {
                    let title = lang.pick("Kommuner per fylke", "Municipalities by county");
                    egui::CollapsingHeader::new(title)
                        .id_salt(("sub", pack_index))
                        .show(ui, |ui| {
                            for (board_index, board) in sub {
                                board_row(
                                    ui,
                                    lang,
                                    pack,
                                    pack_index,
                                    board_index,
                                    board,
                                    &self.settings,
                                    &mut start,
                                );
                            }
                        });
                }
            }

            ui.add_space(12.0);
            ui.label(
                egui::RichText::new(lang.pick("Kartdata", "Map data"))
                    .small()
                    .strong()
                    .color(theme::INK_SOFT),
            );
            for pack in &self.packs {
                for source in &pack.meta.sources {
                    let line = format!(
                        "{} · {} · {}",
                        source.name, source.attribution, source.license
                    );
                    ui.label(egui::RichText::new(line).small().color(theme::INK_SOFT));
                }
            }
        });
        start
    }
}

fn best_key(pack: &Pack, config: &SessionConfig) -> String {
    let mode = match config.mode {
        Mode::Find => "find",
        Mode::Name => "name",
    };
    format!(
        "{}@{}/{}/{mode}",
        pack.meta.dataset, pack.meta.valid_from, pack.boards[config.board].id
    )
}

#[expect(clippy::too_many_arguments)]
fn board_row(
    ui: &mut egui::Ui,
    lang: Lang,
    pack: &Pack,
    pack_index: usize,
    board_index: usize,
    board: &kart_core::pack::Board,
    settings: &Settings,
    start: &mut Option<(usize, usize, Mode)>,
) {
    egui::Frame::NONE
        .fill(Color32::WHITE)
        .corner_radius(theme::RADIUS)
        .inner_margin(12)
        .stroke(egui::Stroke::new(1.0, Color32::from_rgb(226, 222, 212)))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(lang.name(&board.name))
                        .strong()
                        .size(18.0),
                );
                let count = format!("{} · {}", board.features.len(), pack.meta.label);
                ui.label(egui::RichText::new(count).small().color(theme::INK_SOFT));
            });
            ui.horizontal_wrapped(|ui| {
                for (mode, label) in [
                    (Mode::Find, lang.pick("Finn på kartet", "Find on the map")),
                    (
                        Mode::Name,
                        lang.pick("Hva heter dette?", "What is this called?"),
                    ),
                ] {
                    let config = SessionConfig {
                        board: board_index,
                        mode,
                        count: None,
                        seed: 0,
                        choices: 4,
                        strict_spelling: false,
                    };
                    let best = settings.best.get(&best_key(pack, &config));
                    let text = match best {
                        Some((right, total)) => format!("{label}  {right}/{total}"),
                        None => label.to_string(),
                    };
                    if ui
                        .add(egui::Button::new(text).min_size(vec2(0.0, theme::TOUCH)))
                        .clicked()
                    {
                        *start = Some((pack_index, board_index, mode));
                    }
                }
            });
        });
}

/// Resultatskjermen. Gir `Some(true)` for ny runde og `Some(false)` for start.
fn result(ui: &mut egui::Ui, summary: &game::Summary, lang: Lang) -> Option<bool> {
    let mut choice = None;
    page(ui, |ui| {
        ui.heading(&summary.board_name);
        let headline = format!(
            "{} {} {} {}",
            summary.first_try,
            lang.pick("av", "of"),
            summary.total,
            lang.pick("riktige på første forsøk", "right on the first try")
        );
        ui.label(egui::RichText::new(headline).size(22.0).strong());
        let seconds = summary.seconds.round() as u64;
        ui.label(
            egui::RichText::new(format!(
                "{} {}:{:02}",
                lang.pick("Tid", "Time"),
                seconds / 60,
                seconds % 60
            ))
            .color(theme::INK_SOFT),
        );
        if !summary.missed.is_empty() {
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(lang.pick("Disse bør du øve på", "Worth practising")).strong(),
            );
            ui.label(summary.missed.join(", "));
        }
        ui.add_space(10.0);
        let size = vec2(ui.available_width(), theme::TOUCH + 4.0);
        if ui
            .add(egui::Button::new(lang.pick("Spill igjen", "Play again")).min_size(size))
            .clicked()
        {
            choice = Some(true);
        }
        if ui
            .add(egui::Button::new(lang.pick("Til start", "Home")).min_size(size))
            .clicked()
        {
            choice = Some(false);
        }
    });
    if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        choice = Some(true);
    }
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        choice = Some(false);
    }
    choice
}

/// En side med lys bakgrunn, rulling og en smal kolonne midt på skjermen.
fn page(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let full = ui.max_rect();
    ui.painter().rect_filled(full, 0.0, theme::PAPER);
    let safe = ui.ctx().content_rect().intersect(full);
    let width = (safe.width() - 32.0).min(560.0);
    let column = egui::Rect::from_min_max(
        egui::pos2(safe.center().x - width / 2.0, safe.min.y + 16.0),
        egui::pos2(safe.center().x + width / 2.0, safe.max.y - 8.0),
    );
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(column));
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(&mut child, |ui| {
            ui.set_width(width);
            add(ui);
            ui.add_space(24.0);
        });
}
