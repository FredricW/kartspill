//! Forsiden og veien inn til et brett: temafliser for Norge og verden, en
//! side med brettene i hvert tema, og et ark for temaer med bare ett brett.

use std::sync::Arc;

use egui::{
    Align2, Color32, FontId, Rect, Role, Sense, Stroke, StrokeKind, WidgetInfo, pos2, vec2,
};
use kart_core::emblem::Kind;
use kart_core::game::{Clue, Mode, SessionConfig};
use kart_core::pack::{Board, Pack, Section};

use crate::icon::{self, Icon};
use crate::text::Lang;
use crate::theme::{self, Palette};
use crate::{App, Choice, Column, best_key, brand, chip, has_places, motion, playable, switch};

/// Det et brett handler om. Hvert tema har en flis på forsiden.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Theme {
    Counties,
    Municipalities,
    /// Fylkene, spurt etter med våpenet.
    CountyArms,
    /// Kommunene, spurt etter med våpenet.
    MunicipalityArms,
    Towns,
    /// Bydelene i de største byene, med ett kart per by.
    Districts,
    Mountains,
    Fjords,
    Lakes,
    Islands,
    Glaciers,
    /// Svalbard og Jan Mayen: øyene, og stedene, fjordene, breene og fjellene
    /// på dem. Alle brettene i pakken hører hit.
    Svalbard,
    /// Steder der noe skjedde, spurt etter med et spørsmål.
    Events,
    /// Kjente bygg og naturperler, spurt etter med navnet.
    Landmarks,
    /// Jernbanestasjonene, med banene tegnet på kartet.
    Stations,
    Route,
    Countries,
    Capitals,
    /// Landene, spurt etter med flagget.
    Flags,
    /// Verdenshavene og randhavene på et kart over hele verden.
    Seas,
    /// Delstatene i et land, med ett kart per land. USA er det eneste landet
    /// foreløpig, så tittelen på flisen sier det.
    States,
}

impl Theme {
    const NORWAY: [Self; 16] = [
        Self::Counties,
        Self::Municipalities,
        Self::CountyArms,
        Self::MunicipalityArms,
        Self::Towns,
        Self::Districts,
        Self::Mountains,
        Self::Fjords,
        Self::Lakes,
        Self::Islands,
        Self::Glaciers,
        Self::Svalbard,
        Self::Landmarks,
        Self::Events,
        // Jernbanen og veien står sammen til slutt.
        Self::Stations,
        Self::Route,
    ];
    const WORLD: [Self; 5] = [
        Self::Countries,
        Self::Capitals,
        Self::Flags,
        Self::Seas,
        Self::States,
    ];

    /// Temaet med de samme brettene spurt etter med navn, for et tema som
    /// spør med flagg eller våpen.
    fn base(self) -> Option<Self> {
        match self {
            Self::CountyArms => Some(Self::Counties),
            Self::MunicipalityArms => Some(Self::Municipalities),
            Self::Flags => Some(Self::Countries),
            _ => None,
        }
    }

    /// Hva spilleren får se i temaet.
    fn clue(self) -> Clue {
        match self.base() {
            Some(_) => Clue::Emblem,
            None => Clue::Map,
        }
    }

    /// Temaet til et brett spilt med `clue`.
    fn played(pack: &Pack, board: &Board, clue: Clue) -> Option<Self> {
        let base = Self::of(pack, board)?;
        match clue {
            Clue::Map => Some(base),
            Clue::Emblem => Self::NORWAY
                .into_iter()
                .chain(Self::WORLD)
                .find(|theme| theme.base() == Some(base)),
        }
    }

    /// Temaet til et brett. Nivået brettet spør om avgjør. Naturpakken har
    /// ett nivå for alt, og der sier brettets id hva det er. Svalbard er ett
    /// tema, så fjellene der ikke blandes med fjellene på fastlandet.
    pub fn of(pack: &Pack, board: &Board) -> Option<Self> {
        if board.section == Section::Route {
            return Some(Self::Route);
        }
        if pack.meta.dataset == "svalbard" {
            return Some(Self::Svalbard);
        }
        Some(match pack.levels.get(board.level as usize)?.id.as_str() {
            "fylke" => Self::Counties,
            "kommune" => Self::Municipalities,
            "by" => Self::Towns,
            "bydel" => Self::Districts,
            "fjell" => Self::Mountains,
            "hendelse" => Self::Events,
            crate::LANDMARK_LEVEL => Self::Landmarks,
            crate::STATION_LEVEL | crate::RAILWAY_LEVEL => Self::Stations,
            "land" => Self::Countries,
            "hovedstad" => Self::Capitals,
            "hav" | "verdenshav" => Self::Seas,
            "delstat" => Self::States,
            _ => match board.id.split('-').next()? {
                "fjorder" => Self::Fjords,
                "innsjoer" => Self::Lakes,
                "oyer" => Self::Islands,
                "isbreer" => Self::Glaciers,
                _ => return None,
            },
        })
    }

