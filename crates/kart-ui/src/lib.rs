//! Skjermer og komponenter. Kjenner egui, men ikke eframe eller plattformen.

mod game;
mod minimap;
mod route;
pub mod text;
pub mod theme;
mod touch;
mod trivia;

use std::collections::BTreeMap;
use std::sync::Arc;

use egui::vec2;
use kart_core::game::{Mode, SessionConfig};
use kart_core::pack::{Pack, Section};
use kart_core::terrain::{LayerKind, LoadedTerrain, Terrain};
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
    /// Terrenglagene som tegnes oppå kartet.
    pub layers: Layers,
    /// Kodene til stedene den siste ruten gikk mellom.
    pub route: Option<(String, String)>,
    /// Beste resultat per brett og modus: riktige på første forsøk og antall spørsmål.
    pub best: BTreeMap<String, (usize, usize)>,
}

/// Hvilke terrenglag som er slått på. Et lag vises på kartene som har det.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layers {
    pub elevation: bool,
    pub forest: bool,
    pub urban: bool,
}

impl Default for Layers {
    fn default() -> Self {
        Self {
            elevation: true,
            forest: false,
            urban: false,
        }
    }
}

impl Layers {
    pub fn any(self) -> bool {
        self.elevation || self.forest || self.urban
    }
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
    Settings,
    Game(Box<game::Game>),
    Result(game::Summary),
}

