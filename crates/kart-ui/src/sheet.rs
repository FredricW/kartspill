//! Arket der spilleren velger hvordan et brett skal spilles. Innstillingene
//! står øverst, og under dem ett kort per modus brettet kan spilles i. Et
//! trykk på et kort starter runden.

use std::sync::Arc;

use egui::{
    Align2, Color32, CornerRadius, Frame, Margin, Rect, Role, Sense, Stroke, StrokeKind,
    WidgetInfo, pos2, vec2,
};
use kart_core::emblem::Kind;
use kart_core::game::{Clue, Mode};
use kart_core::journey::Journey;
use kart_core::pack::{Pack, Section};

use crate::home::{Theme, surface, text};
use crate::icon::{self, Icon};
use crate::motion::{self, Entrance, Slide};
use crate::text::Lang;
use crate::theme::{self, Palette};
use crate::{App, Choice, Round, TextFields, chip, has_places, toggle};

/// En måte å spille et brett på, slik spilleren velger den. «Underveis» er
/// [`Mode::Journey`] med den virkelige posisjonen i stedet for en klokke.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Way {
    Find,
    Name,
    Pin,
    Journey,
    Live,
}

impl Way {
    pub fn of(mode: Mode, live: bool) -> Self {
        match mode {
            Mode::Find => Self::Find,
            Mode::Name => Self::Name,
            Mode::Pin => Self::Pin,
            Mode::Journey if live => Self::Live,
            Mode::Journey => Self::Journey,
        }
    }

    pub fn mode(self) -> Mode {
        match self {
            Self::Find => Mode::Find,
            Self::Name => Mode::Name,
            Self::Pin => Mode::Pin,
            Self::Journey | Self::Live => Mode::Journey,
        }
    }

    pub fn name(self, lang: Lang) -> &'static str {
        match self {
            Self::Find => lang.pick("Finn", "Find"),
            Self::Name => lang.pick("Navngi", "Name"),
            Self::Pin => lang.pick("Plasser", "Place"),
            Self::Journey => lang.pick("Reise", "Journey"),
            Self::Live => lang.pick("Underveis", "On the way"),
        }
    }

    fn icon(self) -> &'static Icon {
        match self {
            Self::Find => &icon::FIND,
            Self::Name => &icon::NAME,
            Self::Pin => &icon::PIN,
            Self::Journey => &icon::JOURNEY,
            Self::Live => &icon::LIVE,
        }
    }

    /// Om spilleren svarer med et navn, og kan skrive det selv.
    fn names(self) -> bool {
        matches!(self, Self::Name | Self::Journey | Self::Live)
    }

    /// Hvor vanskelig modusen er sammenlignet med de andre. Den sier ikke
    /// noe om brettet. Å huske navnet selv er vanskeligere enn å kjenne det
    /// igjen blant fire.
    fn level(self, typing: bool) -> Level {
        match self {
            Self::Pin => Level::Hard,
            way if way.names() && typing => Level::Hard,
            Self::Name => Level::Easy,
            Self::Find | Self::Journey | Self::Live => Level::Medium,
        }
    }
}

/// Vanskelighetsgraden til en modus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Level {
    Easy = 1,
    Medium,
    Hard,
}

impl Level {
    fn name(self, lang: Lang) -> &'static str {
        match self {
            Self::Easy => lang.pick("Lett", "Easy"),
            Self::Medium => lang.pick("Middels", "Medium"),
            Self::Hard => lang.pick("Vanskelig", "Hard"),
        }
    }
}

/// Brettet arket er åpent for.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sheet {
    theme: Theme,
    pack: usize,
    board: usize,
    pub slide: Slide,
}

impl Sheet {
    pub fn new(theme: Theme, pack: usize, board: usize) -> Self {
        Self {
            theme,
            pack,
            board,
            slide: Slide::default(),
        }
    }
}

/// Modusene et brett kan spilles i, i rekkefølgen arket viser dem. `offered`
/// sier om enheten kan gi posisjonen sin.
///
/// Veien handler om reisen, så der står den først.
pub(crate) fn ways(pack: &Pack, board: usize, clue: Clue, offered: bool) -> Vec<Way> {
    let mut ways = vec![Way::Find, Way::Name];
    if clue == Clue::Map && has_places(pack, board) {
        ways.push(Way::Pin);
    }
    if clue == Clue::Map && Journey::possible(pack, board) {
        let first = match pack.boards[board].section {
            Section::Route => 0,
            _ => ways.len(),
        };
        ways.insert(first, Way::Journey);
        if offered {
            ways.insert(first + 1, Way::Live);
        }
    }
    ways
}

