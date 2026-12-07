//! Skjermer og komponenter. Kjenner egui, men ikke eframe eller plattformen.

mod game;
mod minimap;
mod route;
pub mod text;
pub mod theme;
mod trivia;

use std::collections::BTreeMap;
use std::sync::Arc;

use egui::vec2;
use kart_core::game::{Mode, SessionConfig};
use kart_core::pack::{Pack, Section};
use serde::{Deserialize, Serialize};

pub use kart_render::MapRenderer;
use text::Lang;
use theme::{Appearance, Palette};

/// Det som huskes mellom øktene.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub lang: Lang,
    pub appearance: Appearance,
    /// Antall spørsmål per runde. 0 betyr alle.
    pub count: usize,
    /// Skriv svaret i stedet for å velge blant fire.
    pub typing: bool,
    /// Hvilke brett startskjermen viser.
    pub section: Section,
    /// Kodene til stedene den siste ruten gikk mellom.
    pub route: Option<(String, String)>,
    /// Beste resultat per brett og modus: riktige på første forsøk og antall spørsmål.
    pub best: BTreeMap<String, (usize, usize)>,
}

/// Hvor tekstfeltene står denne framen, i eguis punkter.
///
/// Safari på iOS åpner bare tastaturet når et felt får fokus mens fingeren
/// slipper skjermen. egui gir fokus først i neste frame, så nettsiden må
/// selv vite om et trykk traff et tekstfelt. Se `platforms/web/index.html`.
#[derive(Clone, Default)]
pub struct TextFields(pub Vec<egui::Rect>);