    fn title(self, lang: Lang) -> &'static str {
        match self {
            Self::Counties => lang.pick("Fylker", "Counties"),
            Self::Municipalities => lang.pick("Kommuner", "Municipalities"),
            Self::CountyArms => lang.pick("Fylkesvåpen", "County arms"),
            Self::MunicipalityArms => lang.pick("Kommunevåpen", "Municipal arms"),
            Self::Flags => lang.pick("Flagg", "Flags"),
            Self::Towns => lang.pick("Byer", "Towns"),
            Self::Districts => lang.pick("Bydeler", "Districts"),
            Self::Mountains => lang.pick("Fjell", "Mountains"),
            Self::Fjords => lang.pick("Fjorder", "Fjords"),
            Self::Lakes => lang.pick("Innsjøer", "Lakes"),
            Self::Islands => lang.pick("Øyer", "Islands"),
            Self::Glaciers => lang.pick("Isbreer", "Glaciers"),
            Self::Svalbard => "Svalbard",
            Self::Events => lang.pick("Hendelser", "Events"),
            Self::Landmarks => lang.pick("Severdigheter", "Landmarks"),
            Self::Stations => lang.pick("Jernbane", "Railways"),
            Self::Route => lang.pick("Vei", "Road"),
            Self::Countries => lang.pick("Land", "Countries"),
            Self::Capitals => lang.pick("Hovedsteder", "Capitals"),
            Self::Seas => lang.pick("Hav", "Seas"),
            Self::States => lang.pick("Delstater i USA", "US states"),
        }
    }

    /// Det temaet teller opp, som i «50 delstater». Det er tittelen, uten
    /// landet når tittelen sier hvor forekomstene ligger.
    fn noun(self, lang: Lang) -> &'static str {
        match self {
            Self::States => lang.pick("Delstater", "States"),
            _ => self.title(lang),
        }
    }

    fn icon(self) -> &'static Icon {
        match self {
            Self::Counties => &icon::COUNTIES,
            Self::Municipalities => &icon::MUNICIPALITIES,
            Self::CountyArms => &icon::COUNTY_ARMS,
            Self::MunicipalityArms => &icon::MUNICIPALITY_ARMS,
            Self::Flags => &icon::FLAGS,
            Self::Towns => &icon::TOWNS,
            Self::Districts => &icon::DISTRICTS,
            Self::Mountains => &icon::MOUNTAINS,
            Self::Fjords => &icon::FJORDS,
            Self::Lakes => &icon::LAKES,
            Self::Islands => &icon::ISLANDS,
            Self::Glaciers => &icon::GLACIERS,
            Self::Svalbard => &icon::SVALBARD,
            Self::Events => &icon::EVENTS,
            Self::Landmarks => &icon::LANDMARKS,
            Self::Stations => &icon::STATIONS,
            Self::Route => &icon::ROUTE,
            Self::Countries => &icon::COUNTRIES,
            Self::Capitals => &icon::CAPITALS,
            Self::Seas => &icon::SEAS,
            Self::States => &icon::STATES,
        }
    }

    /// Aksentfargen til temaet, for mørkt og lyst utseende.
    fn accent(self, dark: bool) -> Color32 {
        let (in_dark, in_light) = match self {
            Self::Counties => (0x7aa2f7, 0x1f4fbf),
            Self::Municipalities => (0xbb9af7, 0x6b3fc4),
            Self::CountyArms => (0xa9b8ff, 0x3f4fc0),
            Self::MunicipalityArms => (0xe6a3f2, 0x8d2fa8),
            Self::Flags => (0xffd166, 0x946200),
            Self::Towns => (0xff9e64, 0xb5521a),
            Self::Districts => (0xf0937a, 0xa8432a),
            Self::Mountains => (0xe0af68, 0x8a6412),
            Self::Fjords => (0x7dcfff, 0x0f6f9c),
            Self::Lakes => (0x4fd6be, 0x0f7a6a),
            Self::Islands => (0xc3e88d, 0x56781a),
            Self::Glaciers => (0xb4f9f8, 0x4a7d92),
            Self::Svalbard => (0xd5e3ff, 0x3d5a80),
            Self::Events => (0xffb86b, 0xa8501c),
            Self::Landmarks => (0xf4a9c0, 0xa1386a),
            Self::Stations => (0xc0caf5, 0x4a5578),
            Self::Route => (0xf7768e, 0xc23a50),
            Self::Countries => (0x9ece6a, 0x2f7d3a),
            Self::Capitals => (0xff86d0, 0xb02a86),
            Self::Seas => (0x66c2ff, 0x0b63a6),
            Self::States => (0x5fb3ff, 0x1565c0),
        };
        let hex: u32 = if dark { in_dark } else { in_light };
        Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
    }

    /// Paletten med temaets aksentfarge.
    fn palette(self, ctx: &egui::Context) -> Palette {
        let dark = ctx.theme() == egui::Theme::Dark;
        Palette {
            accent: self.accent(dark),
            ..*theme::palette(ctx)
        }
    }
}

/// En flis på forsiden.
struct Tile {
    theme: Theme,
    note: String,
}

/// Kortet for den halvferdige runden på forsiden.
struct Unfinished {
    palette: Palette,
    title: String,
    note: String,
    /// Hvor stor del av runden som er besvart.
    part: f32,
}

/// Et brett på en temaside.
struct Row {
    pack: usize,
    board: usize,
    title: String,
    note: String,
    best: Option<String>,
    group: Option<String>,
}

impl App {
    /// Brettene i et tema som pakke og brett, i pakkenes rekkefølge.
    ///
    /// Et tema som spør med flagg eller våpen har brettene til temaet det
    /// bygger på, så sant appen har bilder til dem.
    fn boards(&self, theme: Theme) -> Vec<(usize, usize)> {
        let base = theme.base();
        let mut found = Vec::new();
        for (pack_index, pack) in self.packs.iter().enumerate() {
            for (board_index, board) in pack.boards.iter().enumerate() {
                let pictured = base.is_none() || self.gallery.kind(pack, board.level).is_some();
                if Theme::of(pack, board) == Some(base.unwrap_or(theme)) && pictured {
                    found.push((pack_index, board_index));
                }
            }
        }
        found
    }