pub struct App {
    packs: Vec<Arc<Pack>>,
    terrain: Vec<Terrain>,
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
    pub fn new(packs: Vec<Pack>, terrain: Vec<Terrain>, saved: Option<&str>) -> Self {
        let mut settings: Settings = saved
            .and_then(|text| serde_json::from_str(text).ok())
            .unwrap_or_default();
        if saved.is_none() {
            settings.count = 10;
        }
        Self {
            packs: packs.into_iter().map(Arc::new).collect(),
            terrain,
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
        let terrain = self.terrain_for(&self.packs[pack], board);
        if let Some(mut game) = game::Game::new(
            pack,
            self.packs[pack].clone(),
            terrain,
            config,
            self.settings.typing,
        ) {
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

    /// Terrenglagene til kartet et brett spilles på, pakket ut. Når alle
    /// lagene er slått av, lastes ingenting.
    fn terrain_for(&self, pack: &Pack, board: usize) -> Option<Arc<LoadedTerrain>> {
        if !self.settings.layers.any() {
            return None;
        }
        let map = pack.maps.get(pack.boards.get(board)?.map as usize)?;
        let region = self
            .terrain
            .iter()
            .find_map(|terrain| terrain.region_for(&pack.meta.dataset, &map.id))?;
        LoadedTerrain::from_region(region).map(Arc::new)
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
            Screen::Home => match self.home(ui) {
                Some(Choice::Play(pack, board, mode)) => start = Some((pack, board, mode)),
                Some(Choice::Settings) => next = Some(Screen::Settings),
                None => {}
            },
            Screen::Settings => {
                if self.settings_page(ui) {
                    next = Some(Screen::Home);
                }
            }
            Screen::Game(game) => match game.ui(ui, lang, self.settings.layers) {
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

    /// Startskjermen. Gir det spilleren valgte.
    fn home(&mut self, ui: &mut egui::Ui) -> Option<Choice> {
        let lang = self.settings.lang;
        let palette = theme::palette(ui.ctx());
        let mut start = None;
        let mut open_settings = false;
        page(ui, palette, |ui| {
            ui.horizontal(|ui| {
                ui.heading(lang.pick("KARTSPILL", "MAP GAME"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = lang.pick("Innstillinger", "Settings");
                    open_settings = chip(ui, palette, false, label);
                });
            });
            let counts = [(10, "10"), (20, "20"), (0, lang.pick("Alle", "All"))];
            let name = lang.pick("Spørsmål", "Questions");
            if let Some(count) = choice(ui, palette, name, self.settings.count, &counts) {
                self.settings.count = count;
            }
            let name = lang.pick(
                "Skriv svaret selv når du navngir",
                "Type the answer when naming",
            );
            switch(ui, palette, name, &mut self.settings.typing, &[]);
            let sections = [
                (Section::Areas, lang.pick("Områder", "Areas")),
                (Section::Places, lang.pick("Steder", "Places")),
                (Section::Nature, lang.pick("Natur", "Nature")),
                (Section::Route, lang.pick("Vei", "Road")),
            ];
            let name = lang.pick("Brett", "Boards");
            if let Some(section) = choice(ui, palette, name, self.settings.section, &sections) {
                self.settings.section = section;
            }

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
                    .partition(|(_, board)| board.group.is_none());
                for (board_index, board) in main {
                    let row = BoardRow {
                        pack,
                        pack_index,
                        board_index,
                        board,
                    };
                    row.show(ui, lang, palette, &self.settings, &mut start);
                }
                // Brett i samme gruppe står etter hverandre i pakken.
                for group in sub.chunk_by(|(_, a), (_, b)| a.group == b.group) {
                    let Some(title) = &group[0].1.group else {
                        continue;
                    };
                    egui::CollapsingHeader::new(theme::label(lang.name(title), palette.ink))
                        .id_salt(("sub", pack_index, &title.nb))
                        .show(ui, |ui| {
                            for &(board_index, board) in group {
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
            let packs = self.packs.iter().flat_map(|pack| &pack.meta.sources);
            let terrain = self.terrain.iter().flat_map(|terrain| &terrain.sources);
            // Flere pakker bruker samme kilde. Den nevnes én gang.
            let mut lines: Vec<String> = Vec::new();
            for source in packs.chain(terrain) {
                let line = format!(
                    "{} · {} · {}",
                    source.name, source.attribution, source.license
                );
                if !lines.contains(&line) {
                    lines.push(line);
                }
            }
            for line in lines {
                ui.label(egui::RichText::new(line).small().color(palette.ink_soft));
            }
        });
        if open_settings {
            return Some(Choice::Settings);
        }
        start.map(|(pack, board, mode)| Choice::Play(pack, board, mode))
    }

    /// «Bare Norge» når bare noen av settene med terrenglag har et lag av
    /// dette slaget, og `None` når alle eller ingen har det.
    fn only_in(&self, kind: LayerKind, lang: Lang) -> Option<String> {
        let (with, without): (Vec<_>, Vec<_>) =
            self.terrain.iter().partition(|terrain| terrain.has(kind));
        if with.is_empty() || without.is_empty() {
            return None;
        }
        let names: Vec<String> = with
            .iter()
            .map(|terrain| lang.name(&terrain.name).to_string())
            .collect();
        Some(format!(
            "{} {}",
            lang.pick("Bare", "Only"),
            list(&names, lang.pick("og", "and"))
        ))
    }

    /// Innstillingene. Gir `true` når spilleren vil tilbake til start.
    fn settings_page(&mut self, ui: &mut egui::Ui) -> bool {
        let lang = self.settings.lang;
        let palette = theme::palette(ui.ctx());
        let mut back = ui.input(|i| i.key_pressed(egui::Key::Escape));
        page(ui, palette, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .add(egui::Button::new("‹").min_size(vec2(theme::TOUCH, theme::TOUCH)))
                    .clicked()
                {
                    back = true;
                }
                ui.heading(lang.pick("INNSTILLINGER", "SETTINGS"));
            });

            ui.add_space(4.0);
            ui.label(theme::label(
                lang.pick("Kartlag", "Map layers"),
                palette.ink_soft,
            ));
            theme::card(palette).show(ui, |ui| {
                ui.set_width(ui.available_width());
                // Høydelagene ligger oppå hverandre, så prøven viser tre trinn.
                let [r, g, b, a] = palette.relief;
                let relief: Vec<[u8; 4]> = (1..=3)
                    .map(|steps| {
                        let clear = (1.0 - a as f32 / 255.0).powi(steps);
                        [r, g, b, ((1.0 - clear) * 255.0).round() as u8]
                    })
                    .collect();
                // Trinnene står i dataene, så teksten følger dem.
                let mut steps = vec![
                    lang.pick(
                        "Fjell og daler i noen få trinn",
                        "Mountains and valleys in a few steps",
                    )
                    .to_string(),
                ];
                steps.extend(self.terrain.iter().map(|terrain| {
                    let heights: Vec<String> = terrain
                        .elevation_steps()
                        .iter()
                        .map(u16::to_string)
                        .collect();
                    format!(
                        "{}: {} m",
                        lang.name(&terrain.name),
                        list(&heights, lang.pick("og", "and"))
                    )
                }));
                let forest = self.only_in(LayerKind::Forest, lang).unwrap_or_else(|| {
                    lang.pick("Der det vokser skog", "Where forest grows")
                        .to_string()
                });
                let urban = lang
                    .pick(
                        "Tettbebyggelse og storbyer",
                        "Built-up areas and large cities",
                    )
                    .to_string();
                let layers = &mut self.settings.layers;
                let rows = [
                    (
                        &mut layers.elevation,
                        relief.as_slice(),
                        lang.pick("Høyde", "Elevation"),
                        steps,
                    ),
                    (
                        &mut layers.forest,
                        &[palette.forest],
                        lang.pick("Skog", "Forest"),
                        vec![forest],
                    ),
                    (
                        &mut layers.urban,
                        &[palette.urban],
                        lang.pick("Byer og tettsteder", "Towns and built-up areas"),
                        vec![urban],
                    ),
                ];
                // Forklaringen står tett under laget den hører til.
                ui.spacing_mut().item_spacing.y = 3.0;
                for (index, (shown, veils, name, about)) in rows.into_iter().enumerate() {
                    if index > 0 {
                        ui.add_space(10.0);
                    }
                    switch(ui, palette, name, shown, veils);
                    for line in about {
                        ui.label(egui::RichText::new(line).small().color(palette.ink_soft));
                    }
                }
            });

            ui.add_space(4.0);
            ui.label(theme::label(
                lang.pick("Generelt", "General"),
                palette.ink_soft,
            ));
            theme::card(palette).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let appearances = [
                    (Appearance::System, "Auto"),
                    (Appearance::Light, lang.pick("Lys", "Light")),
                    (Appearance::Dark, lang.pick("Mørk", "Dark")),
                ];
                let name = lang.pick("Utseende", "Appearance");
                let current = self.settings.appearance;
                if let Some(appearance) = choice(ui, palette, name, current, &appearances) {
                    self.settings.appearance = appearance;
                    theme::set_appearance(ui.ctx(), appearance);
                }
                let langs = [(Lang::Nb, "Norsk"), (Lang::En, "English")];
                let name = lang.pick("Språk", "Language");
                if let Some(value) = choice(ui, palette, name, lang, &langs) {
                    self.settings.lang = value;
                }
            });
        });
        back
    }
}

/// Høyden på en rad med en innstilling, og på valgene i den.
const ROW: f32 = 30.0;
/// Avstanden mellom valgene i en rad.
const CHIP_GAP: f32 = 4.0;
/// Luften rundt teksten i et valg.
const CHIP_PADDING: egui::Vec2 = vec2(10.0, 6.0);
/// Ett felt i en fargeprøve.
const SWATCH: egui::Vec2 = vec2(18.0, 16.0);

/// Én innstilling på en rad: navnet til venstre og valget til høyre.
///
/// Valget fylles inn fra høyre, så det som skal stå ytterst legges til først.
/// Et navn som ikke får plass ved siden av valget, brytes over flere linjer.
fn setting<N, C>(
    ui: &mut egui::Ui,
    name: impl FnOnce(&mut egui::Ui) -> N,
    control: impl FnOnce(&mut egui::Ui) -> C,
) -> (N, C) {
    egui::Sides::new()
        .height(ROW)
        .shrink_left()
        .wrap()
        .show(ui, name, control)
}

/// En innstilling med noen få valg, der det gjeldende er fylt. Gir valget
/// spilleren trykket på. Er det for trangt til at navnet får plass ved siden
/// av valgene, står det over dem.
fn choice<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    palette: &Palette,
    name: &str,
    current: T,
    choices: &[(T, &str)],
) -> Option<T> {
    let gaps = CHIP_GAP * choices.len().saturating_sub(1) as f32;
    let widths = choices.iter().map(|(_, label)| chip_width(ui, label));
    let width = gaps + widths.sum::<f32>();
    let mut picked = None;
    // Valgene står i et felt med kjent bredde. Da kan de legges inn fra
    // venstre selv om feltet står til høyre, og tabulatoren følger
    // leseretningen.
    let chips = |ui: &mut egui::Ui| {
        let layout = egui::Layout::left_to_right(egui::Align::Center);
        ui.allocate_ui_with_layout(vec2(width, ROW), layout, |ui| {
            ui.spacing_mut().item_spacing.x = CHIP_GAP;
            for &(value, label) in choices {
                if chip(ui, palette, current == value, label) {
                    picked = Some(value);
                }
            }
        });
    };
    let beside = text_width(ui, name).ceil() + ui.spacing().item_spacing.x + width;
    if beside <= ui.available_width() {
        setting(
            ui,
            |ui| {
                ui.label(name);
            },
            chips,
        );
    } else {
        ui.label(name);
        let row = vec2(ui.available_width(), ROW);
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        ui.allocate_ui_with_layout(row, layout, chips);
    }
    picked
}

/// En innstilling som er av eller på. `veils` gir en fargeprøve etter navnet.
/// Et trykk på navnet slår også av og på.
fn switch(ui: &mut egui::Ui, palette: &Palette, name: &str, on: &mut bool, veils: &[[u8; 4]]) {
    let (pressed, ()) = setting(
        ui,
        |ui| {
            if !veils.is_empty() {
                // Navnet brytes før fargeprøven, så begge får plass.
                let sample = SWATCH.x * veils.len() as f32 + ui.spacing().item_spacing.x;
                ui.set_max_width((ui.available_width() - sample).max(0.0));
            }
            let label = egui::Label::new(name)
                .selectable(false)
                .sense(egui::Sense::CLICK);
            let pressed = ui.add(label).clicked();
            if !veils.is_empty() {
                swatch(ui, palette, veils);
            }
            pressed
        },
        |ui| toggle(ui, palette, on, name),
    );
    if pressed {
        *on = !*on;
    }
}

/// Bryteren i en innstilling som er av eller på. Skjermlesere får `name`.
fn toggle(ui: &mut egui::Ui, palette: &Palette, on: &mut bool, name: &str) {
    const TRACK: egui::Vec2 = vec2(44.0, 24.0);
    let (rect, mut response) = ui.allocate_exact_size(vec2(TRACK.x, ROW), egui::Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let (enabled, state) = (ui.is_enabled(), *on);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, enabled, state, name));
    if !ui.is_rect_visible(rect) {
        return;
    }
    // Knotten glir over når bryteren slås av eller på.
    let slide = ui.ctx().animate_bool_responsive(response.id, *on);
    let track = egui::Rect::from_center_size(rect.center(), TRACK);
    let radius = TRACK.y / 2.0;
    let fill = egui::Color32::TRANSPARENT.lerp_to_gamma(palette.accent, slide);
    let line = palette.card_line.lerp_to_gamma(palette.accent, slide);
    ui.painter().rect(
        track,
        radius,
        fill,
        egui::Stroke::new(1.0, line),
        egui::StrokeKind::Inside,
    );
    let x = egui::lerp((track.left() + radius)..=(track.right() - radius), slide);
    let knob = palette.ink_soft.lerp_to_gamma(palette.on_accent, slide);
    ui.painter()
        .circle_filled(egui::pos2(x, track.center().y), radius - 4.0, knob);
    if response.has_focus() {
        ui.painter().rect_stroke(
            track.expand(2.0),
            radius + 2.0,
            egui::Stroke::new(1.0, palette.accent),
            egui::StrokeKind::Outside,
        );
    }
}

/// En oppramsing i løpende tekst: «a, b og c».
fn list(items: &[String], and: &str) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} {and} {last}", first.join(", ")),
    }
}