/// Melder fra om et tekstfelt som er tegnet denne framen.
pub(crate) fn note_text_field(ctx: &egui::Context, rect: egui::Rect) {
    ctx.data_mut(|data| {
        data.get_temp_mut_or_default::<TextFields>(egui::Id::NULL)
            .0
            .push(rect);
    });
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
    /// Ruteplanleggeren lages første gang veifanen vises.
    planner: Option<route::Planner>,
    planner_tried: bool,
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
            planner: None,
            planner_tried: false,
        }
    }

    pub fn save(&self) -> String {
        serde_json::to_string(&self.settings).unwrap_or_default()
    }

    /// Bakgrunnen før noe er tegnet.
    pub fn clear_color(&self, dark: bool) -> [f32; 4] {
        let palette = if dark { &theme::DARK } else { &theme::LIGHT };
        palette.bg.to_normalized_gamma_f32()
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
        if let Some(mut game) =
            game::Game::new(pack, self.packs[pack].clone(), config, self.settings.typing)
        {
            let plan = self
                .planner
                .as_ref()
                .and_then(|planner| planner.plan.as_ref());
            if let Some(plan) = plan
                && self.packs[pack].boards[board].section == Section::Route
            {
                game.show_route(plan.route.clone());
            }
            self.screen = Screen::Game(Box::new(game));
        }
    }

    /// Feltene for fra og til på veifanen. Brettene for ruten legges i pakken
    /// med veinettet, så de vises og spilles som alle andre brett.
    fn route_panel(&mut self, ui: &mut egui::Ui, lang: Lang, palette: &Palette) {
        let mut changed = false;
        if !self.planner_tried {
            self.planner_tried = true;
            self.planner = route::Planner::new(&self.packs, self.settings.route.as_ref());
            changed = true;
        }
        let Some(planner) = &mut self.planner else {
            ui.label(theme::label(
                lang.pick("Ingen kart har veinett", "No map has a road network"),
                palette.ink_soft,
            ));
            return;
        };
        let pack = self.packs[planner.pack].clone();
        changed |= planner.ui(ui, &pack, lang, palette);
        if changed {
            let mut pack = (*pack).clone();
            pack.boards.retain(|board| board.section != Section::Route);
            let boards = planner.boards(&pack);
            pack.boards.extend(boards);
            self.packs[planner.pack] = Arc::new(pack);
            if let Some(plan) = &planner.plan {
                self.settings.route = Some((plan.codes[0].clone(), plan.codes[1].clone()));
            }
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        if !self.themed {
            theme::install(ui.ctx());
            theme::set_appearance(ui.ctx(), self.settings.appearance);
            self.themed = true;
        }
        ui.data_mut(|data| data.insert_temp(egui::Id::NULL, TextFields::default()));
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
        let palette = theme::palette(ui.ctx());
        let mut start = None;
        page(ui, palette, |ui| {
            ui.horizontal(|ui| {
                ui.heading(lang.pick("KARTSPILL", "MAP GAME"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for (value, label) in [(Lang::En, "EN"), (Lang::Nb, "NO")] {
                        if chip(ui, palette, lang == value, label) {
                            self.settings.lang = value;
                        }
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(theme::label(
                    lang.pick("Spørsmål", "Questions"),
                    palette.ink_soft,
                ));
                for (count, label) in [(10, "10"), (20, "20"), (0, lang.pick("Alle", "All"))] {
                    if chip(ui, palette, self.settings.count == count, label) {
                        self.settings.count = count;
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(theme::label(
                    lang.pick("Utseende", "Appearance"),
                    palette.ink_soft,
                ));
                for (appearance, label) in [
                    (Appearance::System, "Auto"),
                    (Appearance::Light, lang.pick("Lys", "Light")),
                    (Appearance::Dark, lang.pick("Mørk", "Dark")),
                ] {
                    if chip(ui, palette, self.settings.appearance == appearance, label) {
                        self.settings.appearance = appearance;
                        theme::set_appearance(ui.ctx(), appearance);
                    }
                }
            });
            ui.checkbox(
                &mut self.settings.typing,
                lang.pick(
                    "Skriv svaret selv når du navngir",
                    "Type the answer when naming",
                ),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(theme::label(lang.pick("Brett", "Boards"), palette.ink_soft));
                for (section, label) in [
                    (Section::Areas, lang.pick("Områder", "Areas")),
                    (Section::Places, lang.pick("Steder", "Places")),
                    (Section::Nature, lang.pick("Natur", "Nature")),
                    (Section::Route, lang.pick("Vei", "Road")),
                ] {
                    if chip(ui, palette, self.settings.section == section, label) {
                        self.settings.section = section;
                    }
                }
            });

            if self.settings.section == Section::Route {
                self.route_panel(ui, lang, palette);
            }
            for (pack_index, pack) in self.packs.iter().enumerate() {
                let section = self.settings.section;
                let (main, sub): (Vec<_>, Vec<_>) = pack
                    .boards
                    .iter()
                    .enumerate()
                    .filter(|(_, board)| board.section == section)
                    .partition(|(_, board)| !board.id.contains("-i-"));
                for (board_index, board) in main {
                    let row = BoardRow {
                        pack,
                        pack_index,
                        board_index,
                        board,
                    };
                    row.show(ui, lang, palette, &self.settings, &mut start);
                }
                if !sub.is_empty() {
                    let title = lang.pick("Kommuner per fylke", "Municipalities by county");
                    egui::CollapsingHeader::new(theme::label(title, palette.ink))
                        .id_salt(("sub", pack_index))
                        .show(ui, |ui| {
                            for (board_index, board) in sub {
                                let row = BoardRow {
                                    pack,
                                    pack_index,
                                    board_index,
                                    board,
                                };
                                row.show(ui, lang, palette, &self.settings, &mut start);
                            }
                        });
                }
            }

            ui.add_space(10.0);
            ui.label(theme::label(
                lang.pick("Kartdata", "Map data"),
                palette.ink_soft,
            ));
            for pack in &self.packs {
                for source in &pack.meta.sources {
                    let line = format!(
                        "{} · {} · {}",
                        source.name, source.attribution, source.license
                    );
                    ui.label(egui::RichText::new(line).small().color(palette.ink_soft));
                }
            }
        });
        start
    }
}

/// Et lite valg i en rad. Det valgte er fylt med aksentfargen.
fn chip(ui: &mut egui::Ui, palette: &Palette, selected: bool, text: &str) -> bool {
    let (fill, ink, line) = if selected {
        (palette.accent, palette.on_accent, palette.accent)
    } else {
        (egui::Color32::TRANSPARENT, palette.ink, palette.card_line)
    };
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = vec2(10.0, 6.0);
        let button = egui::Button::new(theme::label(text, ink))
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, line))
            .corner_radius(6)
            .min_size(vec2(34.0, 30.0));
        ui.add(button).clicked()
    })
    .inner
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

/// Kortet for ett brett på startskjermen.
struct BoardRow<'a> {
    pack: &'a Pack,
    pack_index: usize,
    board_index: usize,
    board: &'a kart_core::pack::Board,
}