    /// Modusene et tema kan spilles i. «Plasser» finnes der brettene spør om
    /// steder og spørsmålet er et navn, og «Reise» der stedene ligger langs
    /// en bane eller en vei.
    fn modes(&self, theme: Theme) -> &'static [Mode] {
        let places = |&(pack, board): &(usize, usize)| has_places(&self.packs[pack], board);
        if matches!(theme, Theme::Stations | Theme::Route) {
            &[Mode::Find, Mode::Name, Mode::Pin, Mode::Journey]
        } else if theme.clue() == Clue::Map && self.boards(theme).iter().any(places) {
            &[Mode::Find, Mode::Name, Mode::Pin]
        } else {
            &[Mode::Find, Mode::Name]
        }
    }

    /// Modusen som er valgt i et tema. Den som sist ble valgt gjelder, så
    /// sant temaet har den.
    fn mode(&self, theme: Theme) -> Mode {
        let mode = self.settings.mode;
        if self.modes(theme).contains(&mode) {
            mode
        } else {
            Mode::Find
        }
    }

    /// Hva slags bilder et tema spør med, hvis det spør med bilder.
    fn clue_kind(&self, theme: Theme) -> Option<Kind> {
        theme.base()?;
        let (pack, board) = *self.boards(theme).first()?;
        let pack = &self.packs[pack];
        self.gallery.kind(pack, pack.boards[board].level)
    }

    /// Flisen til et tema, eller `None` når ingen kart har noe å by på.
    fn tile(&self, theme: Theme, lang: Lang) -> Option<Tile> {
        let note = if theme == Theme::Route {
            let roads = |pack: &Arc<Pack>| pack.maps.iter().any(|map| map.roads.is_some());
            if !self.packs.iter().any(roads) {
                return None;
            }
            lang.pick("Fra sted til sted", "From place to place")
                .to_string()
        } else {
            match self.boards(theme)[..] {
                [] => return None,
                [(pack, board)] => format!(
                    "{} {}",
                    self.packs[pack].boards[board].features.len(),
                    theme.noun(lang).to_lowercase()
                ),
                ref many => format!("{} {}", many.len(), lang.pick("brett", "boards")),
            }
        };
        Some(Tile { theme, note })
    }

    /// Radene på en temaside. Brettene som står alene kommer først, så
    /// gruppene, som kommunene i hvert fylke.
    fn rows(&self, theme: Theme) -> Vec<Row> {
        let lang = self.settings.lang;
        let mut rows: Vec<Row> = self
            .boards(theme)
            .into_iter()
            .map(|(pack_index, board_index)| {
                let pack = &self.packs[pack_index];
                let board = &pack.boards[board_index];
                let what = match theme {
                    Theme::Route if board.level == 0 => lang.pick("kommuner", "municipalities"),
                    Theme::Route => lang.pick("steder", "places"),
                    // Brettene spør om hvert sitt: øyer, fjorder og fjell.
                    Theme::Svalbard => lang.name(&pack.levels[board.level as usize].name),
                    // Temaet heter etter jernbanen, og brettene spør om
                    // banene eller stasjonene.
                    Theme::Stations if pack.levels[board.level as usize].lines => {
                        lang.pick("baner", "lines")
                    }
                    Theme::Stations => lang.pick("stasjoner", "stations"),
                    _ => theme.noun(lang),
                };
                let config = SessionConfig {
                    board: board_index,
                    mode: playable(pack, board_index, self.mode(theme)),
                    clue: theme.clue(),
                    count: None,
                    seed: 0,
                    choices: 4,
                    strict_spelling: false,
                };
                let best = self.settings.best.get(&best_key(pack, &config));
                Row {
                    pack: pack_index,
                    board: board_index,
                    title: lang.name(&board.name).to_string(),
                    note: format!("{} {}", board.features.len(), what.to_lowercase()),
                    best: best.map(|(right, total)| {
                        format!("{} {right}/{total}", lang.pick("Beste", "Best"))
                    }),
                    group: board
                        .group
                        .as_ref()
                        .map(|group| lang.name(group).to_string()),
                }
            })
            .collect();
        // Gruppene står i alfabetisk rekkefølge, uansett rekkefølgen i pakken.
        rows.sort_by(|a, b| {
            let key = |row: &Row| {
                (
                    row.group.clone(),
                    row.group.as_ref().map(|_| row.title.clone()),
                )
            };
            key(a).cmp(&key(b))
        });
        rows
    }

    /// Forsiden. Gir det spilleren valgte.
    pub(crate) fn home(&mut self, ui: &mut egui::Ui) -> Option<Choice> {
        let lang = self.settings.lang;
        let palette = theme::palette(ui.ctx());
        let mut choice = None;
        let mut opened = None;

        let sections: Vec<(&str, Vec<Tile>)> = [
            (lang.pick("Norge", "Norway"), &Theme::NORWAY[..]),
            (lang.pick("Verden", "World"), &Theme::WORLD[..]),
        ]
        .into_iter()
        .map(|(title, themes)| {
            let tiles = themes.iter().filter_map(|theme| self.tile(*theme, lang));
            (title, tiles.collect())
        })
        .collect();
        // Brett som ikke finnes lenger, hoppes over.
        let recent: Vec<(Theme, &str, Mode, Clue, usize, usize)> = self
            .settings
            .recent
            .iter()
            .filter_map(|recent| {
                let (pack_index, pack) = self
                    .packs
                    .iter()
                    .enumerate()
                    .find(|(_, pack)| pack.meta.dataset == recent.dataset)?;
                let board_index = pack.boards.iter().position(|b| b.id == recent.board)?;
                let board = &pack.boards[board_index];
                let theme = Theme::played(pack, board, recent.clue)?;
                Some((
                    theme,
                    lang.name(&board.name),
                    recent.mode,
                    recent.clue,
                    pack_index,
                    board_index,
                ))
            })
            .collect();

        let unfinished = self.unfinished_card(ui.ctx());

        Column::new(ui, palette, "home").scroll(ui, |ui| {
            ui.horizontal(|ui| {
                ui.set_min_height(theme::TOUCH);
                let (slot, response) = ui.allocate_exact_size(brand::size(ui), Sense::hover());
                response.widget_info(|| WidgetInfo::labeled(Role::Heading, true, brand::NAME));
                brand::show(ui, slot, palette, self.opening.as_ref());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = lang.pick("Innstillinger", "Settings");
                    if icon_button(ui, palette, &icon::SETTINGS, label) {
                        choice = Some(Choice::Settings);
                    }
                });
            });

            if let Some(card) = &unfinished {
                motion::cascade(ui, |ui| {
                    ui.label(theme::label(
                        lang.pick("Fortsett der du slapp", "Continue where you left off"),
                        palette.ink_soft,
                    ));
                });
                if resume_button(ui, card) {
                    choice = Some(Choice::Resume);
                }
                ui.add_space(4.0);
            }

            if !recent.is_empty() {
                motion::cascade(ui, |ui| {
                    ui.label(theme::label(
                        lang.pick("Sist spilt", "Recently played"),
                        palette.ink_soft,
                    ));
                });
                egui::ScrollArea::horizontal()
                    .id_salt("recent")
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for (theme, title, mode, clue, pack, board) in &recent {
                                let palette = theme.palette(ui.ctx());
                                let mode_text = played_as(*theme, *mode, *clue, lang);
                                if recent_button(ui, &palette, title, &mode_text) {
                                    choice = Some(Choice::Play(*pack, *board, *mode, *clue));
                                }
                            }
                        });
                    });
            }

            for (title, tiles) in &sections {
                if tiles.is_empty() {
                    continue;
                }
                ui.add_space(8.0);
                motion::cascade(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(*title).size(17.0));
                        let count = format!("{} {}", tiles.len(), lang.pick("temaer", "themes"));
                        ui.label(egui::RichText::new(count).small().color(palette.ink_soft));
                    });
                });
                if let Some(theme) = tile_grid(ui, lang, tiles) {
                    opened = Some(theme);
                }
            }
        });

        // Et tema med ett brett trenger ingen egen side. Det åpner arket.
        match opened {
            Some(Theme::Route) => choice = Some(Choice::Open(Theme::Route)),
            Some(theme) if self.boards(theme).len() == 1 => self.sheet = Some(theme),
            Some(theme) => choice = Some(Choice::Open(theme)),
            None => {}
        }
        if let Some(theme) = self.sheet
            && let Some(start) = self.sheet_ui(ui.ctx(), theme)
        {
            choice = Some(start);
        }
        choice
    }

    /// Kortet for den halvferdige runden, hvis det er en og appen fortsatt har
    /// kartet til den.
    fn unfinished_card(&self, ctx: &egui::Context) -> Option<Unfinished> {
        let lang = self.settings.lang;
        let round = self.settings.unfinished.as_ref()?;
        let pack = &self.packs[round.pack(self.packs.iter().map(Arc::as_ref))?];
        let (mode, clue) = (round.session.mode, round.session.clue);
        let theme = match round.route {
            // Brettet finnes ikke før ruten er lagt.
            Some(_) => Theme::Route,
            None => Theme::played(pack, &pack.boards[round.board(pack)?], clue)?,
        };
        let done = round.session.outcomes.len();
        let total = round.session.questions.len();
        Some(Unfinished {
            palette: theme.palette(ctx),
            title: lang.name(&round.name).to_string(),
            note: format!(
                "{} · {done} {} {total}",
                played_as(theme, mode, clue, lang),
                lang.pick("av", "of")
            ),
            part: done as f32 / total.max(1) as f32,
        })
    }

    /// Arket nederst på forsiden for et tema med ett brett: modus, antall
    /// spørsmål og start.
    fn sheet_ui(&mut self, ctx: &egui::Context, theme: Theme) -> Option<Choice> {
        let Some(&(pack, board)) = self.boards(theme).first() else {
            self.sheet = None;
            return None;
        };
        let lang = self.settings.lang;
        let palette = theme.palette(ctx);
        let note = self.tile(theme, lang).map(|tile| tile.note);
        let width = ctx.content_rect().width().min(592.0);
        let id = egui::Id::unique("sheet");
        let area = egui::Modal::default_area(id).anchor(Align2::CENTER_BOTTOM, vec2(0.0, 0.0));
        let frame = egui::Frame::NONE
            .fill(palette.card)
            .stroke(Stroke::new(1.0, palette.card_line))
            .corner_radius(egui::CornerRadius {
                nw: 14,
                ne: 14,
                sw: 0,
                se: 0,
            })
            .inner_margin(16);
        let mut close = false;
        let mut start = false;
        let modal = egui::Modal::new(id)
            .area(area)
            .frame(frame)
            .backdrop_color(Color32::from_black_alpha(128))
            .show(ctx, |ui| {
                ui.set_width(width - 32.0);
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
                    theme
                        .icon()
                        .paint(ui.painter(), rect, palette.ink, palette.accent);
                    ui.label(egui::RichText::new(theme.title(lang)).size(18.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        close = chip(ui, &palette, false, lang.pick("Lukk", "Close"));
                        count_button(ui, &palette, lang, &mut self.settings.count);
                    });
                });
                if let Some(note) = &note {
                    ui.label(egui::RichText::new(note).small().color(palette.ink_soft));
                }
                if let Some(mode) = tabs(ui, &palette, lang, self.modes(theme), self.mode(theme)) {
                    self.settings.mode = mode;
                }
                self.mode_options(ui, &palette, theme);
                let size = vec2(ui.available_width(), theme::TOUCH + 4.0);
                let label =
                    egui::RichText::new(lang.pick("START", "START")).color(palette.on_accent);
                let button = egui::Button::new(label).fill(palette.accent).min_size(size);
                start = ui.add(button).clicked();
                ui.add_space(4.0);
            });
        if close || modal.should_close() {
            self.sheet = None;
        }
        if start {
            self.sheet = None;
            return Some(Choice::Play(pack, board, self.mode(theme), theme.clue()));
        }
        None
    }

    /// Forklaringen til modusen som er valgt i temaet, og valget som bare
    /// gjelder den.
    fn mode_options(&mut self, ui: &mut egui::Ui, palette: &Palette, theme: Theme) {
        let lang = self.settings.lang;
        let mode = self.mode(theme);
        // Satt når temaet spør med flagg eller våpen.
        let emblem = self.clue_kind(theme);
        let events = theme == Theme::Events;
        let hint = match (emblem, mode, self.settings.typing) {
            (_, Mode::Find, _) if events => lang.pick(
                "Du får et spørsmål og trykker der det skjedde.",
                "You get a question and tap where it happened.",
            ),
            (_, Mode::Name, _) if events => lang.pick(
                "Du får et sted og velger hva som skjedde der.",
                "You get a place and pick what happened there.",
            ),
            (_, Mode::Pin, _) if events => lang.pick(
                "Du får et spørsmål og setter en nål så nær du kan. Stedene vises ikke, og avstanden gir poengene.",
                "You get a question and place a pin as close as you can. The places are hidden, and the distance gives the points.",
            ),
            (_, Mode::Journey, _) if theme == Theme::Route => lang.pick(
                "Du kjører langs ruten og skal si hvilken kommune eller hvilket sted som kommer etter, før du er der.",
                "You drive along the route and name the next municipality or place before you get there.",
            ),
            (_, Mode::Journey, _) => lang.pick(
                "Du tar toget langs en bane og skal si hvilken stasjon som kommer etter, før toget er der.",
                "You ride a train along a line and name the next station before the train gets there.",
            ),
            (_, Mode::Pin, _) => lang.pick(
                "Du får et navn og setter en nål så nær du kan. Stedene vises ikke, og avstanden gir poengene.",
                "You get a name and place a pin as close as you can. The places are hidden, and the distance gives the points.",
            ),
            (None, Mode::Find, _) => lang.pick(
                "Du får et navn og trykker på kartet.",
                "You get a name and tap the map.",
            ),
            (None, Mode::Name, false) => lang.pick(
                "Du får et sted og velger navnet.",
                "You get a place and pick its name.",
            ),
            (None, Mode::Name, true) => lang.pick(
                "Du får et sted og skriver navnet.",
                "You get a place and type its name.",
            ),
            (Some(Kind::Flag), Mode::Find, _) => lang.pick(
                "Du får et flagg og trykker på kartet.",
                "You get a flag and tap the map.",
            ),
            (Some(Kind::Flag), Mode::Name, false) => lang.pick(
                "Du får et flagg og velger navnet.",
                "You get a flag and pick the name.",
            ),
            (Some(Kind::Flag), Mode::Name, true) => lang.pick(
                "Du får et flagg og skriver navnet.",
                "You get a flag and type the name.",
            ),
            (Some(Kind::Arms), Mode::Find, _) => lang.pick(
                "Du får et våpen og trykker på kartet.",
                "You get a coat of arms and tap the map.",
            ),
            (Some(Kind::Arms), Mode::Name, false) => lang.pick(
                "Du får et våpen og velger navnet.",
                "You get a coat of arms and pick the name.",
            ),
            (Some(Kind::Arms), Mode::Name, true) => lang.pick(
                "Du får et våpen og skriver navnet.",
                "You get a coat of arms and type the name.",
            ),
        };
        ui.label(egui::RichText::new(hint).small().color(palette.ink_soft));
        // En hendelse har ikke et navn å skrive.
        if matches!(mode, Mode::Name | Mode::Journey) && !events {
            theme::card(palette).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let name = lang.pick("Skriv svaret selv", "Type the answer");
                switch(ui, palette, name, &mut self.settings.typing, &[]);
                // På en mobil på toget eller i bilen kan reisen være den
                // virkelige.
                if mode == Mode::Journey && self.device.offered {
                    let name = lang.pick("Bruk posisjonen min", "Use my location");
                    switch(ui, palette, name, &mut self.settings.live, &[]);
                }
            });
            if mode == Mode::Journey && self.device.offered && self.settings.live {
                let hint = lang.pick(
                    "Reisen følger deg der du er, og du gjetter neste stopp før du kommer dit.",
                    "The journey follows you where you are, and you guess the next stop before you get there.",
                );
                ui.label(egui::RichText::new(hint).small().color(palette.ink_soft));
            }
        }
    }

    /// Siden for ett tema: modus og antall øverst, og brettene under.
    pub(crate) fn theme_page(&mut self, ui: &mut egui::Ui, theme: Theme) -> Option<Choice> {
        let lang = self.settings.lang;
        let palette = theme.palette(ui.ctx());
        let mut choice = None;
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            choice = Some(Choice::Back);
        }

        // Hodet og fanene ruller ikke, så modusen alltid kan byttes.
        let mut column = Column::new(ui, &palette, ("theme", theme));
        column.head(ui, |ui| {
            let count = Some(&mut self.settings.count);
            if head(
                ui,
                &palette,
                lang,
                Some(theme.icon()),
                theme.title(lang),
                count,
            ) {
                choice = Some(Choice::Back);
            }
            if let Some(mode) = tabs(ui, &palette, lang, self.modes(theme), self.mode(theme)) {
                self.settings.mode = mode;
            }
        });
        column.scroll(ui, |ui| {
            self.mode_options(ui, &palette, theme);
            if theme == Theme::Route {
                self.route_panel(ui, lang, &palette);
            }
            let rows = self.rows(theme);
            let mut group: Option<&String> = None;
            ui.spacing_mut().item_spacing.y = 6.0;
            for row in &rows {
                if row.group.as_ref() != group {
                    group = row.group.as_ref();
                    if let Some(title) = group {
                        let count = rows.iter().filter(|other| other.group == row.group).count();
                        ui.add_space(8.0);
                        motion::cascade(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(title).size(15.0));
                                let count = format!("{count} {}", lang.pick("brett", "boards"));
                                let count = egui::RichText::new(count).small();
                                ui.label(count.color(palette.ink_soft));
                            });
                        });
                    }
                }
                if board_row(ui, &palette, &row.title, &row.note, row.best.as_deref()) {
                    let mode = self.mode(theme);
                    choice = Some(Choice::Play(row.pack, row.board, mode, theme.clue()));
                }
            }
        });
        choice
    }
}