/// Brettene for ruten i en pakke.
fn route_boards(pack: &Pack) -> Vec<usize> {
    let boards = pack.boards.iter().enumerate();
    boards
        .filter(|(_, board)| board.section == Section::Route)
        .map(|(index, _)| index)
        .collect()
}

/// Brettet for ruten arket åpnes med: stedene når ruten har nok av dem, og
/// ellers kommunene.
pub(crate) fn route_board(pack: &Pack) -> Option<usize> {
    let boards = route_boards(pack);
    let places = boards.iter().find(|&&board| has_places(pack, board));
    places.or(boards.first()).copied()
}

/// Én forekomst på brettet, som i «Du får et fylke».
fn thing(theme: Theme, pack: &Pack, board: usize, lang: Lang) -> &'static str {
    let lines = pack.levels[pack.boards[board].level as usize].lines;
    match theme {
        Theme::Stations if lines => lang.pick("en bane", "a line"),
        Theme::Stations => lang.pick("en stasjon", "a station"),
        Theme::Power => lang.pick("et kraftverk", "a power plant"),
        Theme::Route if !has_places(pack, board) => lang.pick("en kommune", "a municipality"),
        Theme::Counties => lang.pick("et fylke", "a county"),
        Theme::Municipalities => lang.pick("en kommune", "a municipality"),
        Theme::Districts if crate::home::own_areas(&pack.boards[board]) => {
            lang.pick("et område", "an area")
        }
        Theme::Districts => lang.pick("en bydel", "a district"),
        Theme::Countries => lang.pick("et land", "a country"),
        Theme::States => lang.pick("en delstat", "a state"),
        _ => lang.pick("et sted", "a place"),
    }
}

/// Hva spilleren gjør i en modus på brettet. `emblem` er satt når temaet
/// spør med flagg eller våpen.
fn hint(
    way: Way,
    sheet: Sheet,
    pack: &Pack,
    emblem: Option<Kind>,
    typing: bool,
    lang: Lang,
) -> String {
    let theme = sheet.theme;
    let route = theme == Theme::Route;
    let places = has_places(pack, sheet.board);
    let fixed = match way {
        Way::Find if theme == Theme::Events => lang.pick(
            "Du får et spørsmål og trykker der det skjedde.",
            "You get a question and tap where it happened.",
        ),
        Way::Name if theme == Theme::Events => lang.pick(
            "Du får et sted og velger hva som skjedde der.",
            "You get a place and pick what happened there.",
        ),
        Way::Pin if theme == Theme::Events => lang.pick(
            "Du får et spørsmål og setter en nål så nær du kan.",
            "You get a question and place a pin as close as you can.",
        ),
        Way::Pin => lang.pick(
            "Du setter en nål så nær du kan. Avstanden gir poengene.",
            "You place a pin as close as you can. The distance gives the points.",
        ),
        Way::Journey if route && places => lang.pick(
            "Du kjører ruten og sier hvilket sted som kommer etter.",
            "You drive the route and name the next place.",
        ),
        Way::Journey if route => lang.pick(
            "Du kjører ruten og sier hvilken kommune som kommer etter.",
            "You drive the route and name the next municipality.",
        ),
        Way::Journey => lang.pick(
            "Du tar toget og sier hvilken stasjon som kommer etter.",
            "You ride the train and name the next station.",
        ),
        Way::Live if route && places => lang.pick(
            "Du er på veien nå. Si neste sted før du er der.",
            "You are on the road now. Name the next place before you get there.",
        ),
        Way::Live if route => lang.pick(
            "Du er på veien nå. Si neste kommune før du er der.",
            "You are on the road now. Name the next municipality before you get there.",
        ),
        Way::Live => lang.pick(
            "Du er på toget nå. Si neste stasjon før du er der.",
            "You are on the train now. Name the next station before you get there.",
        ),
        Way::Find => match emblem {
            None => lang.pick(
                "Du får et navn og trykker på kartet.",
                "You get a name and tap the map.",
            ),
            Some(Kind::Flag) => lang.pick(
                "Du får et flagg og trykker på kartet.",
                "You get a flag and tap the map.",
            ),
            Some(Kind::Arms) => lang.pick(
                "Du får et våpen og trykker på kartet.",
                "You get a coat of arms and tap the map.",
            ),
        },
        Way::Name => {
            let given = match emblem {
                None => thing(theme, pack, sheet.board, lang),
                Some(Kind::Flag) => lang.pick("et flagg", "a flag"),
                Some(Kind::Arms) => lang.pick("et våpen", "a coat of arms"),
            };
            let act = match typing {
                true => lang.pick("skriver navnet", "type its name"),
                false => lang.pick("velger navnet", "pick its name"),
            };
            return match lang {
                Lang::Nb => format!("Du får {given} og {act}."),
                Lang::En => format!("You get {given} and {act}."),
            };
        }
    };
    fixed.to_string()
}