impl BoardRow<'_> {
    fn show(
        &self,
        ui: &mut egui::Ui,
        lang: Lang,
        palette: &Palette,
        settings: &Settings,
        start: &mut Option<(usize, usize, Mode)>,
    ) {
        theme::card(palette).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(egui::RichText::new(">").strong().color(palette.accent));
                ui.label(
                    egui::RichText::new(lang.name(&self.board.name).to_uppercase())
                        .strong()
                        .size(15.0),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let count = format!("{} · {}", self.board.features.len(), self.pack.meta.label);
                    ui.label(theme::label(&count, palette.ink_soft));
                });
            });
            let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
            ui.horizontal(|ui| {
                for (mode, label) in [
                    (Mode::Find, lang.pick("Finn", "Find")),
                    (Mode::Name, lang.pick("Navngi", "Name")),
                ] {
                    let config = SessionConfig {
                        board: self.board_index,
                        mode,
                        count: None,
                        seed: 0,
                        choices: 4,
                        strict_spelling: false,
                    };
                    let text = match settings.best.get(&best_key(self.pack, &config)) {
                        Some((right, total)) => format!("{label}  {right}/{total}"),
                        None => label.to_string(),
                    };
                    let button =
                        egui::Button::new(text.to_uppercase()).min_size(vec2(width, theme::TOUCH));
                    if ui.add(button).clicked() {
                        *start = Some((self.pack_index, self.board_index, mode));
                    }
                }
            });
        });
    }
}

/// Resultatskjermen. Gir `Some(true)` for ny runde og `Some(false)` for start.
fn result(ui: &mut egui::Ui, summary: &game::Summary, lang: Lang) -> Option<bool> {
    let palette = theme::palette(ui.ctx());
    let mut choice = None;
    page(ui, palette, |ui| {
        ui.heading(summary.board_name.to_uppercase());
        let headline = format!(
            "{} {} {} {}",
            summary.first_try,
            lang.pick("av", "of"),
            summary.total,
            lang.pick("riktige på første forsøk", "right on the first try")
        );
        ui.label(egui::RichText::new(headline).size(17.0).strong());
        let seconds = summary.seconds.round() as u64;
        ui.label(theme::label(
            &format!(
                "{} {}:{:02}",
                lang.pick("Tid", "Time"),
                seconds / 60,
                seconds % 60
            ),
            palette.ink_soft,
        ));
        if !summary.missed.is_empty() {
            ui.add_space(6.0);
            ui.label(theme::label(
                lang.pick("Disse bør du øve på", "Worth practising"),
                palette.bad,
            ));
            ui.label(summary.missed.join(", "));
        }
        ui.add_space(10.0);
        let size = vec2(ui.available_width(), theme::TOUCH + 4.0);
        if ui
            .add(
                egui::Button::new(
                    egui::RichText::new(lang.pick("SPILL IGJEN", "PLAY AGAIN"))
                        .color(palette.on_accent),
                )
                .fill(palette.accent)
                .min_size(size),
            )
            .clicked()
        {
            choice = Some(true);
        }
        if ui
            .add(egui::Button::new(lang.pick("TIL START", "HOME")).min_size(size))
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

/// En side med rulling og en smal kolonne midt på skjermen.
fn page(ui: &mut egui::Ui, palette: &Palette, add: impl FnOnce(&mut egui::Ui)) {
    let full = ui.max_rect();
    ui.painter().rect_filled(full, 0.0, palette.bg);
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