fn mode_name(mode: Mode, lang: Lang) -> &'static str {
    match mode {
        Mode::Find => lang.pick("Finn", "Find"),
        Mode::Name => lang.pick("Navngi", "Name"),
        Mode::Pin => lang.pick("Plasser", "Place"),
        Mode::Journey => lang.pick("Reise", "Journey"),
    }
}

/// Tekst på én linje, klar til å tegnes.
fn text(ui: &egui::Ui, text: &str, size: f32, color: Color32) -> Arc<egui::Galley> {
    ui.painter()
        .layout_no_wrap(text.to_owned(), FontId::proportional(size), color)
}

/// Flaten bak noe som kan trykkes: kortfarge, og aksentfarget ramme når
/// pekeren er over eller det har fokus. Gir maleren og plassen innholdet
/// skal tegnes med, for et kort på en side som er på vei fram står litt
/// under plassen sin.
fn surface(
    ui: &egui::Ui,
    palette: &Palette,
    rect: Rect,
    response: &egui::Response,
) -> (egui::Painter, Rect) {
    let (painter, rect) = motion::card(ui, rect);
    let hot = crate::hot(ui, response);
    let fill = if hot { palette.hover } else { palette.card };
    let line = if hot {
        palette.accent
    } else {
        palette.card_line
    };
    painter.rect(
        rect,
        theme::CARD_RADIUS,
        fill,
        Stroke::new(1.0, line),
        StrokeKind::Inside,
    );
    (painter, rect)
}