impl App {
    /// Åpner arket. En side på vei ut tar ikke imot flere valg.
    pub(crate) fn open(&mut self, sheet: Sheet) {
        if self.leaving.is_none() {
            self.sheet = Some(sheet);
        }
    }

    /// Arket nederst på skjermen, hvis det er åpent. Gir runden spilleren
    /// startet.
    pub(crate) fn sheet_ui(&mut self, ctx: &egui::Context) -> Option<Choice> {
        let id = egui::Id::unique("sheet");
        // Høyden er ukjent det første bildet, og da står arket stille.
        let height = ctx
            .memory(|memory| memory.area_rect(id))
            .map(|r| r.height());
        let sheet = self.sheet.as_mut()?;
        let fresh = sheet.slide.fresh();
        if height.is_some() {
            sheet.slide.advance(motion::dt(ctx));
        }
        if sheet.slide.gone() {
            self.sheet = None;
            ctx.request_repaint();
            return None;
        }
        if sheet.slide.moving() {
            ctx.request_repaint();
        }
        let sheet = *sheet;
        let up = sheet.slide.up();
        let pack = self.packs.get(sheet.pack)?.clone();
        let Some(board) = pack.boards.get(sheet.board) else {
            self.sheet = None;
            return None;
        };
        let lang = self.settings.lang;
        let palette = &sheet.theme.palette(ctx);
        let clue = sheet.theme.clue();
        let emblem = self.clue_kind(sheet.theme);
        let events = sheet.theme == Theme::Events;
        let least = self.least_on(sheet.pack, sheet.board);
        // En hendelse har ikke et navn å skrive.
        let typing = self.settings.typing && !events;
        let ways = ways(&pack, sheet.board, clue, self.device.offered);
        let routes = match sheet.theme {
            Theme::Route => route_boards(&pack),
            _ => Vec::new(),
        };

        let name = lang.name(&board.name);
        let (title, note) = match sheet.theme {
            // «Oslo–Bergen: steder» blir «Oslo–Bergen», for arket velger selv
            // mellom stedene og kommunene.
            Theme::Route => {
                let plan = self.planner.as_ref().and_then(|p| p.plan.as_ref());
                let length = plan.map_or(0.0, |plan| plan.route.meters / 1000.0);
                let note = self.board_note(sheet.theme, sheet.pack, sheet.board);
                (
                    name.split(": ").next().unwrap_or(name),
                    format!("{length:.0} km · {note}"),
                )
            }
            _ => (name, self.board_note(sheet.theme, sheet.pack, sheet.board)),
        };

        let screen = ctx.content_rect();
        let width = screen.width().min(592.0);
        let tallest = (screen.height() - HEADER - 24.0).max(120.0);
        let below = height.unwrap_or(0.0) * (1.0 - up);
        let area = egui::Modal::default_area(id)
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, below))
            // Ellers holdes arket inne på skjermen mens det glir.
            .constrain(false)
            .fade_in(false);
        let frame = Frame::NONE
            .fill(palette.card)
            .stroke(Stroke::new(1.0, palette.card_line))
            .corner_radius(CornerRadius {
                nw: 14,
                ne: 14,
                sw: 0,
                se: 0,
            });
        let mut close = false;
        let mut start = None;
        // Kortene følger arket, og ikke siden under når den svinner hen.
        let page = Entrance::of(ctx);
        // Arket dekker tekstfeltene på siden, så et trykk der skal ikke åpne
        // tastaturet.
        ctx.data_mut(|data| data.insert_temp(egui::Id::NULL, TextFields::default()));
        Entrance::default().publish(ctx);
        let modal = egui::Modal::new(id)
            .area(area)
            .frame(frame)
            .backdrop_color(Color32::from_black_alpha((128.0 * up) as u8))
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 0.0;
                close = header(ui, palette, sheet.theme.icon(), title, &note, lang);
                // Er skjermen for lav til alt, ruller det under hodet.
                let mut scroll = egui::ScrollArea::vertical().id_salt("ways");
                if fresh {
                    // Ellers står det der forrige ark ble rullet.
                    scroll = scroll.vertical_scroll_offset(0.0);
                }
                scroll
                    .max_height(tallest)
                    // Ellers holder det seg til høyden arket hadde sist.
                    .min_scrolled_height(tallest)
                    .show(ui, |ui| {
                        Frame::NONE
                            .fill(palette.band)
                            .inner_margin(Margin::symmetric(16, 4))
                            .show(ui, |ui| {
                                self.options(ui, palette, &pack, &ways, &routes, events);
                            });
                        Frame::NONE.inner_margin(16).show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 8.0;
                            for &way in &ways {
                                let key = crate::best_key(&pack, sheet.board, way, clue, least);
                                let best = self.settings.best.get(&key).map(|(right, total)| {
                                    format!("{} {right}/{total}", lang.pick("Beste", "Best"))
                                });
                                let hint = hint(way, sheet, &pack, emblem, typing, lang);
                                let level = Some(way.level(typing));
                                if way_card(ui, palette, lang, way, &hint, level, best.as_deref()) {
                                    start = Some(way);
                                }
                            }
                            // Kortet blir stående når spilleren bytter fra
                            // steder til kommuner, så arket ikke hopper.
                            if routes.len() > 1 && !ways.contains(&Way::Pin) {
                                let hint = lang.pick(
                                    "Bare når du spør om steder.",
                                    "Only when you ask about places.",
                                );
                                ui.add_enabled_ui(false, |ui| {
                                    way_card(ui, palette, lang, Way::Pin, hint, None, None);
                                });
                            }
                        });
                    });
            });
        page.publish(ctx);
        let close = close || modal.should_close();
        // Et ark på vei ned tar ikke imot flere valg.
        if sheet.slide.leaving() {
            return None;
        }
        if (close || start.is_some())
            && let Some(sheet) = &mut self.sheet
        {
            sheet.slide.leave();
            ctx.request_repaint();
        }
        let way = start?;
        Some(Choice::Play(Round::new(sheet.pack, sheet.board, way, clue)))
    }

    /// Innstillingene som gjelder brettet, én per rad.
    fn options(
        &mut self,
        ui: &mut egui::Ui,
        palette: &Palette,
        pack: &Arc<Pack>,
        ways: &[Way],
        routes: &[usize],
        events: bool,
    ) {
        let lang = self.settings.lang;
        let list = |ways: Vec<Way>| {
            let names: Vec<String> = ways.iter().map(|way| way.name(lang).to_string()).collect();
            crate::list(&names, lang.pick("og", "and"))
        };
        if routes.len() > 1
            && let Some(sheet) = &mut self.sheet
        {
            let mut choices: Vec<(usize, &str)> = routes
                .iter()
                .map(|&board| {
                    let label = match has_places(pack, board) {
                        true => lang.pick("Steder", "Places"),
                        false => lang.pick("Kommuner", "Municipalities"),
                    };
                    (board, label)
                })
                .collect();
            choices.sort_by_key(|(board, _)| !has_places(pack, *board));
            let name = lang.pick("Spør om", "Ask about");
            option(ui, palette, name, "", |ui| {
                segments(ui, palette, name, &mut sheet.board, &choices);
            });
            divider(ui, palette);
        }

        let name = lang.pick("Spørsmål", "Questions");
        // «Underveis» går til enden av strekningen, uansett antall.
        let note = match ways.contains(&Way::Live) {
            true => format!("{} {}", lang.pick("Ikke", "Except"), Way::Live.name(lang)),
            false => String::new(),
        };
        let counts = [(10, "10"), (20, "20"), (0, lang.pick("Alle", "All"))];
        option(ui, palette, name, &note, |ui| {
            segments(ui, palette, name, &mut self.settings.count, &counts);
        });

        if !events {
            divider(ui, palette);
            let name = lang.pick("Skriv svaret selv", "Type the answer");
            let note = list(ways.iter().copied().filter(|way| way.names()).collect());
            let pressed = option(ui, palette, name, &note, |ui| {
                toggle(ui, palette, &mut self.settings.typing, name);
            });
            if pressed {
                self.settings.typing = !self.settings.typing;
            }
        }
    }
}