/// Det spilleren kan velge på startskjermen.
enum Choice {
    /// Kartpakke, brett og modus.
    Play(usize, usize, Mode),
    Settings,
}

/// En liten prøve på et kartlag: flatetonen med lagets farge oppå, ett felt
/// per farge.
fn swatch(ui: &mut egui::Ui, palette: &Palette, veils: &[[u8; 4]]) {
    let size = vec2(SWATCH.x * veils.len() as f32, SWATCH.y);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let [r, g, b, _] = palette.tints[0];
    ui.painter()
        .rect_filled(rect, 3.0, egui::Color32::from_rgb(r, g, b));
    for (index, veil) in veils.iter().enumerate() {
        let left = rect.min.x + SWATCH.x * index as f32;
        let field = egui::Rect::from_min_size(egui::pos2(left, rect.min.y), SWATCH);
        let [r, g, b, a] = *veil;
        let radius = egui::CornerRadius {
            nw: if index == 0 { 3 } else { 0 },
            sw: if index == 0 { 3 } else { 0 },
            ne: if index + 1 == veils.len() { 3 } else { 0 },
            se: if index + 1 == veils.len() { 3 } else { 0 },
        };
        ui.painter().rect_filled(
            field,
            radius,
            egui::Color32::from_rgba_unmultiplied(r, g, b, a),
        );
    }
    ui.painter().rect_stroke(
        rect,
        3.0,
        egui::Stroke::new(1.0, palette.card_line),
        egui::StrokeKind::Inside,
    );
}