/// En knapp med bare et ikon. Skjermlesere får `label`.
pub(crate) fn icon_button(ui: &mut egui::Ui, palette: &Palette, icon: &Icon, label: &str) -> bool {
    let size = vec2(theme::TOUCH, theme::TOUCH);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    if crate::hot(ui, &response) {
        ui.painter()
            .rect_filled(rect, theme::BUTTON_RADIUS, palette.hover);
    }
    icon.paint(ui.painter(), rect.shrink(10.0), palette.ink, palette.ink);
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// Knappen som viser antall spørsmål. Et trykk går til neste valg. Bredden
/// er fast, så ingenting flytter seg når tallet skifter.
fn count_button(ui: &mut egui::Ui, palette: &Palette, lang: Lang, count: &mut usize) {
    let (rect, response) = ui.allocate_exact_size(vec2(56.0, 36.0), Sense::click());
    if response.clicked() {
        *count = match *count {
            10 => 20,
            20 => 0,
            _ => 10,
        };
    }
    let label = match *count {
        0 => lang.pick("Alle", "All").to_string(),
        count => count.to_string(),
    };
    let name = lang.pick("Antall spørsmål", "Number of questions");
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{name}: {label}")));
    let hot = crate::hot(ui, &response);
    let fill = if hot {
        palette.hover
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect(
        rect,
        theme::BUTTON_RADIUS,
        fill,
        Stroke::new(1.0, palette.button_line),
        StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(14.0),
        palette.ink,
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand);
}

/// Hodet på en underside: tilbake til venstre, ikon og tittel midt på, og
/// antall spørsmål til høyre. Gir `true` når spilleren vil tilbake.
///
/// Sidefeltene er like brede, så tittelen står midt på siden.
pub(crate) fn head(
    ui: &mut egui::Ui,
    palette: &Palette,
    lang: Lang,
    icon: Option<&Icon>,
    title: &str,
    count: Option<&mut usize>,
) -> bool {
    const SIDE: f32 = 56.0;
    const MARK: f32 = 34.0;
    let mut back = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        back = icon_button(ui, palette, &icon::BACK, lang.pick("Tilbake", "Back"));
        ui.add_space(SIDE - theme::TOUCH);
        let middle = vec2((ui.available_width() - SIDE).max(0.0), theme::TOUCH);
        let (rect, _) = ui.allocate_exact_size(middle, Sense::hover());
        let title = text(ui, title, 20.0, palette.ink);
        let mark = if icon.is_some() { MARK + 10.0 } else { 0.0 };
        let left = rect.center().x - (mark + title.size().x) / 2.0;
        if let Some(icon) = icon {
            let place =
                Rect::from_min_size(pos2(left, rect.center().y - MARK / 2.0), vec2(MARK, MARK));
            icon.paint(ui.painter(), place, palette.ink, palette.accent);
        }
        let top = rect.center().y - title.size().y / 2.0;
        ui.painter()
            .galley(pos2(left + mark, top), title, palette.ink);
        if let Some(count) = count {
            count_button(ui, palette, lang, count);
        }
    });
    back
}