/// Høyden på hodet til arket.
const HEADER: f32 = 72.0;
/// Høyden på en rad med en innstilling.
const OPTION: f32 = 48.0;

/// Ikonet, navnet på brettet og knappen som lukker. Gir `true` når den er
/// trykket.
fn header(
    ui: &mut egui::Ui,
    palette: &Palette,
    icon: &Icon,
    title: &str,
    note: &str,
    lang: Lang,
) -> bool {
    const MARK: f32 = 40.0;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEADER), Sense::hover());
    let inner = rect.shrink2(vec2(16.0, 0.0));
    let mark = Rect::from_min_size(
        pos2(inner.left(), inner.center().y - MARK / 2.0),
        vec2(MARK, MARK),
    );
    icon.paint(ui.painter(), mark, palette.ink, palette.accent);
    let mut corner = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    let close = chip(&mut corner, palette, false, lang.pick("Lukk", "Close"));
    let left = mark.right() + 12.0;
    let room = (corner.min_rect().left() - 12.0 - left).max(40.0);
    // Et langt navn brytes over to linjer, som «Hvor var du da Brå brakk
    // staven?».
    let size = if text(ui, title, 18.0, palette.ink).size().x > room {
        14.0
    } else {
        18.0
    };
    let title = wrapped(ui, title, size, palette.ink, room);
    let note = text(ui, note, 12.0, palette.ink_soft);
    let top = inner.center().y - (title.size().y + 3.0 + note.size().y) / 2.0;
    let below = top + title.size().y + 3.0;
    ui.painter().galley(pos2(left, top), title, palette.ink);
    ui.painter()
        .galley(pos2(left, below), note, palette.ink_soft);
    close
}