/// Et lite valg i en rad. Det valgte er fylt med aksentfargen.
fn chip(ui: &mut egui::Ui, palette: &Palette, selected: bool, text: &str) -> bool {
    let (fill, ink, line) = if selected {
        (palette.accent, palette.on_accent, palette.accent)
    } else {
        (egui::Color32::TRANSPARENT, palette.ink, palette.card_line)
    };
    let width = chip_width(ui, text);
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = CHIP_PADDING;
        let button = egui::Button::new(theme::label(text, ink))
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, line))
            .corner_radius(6)
            .min_size(vec2(width, ROW));
        ui.add(button).clicked()
    })
    .inner
}

/// Bredden på et valg med denne teksten. Den regnes ut på forhånd, så en rad
/// med valg vet hvor bred den blir før den tegnes.
fn chip_width(ui: &egui::Ui, text: &str) -> f32 {
    let text = theme::label(text, egui::Color32::PLACEHOLDER);
    (text_width(ui, text) + 2.0 * CHIP_PADDING.x)
        .ceil()
        .max(34.0)
}

/// Bredden på en tekst satt på én linje.
fn text_width(ui: &egui::Ui, text: impl Into<egui::WidgetText>) -> f32 {
    let wrap = Some(egui::TextWrapMode::Extend);
    let galley = text
        .into()
        .into_galley(ui, wrap, f32::INFINITY, egui::TextStyle::Body);
    galley.size().x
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
    // Rullefeltet ligger oppå høyre kant av rulleområdet og tar trykkene der.
    // Det får plass i margen, så valgene ytterst i kolonnen går fri.
    let area = column.with_max_x(column.max.x + ui.spacing().scroll.bar_width);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(&mut child, |ui| {
            ui.set_width(width);
            add(ui);
            ui.add_space(24.0);
        });
}