/// Fanene for modus. Den valgte har en strek i aksentfargen under. Gir
/// modusen spilleren trykket på.
fn tabs(
    ui: &mut egui::Ui,
    palette: &Palette,
    lang: Lang,
    modes: &[Mode],
    current: Mode,
) -> Option<Mode> {
    let mut picked = None;
    let size = vec2(ui.available_width(), theme::TOUCH);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(1.0, palette.card_line),
    );
    let tab_width = rect.width() / modes.len().max(1) as f32;
    for (index, &value) in modes.iter().enumerate() {
        let label = mode_name(value, lang);
        let corner = pos2(rect.left() + tab_width * index as f32, rect.top());
        let tab = Rect::from_min_size(corner, vec2(tab_width, rect.height()));
        let response = ui.interact(tab, ui.scope_id().with(("tab", index)), Sense::click());
        if response.clicked() {
            picked = Some(value);
        }
        let selected = current == value;
        response.widget_info(|| WidgetInfo::selected(Role::Tab, true, selected, label));
        let color = if selected || crate::hot(ui, &response) {
            palette.ink
        } else {
            palette.ink_soft
        };
        ui.painter().text(
            tab.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(16.0),
            color,
        );
        if selected {
            let line = Rect::from_min_max(pos2(tab.left(), tab.bottom() - 3.0), tab.max);
            ui.painter().rect_filled(line, 0.0, palette.accent);
        }
        response.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    picked
}