/// Tekst som brytes når den er bredere enn `width`.
fn wrapped(ui: &egui::Ui, text: &str, size: f32, color: Color32, width: f32) -> Arc<egui::Galley> {
    let font = egui::FontId::proportional(size);
    ui.painter().layout(text.to_owned(), font, color, width)
}

/// Én innstilling: navnet til venstre, hva den gjelder under det, og valget
/// til høyre. Gir `true` når spilleren trykket på navnet.
fn option(
    ui: &mut egui::Ui,
    palette: &Palette,
    name: &str,
    note: &str,
    control: impl FnOnce(&mut egui::Ui),
) -> bool {
    let size = vec2(ui.available_width(), OPTION);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let mut right = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(name)
            .max_rect(rect)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    control(&mut right);
    let label = rect.with_max_x(right.min_rect().left() - 8.0);
    let pressed = ui
        .interact(label, ui.scope_id().with(("option", name)), Sense::CLICK)
        .clicked();
    let title = text(ui, name, 14.0, palette.ink);
    let note = (!note.is_empty()).then(|| wrapped(ui, note, 11.5, palette.ink_soft, label.width()));
    let height = title.size().y + note.as_ref().map_or(0.0, |note| 2.0 + note.size().y);
    let top = rect.center().y - height / 2.0;
    let below = top + title.size().y + 2.0;
    ui.painter()
        .galley(pos2(rect.left(), top), title, palette.ink);
    if let Some(note) = note {
        ui.painter()
            .galley(pos2(rect.left(), below), note, palette.ink_soft);
    }
    pressed
}

/// Streken mellom to innstillinger.
fn divider(ui: &mut egui::Ui, palette: &Palette) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, palette.card_line);
}