/// Ett brett på en temaside. Et trykk starter brettet i den valgte modusen.
fn board_row(
    ui: &mut egui::Ui,
    palette: &Palette,
    title: &str,
    note: &str,
    best: Option<&str>,
) -> bool {
    let size = vec2(ui.available_width(), 52.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, title));
    if ui.is_rect_visible(rect) {
        let (painter, rect) = surface(ui, palette, rect, &response);
        let painter = painter.with_clip_rect(rect.shrink(1.0).intersect(ui.clip_rect()));
        let title = text(ui, title, 14.0, palette.ink);
        let note = match best {
            Some(_) => format!("{note} · "),
            None => note.to_string(),
        };
        let note = text(ui, &note, 11.5, palette.ink_soft);
        let left = rect.left() + 12.0;
        let top = rect.center().y - (title.size().y + 2.0 + note.size().y) / 2.0;
        let below = top + title.size().y + 2.0;
        let after = left + note.size().x;
        painter.galley(pos2(left, top), title, palette.ink);
        painter.galley(pos2(left, below), note, palette.ink_soft);
        if let Some(best) = best {
            let best = text(ui, best, 11.5, palette.good);
            painter.galley(pos2(after, below), best, palette.good);
        }
        painter.text(
            pos2(rect.right() - 14.0, rect.center().y),
            Align2::RIGHT_CENTER,
            "›",
            FontId::proportional(18.0),
            palette.ink_soft,
        );
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// Modusen et brett ble spilt i. «Europa» sier ikke om det er land eller
/// flagg, så med et bilde som spørsmål står temaet foran.
fn played_as(theme: Theme, mode: Mode, clue: Clue, lang: Lang) -> String {
    match clue {
        Clue::Map => mode_name(mode, lang).to_string(),
        Clue::Emblem => format!("{} · {}", theme.title(lang), mode_name(mode, lang)),
    }
}

/// Den halvferdige runden i full bredde, med en strek langs bunnen som viser
/// hvor langt den er kommet.
fn resume_button(ui: &mut egui::Ui, card: &Unfinished) -> bool {
    let palette = &card.palette;
    let size = vec2(ui.available_width(), 60.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| {
        WidgetInfo::labeled(Role::Button, true, format!("{}, {}", card.title, card.note))
    });
    if ui.is_rect_visible(rect) {
        let (painter, rect) = surface(ui, palette, rect, &response);
        let inner = painter.with_clip_rect(rect.shrink(1.0).intersect(ui.clip_rect()));
        let title = text(ui, &card.title, 16.0, palette.ink);
        let note = text(ui, &card.note, 11.5, palette.ink_soft);
        let left = rect.left() + 15.0;
        let top = rect.center().y - 2.0 - (title.size().y + 2.0 + note.size().y) / 2.0;
        let below = top + title.size().y + 2.0;
        inner.galley(pos2(left, top), title, palette.ink);
        inner.galley(pos2(left, below), note, palette.ink_soft);
        // Streken følger kortets runde hjørner.
        let bar = rect.with_min_y(rect.bottom() - 4.0);
        for (part, color) in [(1.0, palette.card_line), (card.part, palette.accent)] {
            let filled = bar.with_max_x(egui::lerp(bar.x_range(), part));
            let clip = painter.with_clip_rect(filled.intersect(ui.clip_rect()));
            clip.rect_filled(rect, theme::CARD_RADIUS, color);
        }
        painter.text(
            pos2(rect.right() - 14.0, rect.center().y - 2.0),
            Align2::RIGHT_CENTER,
            "›",
            FontId::proportional(22.0),
            palette.accent,
        );
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// Et brett fra sist, med temaets farge langs venstre kant.
fn recent_button(ui: &mut egui::Ui, palette: &Palette, title: &str, mode: &str) -> bool {
    let title_text = text(ui, title, 14.0, palette.ink);
    let mode_text = text(ui, mode, 11.5, palette.ink_soft);
    let width = title_text.size().x.max(mode_text.size().x) + 27.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, 48.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{title}, {mode}")));
    if ui.is_rect_visible(rect) {
        let (painter, rect) = surface(ui, palette, rect, &response);
        // Stripen følger kortets runde hjørner.
        let edge = rect.with_max_x(rect.left() + 3.0);
        let stripe = painter.with_clip_rect(edge.intersect(ui.clip_rect()));
        stripe.rect_filled(rect, theme::CARD_RADIUS, palette.accent);
        let left = rect.left() + 15.0;
        let top = rect.center().y - (title_text.size().y + 2.0 + mode_text.size().y) / 2.0;
        let below = top + title_text.size().y + 2.0;
        painter.galley(pos2(left, top), title_text, palette.ink);
        painter.galley(pos2(left, below), mode_text, palette.ink_soft);
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// Flisene i en seksjon, i to kolonner på smale skjermer og tre på brede.
/// Gir temaet spilleren trykket på.
fn tile_grid(ui: &mut egui::Ui, lang: Lang, tiles: &[Tile]) -> Option<Theme> {
    const GAP: f32 = 10.0;
    let width = ui.available_width();
    let columns = if width >= 480.0 { 3 } else { 2 };
    let tile_width = (width - GAP * (columns - 1) as f32) / columns as f32;
    let mut opened = None;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        for row in tiles.chunks(columns) {
            ui.horizontal(|ui| {
                for tile in row {
                    // Når veien står alene på siste rad, får den hele
                    // bredden og en bredere tegning.
                    let wide = row.len() == 1 && tile.theme == Theme::Route;
                    let size = if wide {
                        vec2(width, 116.0)
                    } else {
                        vec2(tile_width, 132.0)
                    };
                    if tile_button(ui, lang, tile, size, wide) {
                        opened = Some(tile.theme);
                    }
                }
            });
        }
    });
    opened
}

/// Én flis: ikon, navn og en linje under, midtstilt.
fn tile_button(ui: &mut egui::Ui, lang: Lang, tile: &Tile, size: egui::Vec2, wide: bool) -> bool {
    const ICON: f32 = 56.0;
    const GAP: f32 = 6.0;
    let palette = tile.theme.palette(ui.ctx());
    let name = tile.theme.title(lang);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response
        .widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{name}, {}", tile.note)));
    if ui.is_rect_visible(rect) {
        let (painter, rect) = surface(ui, &palette, rect, &response);
        let painter = &painter;
        let title = text(ui, name, 16.0, palette.ink);
        let note = text(ui, &tile.note, 11.5, palette.ink_soft);
        let center = rect.center();
        if wide {
            let drawing = &icon::ROUTE_WIDE;
            let width = (rect.width() - 24.0).min(420.0);
            let height = width * drawing.size[1] / drawing.size[0];
            let top = center.y - (height + GAP + title.size().y) / 2.0;
            let place = Rect::from_min_size(pos2(center.x - width / 2.0, top), vec2(width, height));
            drawing.paint(painter, place, palette.ink, palette.accent);
            // Navnet og linjen står ved siden av hverandre på samme grunnlinje.
            let left = center.x - (title.size().x + 10.0 + note.size().x) / 2.0;
            let line = top + height + GAP;
            let drop = (title.size().y - note.size().y) * 0.75;
            let beside = left + title.size().x + 10.0;
            painter.galley(pos2(left, line), title, palette.ink);
            painter.galley(pos2(beside, line + drop), note, palette.ink_soft);
        } else {
            let height = ICON + GAP + title.size().y + GAP + note.size().y;
            let top = center.y - height / 2.0;
            let place = Rect::from_min_size(pos2(center.x - ICON / 2.0, top), vec2(ICON, ICON));
            tile.theme
                .icon()
                .paint(painter, place, palette.ink, palette.accent);
            let line = top + ICON + GAP;
            let below = line + title.size().y + GAP;
            let (title_left, note_left) = (
                center.x - title.size().x / 2.0,
                center.x - note.size().x / 2.0,
            );
            painter.galley(pos2(title_left, line), title, palette.ink);
            painter.galley(pos2(note_left, below), note, palette.ink_soft);
        }
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Et brett uten tema vises ikke på forsiden, så alle brettene som
    /// følger med appen må ha ett.
    #[test]
    fn every_shipped_board_has_a_theme() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/packs");
        let mut seen = Vec::new();
        for entry in std::fs::read_dir(folder).unwrap() {
            let bytes = std::fs::read(entry.unwrap().path()).unwrap();
            let pack = Pack::decode(&bytes).unwrap();
            for board in &pack.boards {
                let theme = Theme::of(&pack, board);
                assert!(theme.is_some(), "{} har ikke noe tema", board.id);
                seen.extend(theme);
            }
        }
        for theme in Theme::NORWAY.iter().chain(&Theme::WORLD) {
            // Veibrettene lages i appen og står ikke i pakkene.
            // Temaene med flagg og våpen låner brettene til et annet tema.
            let theme = &theme.base().unwrap_or(*theme);
            assert!(
                *theme == Theme::Route || seen.contains(theme),
                "{theme:?} mangler brett"
            );
        }
    }

    /// Spørsmålet og fortellingen er det et hendelsesbrett spiller på, så
    /// alle hendelsene må ha dem.
    #[test]
    fn every_shipped_event_has_a_story() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/packs/norge-2026.kartpack"
        );
        let pack = Pack::decode(&std::fs::read(path).unwrap()).unwrap();
        let mut boards = 0;
        for board in &pack.boards {
            if Theme::of(&pack, board) != Some(Theme::Events) {
                continue;
            }
            boards += 1;
            assert!(board.features.len() >= 15, "{} er for lite", board.id);
            for &feature in &board.features {
                let feature = &pack.levels[board.level as usize].features[feature as usize];
                let story = feature.facts.story.as_ref();
                assert!(story.is_some(), "{} mangler fortelling", feature.code);
            }
        }
        assert_eq!(boards, 3);
    }

    /// Brettet med delstatene spør om de 50. Washington D.C. tegnes, men er
    /// ikke en delstat. Navnene godtas på begge språk.
    #[test]
    fn the_states_board_asks_about_the_fifty_states() {
        use kart_core::names::{Match, matches};

        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/packs/usa-2026.kartpack"
        );
        let pack = Pack::decode(&std::fs::read(path).unwrap()).unwrap();
        let [board] = &pack.boards[..] else {
            panic!("ventet ett brett, fant {}", pack.boards.len());
        };
        assert_eq!(Theme::of(&pack, board), Some(Theme::States));
        let states = &pack.levels[board.level as usize].features;
        let asked: Vec<&str> = board
            .features
            .iter()
            .map(|&feature| states[feature as usize].code.as_str())
            .collect();
        assert_eq!(asked.len(), 50);
        assert!(!asked.contains(&"US-DC"));
        assert!(states.iter().any(|state| state.code == "US-DC"));

        let names = |code: &str| &states.iter().find(|s| s.code == code).unwrap().names;
        assert_eq!(names("US-ND").nb, "Nord-Dakota");
        assert_eq!(names("US-ND").en, "North Dakota");
        for (code, answer) in [
            ("US-ND", "north dakota"),
            ("US-SC", "Sør Carolina"),
            ("US-WV", "Vest-Virginia"),
            ("US-CA", "Kalifornia"),
        ] {
            assert_eq!(matches(answer, names(code), true), Match::Exact, "{answer}");
        }
    }

    /// En severdighet spørres etter med navnet, og har en tekst og en kilde
    /// å vise etter svaret.
    #[test]
    fn every_shipped_landmark_has_a_story_without_a_question() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/packs/norge-2026.kartpack"
        );
        let pack = Pack::decode(&std::fs::read(path).unwrap()).unwrap();
        let mut boards = 0;
        for board in &pack.boards {
            if Theme::of(&pack, board) != Some(Theme::Landmarks) {
                continue;
            }
            boards += 1;
            assert!(board.features.len() >= 15, "{} er for lite", board.id);
            for &feature in &board.features {
                let feature = &pack.levels[board.level as usize].features[feature as usize];
                let story = feature.facts.story.as_ref();
                assert!(story.is_some(), "{} mangler fortelling", feature.code);
                assert!(!story.unwrap().asks(), "{} har et spørsmål", feature.code);
            }
        }
        assert_eq!(boards, 3);
    }
}