/// Noen få valg i ett felt. Det valgte er fylt med aksentfargen.
fn segments<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    palette: &Palette,
    name: &str,
    current: &mut T,
    choices: &[(T, &str)],
) {
    const HEIGHT: f32 = 34.0;
    let labels: Vec<_> = choices
        .iter()
        .map(|(_, label)| text(ui, label, 14.0, Color32::PLACEHOLDER))
        .collect();
    let widths: Vec<f32> = labels.iter().map(|text| text.size().x + 26.0).collect();
    let (rect, _) = ui.allocate_exact_size(vec2(widths.iter().sum(), HEIGHT), Sense::hover());
    let radius = theme::BUTTON_RADIUS;
    ui.painter().rect_filled(rect, radius, palette.card);
    let mut left = rect.left();
    let last = choices.len() - 1;
    for (index, ((value, label), (galley, width))) in choices
        .iter()
        .zip(labels.into_iter().zip(widths))
        .enumerate()
    {
        let place = Rect::from_min_size(pos2(left, rect.top()), vec2(width, HEIGHT));
        left += width;
        // Trykkflaten er like høy som raden.
        let target = place.expand2(vec2(0.0, (theme::TOUCH - HEIGHT) / 2.0));
        let id = ui.scope_id().with((name, index));
        let response = ui.interact(target, id, Sense::click());
        if response.clicked() {
            *current = *value;
        }
        let selected = *current == *value;
        response.widget_info(|| {
            WidgetInfo::selected(
                Role::RadioButton,
                true,
                selected,
                format!("{name}: {label}"),
            )
        });
        let hot = crate::hot(ui, &response);
        if selected || hot {
            let end = |edge: bool| if edge { radius } else { 0 };
            let corners = CornerRadius {
                nw: end(index == 0),
                sw: end(index == 0),
                ne: end(index == last),
                se: end(index == last),
            };
            let fill = if selected {
                palette.accent
            } else {
                palette.hover
            };
            ui.painter().rect_filled(place, corners, fill);
        }
        let ink = if selected {
            palette.on_accent
        } else {
            palette.ink
        };
        let at = place.center() - galley.size() / 2.0;
        ui.painter().galley(at, galley, ink);
        response.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    let line = Stroke::new(1.0, palette.button_line);
    ui.painter()
        .rect_stroke(rect, radius, line, StrokeKind::Inside);
}

/// Kortet til en modus. Et trykk starter runden.
fn way_card(
    ui: &mut egui::Ui,
    palette: &Palette,
    lang: Lang,
    way: Way,
    hint: &str,
    level: Option<Level>,
    best: Option<&str>,
) -> bool {
    const ICON: f32 = 52.0;
    const PAD: f32 = 14.0;
    const GAP: f32 = 3.0;
    let width = ui.available_width();
    let left = PAD + ICON + PAD;
    // Pilen står til høyre for forklaringen, og graden over pilen.
    let room = (width - left - PAD - 24.0).max(80.0);
    let name = text(ui, way.name(lang), 17.0, palette.ink);
    let about = wrapped(ui, hint, 12.0, palette.ink_soft, room);
    let best_text = best.map(|best| text(ui, best, 12.0, palette.good));
    let lines = name.size().y
        + GAP
        + about.size().y
        + best_text.as_ref().map_or(0.0, |best| GAP + best.size().y);
    let size = vec2(width, (lines + 20.0).max(76.0));
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| {
        let grade = level.map_or("", |level| level.name(lang));
        let label = format!("{}, {grade}. {hint} {}", way.name(lang), best.unwrap_or(""));
        WidgetInfo::labeled(Role::Button, enabled, label)
    });
    if ui.is_rect_visible(rect) {
        // Kortet er mørkere enn arket, så det skiller seg fra feltet med
        // innstillingene.
        let shade = Palette {
            card: palette.bg,
            ..*palette
        };
        let (painter, rect) = surface(ui, &shade, rect, &response);
        let mark = Rect::from_min_size(
            pos2(rect.left() + PAD, rect.center().y - ICON / 2.0),
            vec2(ICON, ICON),
        );
        way.icon()
            .paint(&painter, mark, palette.ink, palette.accent);
        let left = rect.left() + left;
        let mut top = rect.center().y - lines / 2.0;
        let middle = top + name.size().y / 2.0;
        let mut end = left + name.size().x;
        let below = top + name.size().y + GAP;
        painter.galley(pos2(left, top), name, palette.ink);
        if way == Way::Live {
            end = gps(ui, &painter, palette, pos2(end + 8.0, middle));
        }
        if let Some(level) = level {
            let right = pos2(rect.right() - PAD, middle);
            grade(ui, &painter, palette, level, lang, right, end + 8.0);
        }
        top = below;
        let after = top + about.size().y + GAP;
        painter.galley(pos2(left, top), about, palette.ink_soft);
        if let Some(best) = best_text {
            painter.galley(pos2(left, after), best, palette.good);
        }
        if enabled {
            painter.text(
                // Under graden, også når forklaringen er én linje.
                pos2(
                    rect.right() - PAD,
                    (rect.center().y + 6.0).max(middle + 20.0),
                ),
                Align2::RIGHT_CENTER,
                "›",
                egui::FontId::proportional(18.0),
                palette.ink_soft,
            );
        }
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// Merket som sier at modusen bruker posisjonen. `at` er midt på venstre
/// kant. Gir høyre kant.
fn gps(ui: &egui::Ui, painter: &egui::Painter, palette: &Palette, at: egui::Pos2) -> f32 {
    const MARK: f32 = 12.0;
    let label = text(ui, "GPS", 10.5, palette.accent);
    let size = vec2(5.0 + MARK + 3.0 + label.size().x + 5.0, 19.0);
    let rect = Rect::from_min_size(pos2(at.x, at.y - size.y / 2.0), size);
    painter.rect_stroke(
        rect,
        theme::LABEL_RADIUS,
        Stroke::new(1.0, palette.accent),
        StrokeKind::Inside,
    );
    let mark = Rect::from_center_size(pos2(rect.left() + 5.0 + MARK / 2.0, at.y), vec2(MARK, MARK));
    icon::GPS.paint(painter, mark, palette.accent, palette.accent);
    let corner = pos2(mark.right() + 3.0, at.y - label.size().y / 2.0);
    painter.galley(corner, label, palette.accent);
    rect.right()
}

/// Vanskelighetsgraden: et dempet ord, og tre stolper i temafargen til høyre
/// for det. `right` er midt på høyre kant. Er det ikke plass til ordet etter
/// `free`, står stolpene alene.
fn grade(
    ui: &egui::Ui,
    painter: &egui::Painter,
    palette: &Palette,
    level: Level,
    lang: Lang,
    right: egui::Pos2,
    free: f32,
) {
    const BAR: f32 = 3.5;
    const STEP: f32 = 4.5;
    let start = right.x - 2.0 * STEP - BAR;
    for index in 0..3 {
        let height = 4.0 + 4.0 * index as f32;
        let corner = pos2(start + STEP * index as f32, right.y + 6.0 - height);
        let bar = Rect::from_min_size(corner, vec2(BAR, height));
        let fill = if index < level as usize {
            palette.accent
        } else {
            palette.card_line
        };
        painter.rect_filled(bar, 1.0, fill);
    }
    let word = text(ui, level.name(lang), 11.0, palette.ink_soft);
    let corner = pos2(start - 5.0 - word.size().x, right.y - word.size().y / 2.0);
    if corner.x >= free {
        painter.galley(corner, word, palette.ink_soft);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::emblem::tests::folder;

    #[test]
    fn every_way_on_the_sheet_is_the_way_the_board_is_played() {
        let packs = folder("packs", |bytes| Pack::decode(bytes).unwrap());
        let mut counts = std::collections::BTreeMap::new();
        for pack in &packs {
            for board in 0..pack.boards.len() {
                let ways = ways(pack, board, Clue::Map, true);
                for way in &ways {
                    assert_eq!(crate::playable(pack, board, way.mode()), way.mode());
                }
                assert!(ways.starts_with(&[Way::Find, Way::Name]));
                *counts.entry(ways.len()).or_insert(0) += 1;
                // Uten posisjon er «Underveis» borte, og resten står.
                let mut without = ways.clone();
                without.retain(|way| *way != Way::Live);
                assert_eq!(super::ways(pack, board, Clue::Map, false), without);
                // Et flagg eller våpen har verken en nål eller en reise.
                assert_eq!(super::ways(pack, board, Clue::Emblem, true).len(), 2);
            }
        }
        // To for flater og streker, tre for steder, og fem langs en bane.
        assert_eq!(counts.keys().copied().collect::<Vec<_>>(), [2, 3, 5]);
        assert_eq!(counts[&5], 20);
    }

    #[test]
    fn typing_the_answer_makes_naming_hard_and_leaves_the_map_alone() {
        assert_eq!(Way::Name.level(false), Level::Easy);
        for way in [Way::Name, Way::Journey, Way::Live] {
            assert_eq!(way.level(true), Level::Hard);
        }
        for way in [Way::Find, Way::Pin] {
            assert_eq!(way.level(true), way.level(false));
        }
    }
}
