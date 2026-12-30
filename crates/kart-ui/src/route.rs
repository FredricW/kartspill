//! Veimodus: velg to steder, få ruten mellom dem, og spill kommunene og
//! stedene veien går gjennom.
//!
//! Ruten mellom to steder i kartpakken regnes ut her, uten nett. Er en av
//! endene en adresse, hentes ruten fra nettet når spilleren ber om det, og
//! lagres. Se [`crate::online`].

use std::sync::Arc;

use kart_core::map::LoadedMap;
use kart_core::names::normalize;
use kart_core::pack::{Board, Feature, Names, Pack, Section};
use kart_core::route::{RoadNetwork, Route};
use kart_core::waypoints;

use crate::icon;
use crate::online::{self, Point, Request, SavedRoute, Trouble};
use crate::text::Lang;
use crate::theme::{self, Palette};

/// Nivået i pakken med stedene rutene går mellom.
pub const PLACE_LEVEL: &str = "sted";
/// Færre enn dette er for lite til en runde.
const MIN_BOARD: usize = 4;
/// Strekninger som foreslås når ingenting er valgt.
pub const SUGGESTED: &[(&str, &str)] = &[
    ("Oslo", "Bergen"),
    ("Oslo", "Trondheim"),
    ("Oslo", "Ålesund"),
    ("Oslo", "Kristiansand"),
    ("Kristiansand", "Stavanger"),
    ("Stavanger", "Bergen"),
    ("Bergen", "Ålesund"),
    ("Ålesund", "Trondheim"),
    ("Trondheim", "Bodø"),
    ("Bodø", "Tromsø"),
    ("Tromsø", "Kirkenes"),
];

/// Sekundene vi venter på et svar fra nettet.
const PATIENCE: f32 = 30.0;

pub struct Planner {
    pub pack: usize,
    map: usize,
    level: u32,
    loaded: LoadedMap,
    network: RoadNetwork,
    ends: [End; 2],
    pub plan: Option<Plan>,
    /// Det vi venter på fra nettet.
    waiting: Option<Waiting>,
    /// Det plattformen skal hente, til den har tatt det.
    request: Option<Request>,
    /// Så mange ganger har vi spurt.
    asked: u64,
    /// Hvorfor ruten ikke kom.
    trouble: Option<Trouble>,
}

#[derive(Default)]
struct End {
    text: String,
    chosen: Option<Spot>,
    /// Adressene det siste søket fant.
    found: Vec<Point>,
    /// Hvorfor søket ikke fant noen.
    trouble: Option<Trouble>,
}

/// Det en ende av ruten er.
#[derive(Clone, Debug, PartialEq)]
enum Spot {
    /// Et sted i kartpakken.
    Place(u32),
    Address(Point),
}

struct Waiting {
    id: u64,
    errand: Errand,
    seconds: f32,
}

enum Errand {
    Address {
        end: usize,
        text: String,
        loose: bool,
    },
    Route([Point; 2]),
}

/// Det en rute huskes på.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    /// Kodene til stedene ruten går mellom. Den regnes ut på nytt.
    Places(String, String),
    /// Navnet på en rute som er hentet og lagret.
    Saved(String),
}

impl Key {
    /// De to feltene en rute lagres i. Et eget felt for de hentede rutene gjør
    /// at en eldre utgave av appen fortsatt kan lese innstillingene.
    pub fn remembered(places: &Option<(String, String)>, saved: &Option<String>) -> Option<Self> {
        match (saved, places) {
            (Some(id), _) => Some(Self::Saved(id.clone())),
            (None, Some((from, to))) => Some(Self::Places(from.clone(), to.clone())),
            (None, None) => None,
        }
    }

    pub fn remember(self) -> (Option<(String, String)>, Option<String>) {
        match self {
            Self::Places(from, to) => (Some((from, to)), None),
            Self::Saved(id) => (None, Some(id)),
        }
    }
}

pub struct Plan {
    pub route: Arc<Route>,
    pub key: Key,
    names: [Names; 2],
    /// Stedene ruten går mellom, eller `None` for en adresse.
    ends: [Option<u32>; 2],
    /// Veiene den følger, som «E6 → E136».
    roads: String,
}

/// Hva som skjedde i [`Planner::ui`].
pub struct Outcome {
    /// Ruten er endret, og brettene må lages på nytt.
    pub changed: bool,
    /// Spilleren vil velge modus for ruten.
    pub play: bool,
    /// Den lagrede ruten med dette navnet skal fjernes.
    pub forget: Option<String>,
}

impl Planner {
    /// Finner pakken med veinett. `last` er ruten som sist ble valgt, og
    /// `saved` de som er lagret.
    pub fn new(packs: &[Arc<Pack>], last: Option<&Key>, saved: &[SavedRoute]) -> Option<Self> {
        let (pack_index, pack, map) = packs.iter().enumerate().find_map(|(index, pack)| {
            let map = pack.maps.iter().position(|map| map.roads.is_some())?;
            Some((index, pack, map))
        })?;
        let level = pack
            .levels
            .iter()
            .position(|level| level.id == PLACE_LEVEL)? as u32;
        let mut planner = Self {
            pack: pack_index,
            map,
            level,
            loaded: LoadedMap::from_pack(pack, map)?,
            network: RoadNetwork::from_map(&pack.maps[map])?,
            ends: Default::default(),
            plan: None,
            waiting: None,
            request: None,
            asked: 0,
            trouble: None,
        };
        if let Some(key) = last {
            planner.choose_key(pack, key, saved);
        }
        Some(planner)
    }

    /// Legger ruten som huskes slik, hvis den finnes.
    pub fn choose_key(&mut self, pack: &Pack, key: &Key, saved: &[SavedRoute]) {
        let places = &pack.levels[self.level as usize].features;
        let find = |code: &String| {
            let place = places.iter().position(|place| &place.code == code)?;
            Some(Spot::Place(place as u32))
        };
        let ends = match key {
            Key::Places(from, to) => [find(from), find(to)],
            Key::Saved(id) => {
                let Some(route) = saved.iter().find(|route| route.id == *id) else {
                    return;
                };
                route.ends.each_ref().map(|end| {
                    let place = end.code.as_ref().and_then(find);
                    place.or_else(|| Some(Spot::Address(end.clone())))
                })
            }
        };
        if let [Some(from), Some(to)] = ends {
            self.set(pack, 0, from);
            self.set(pack, 1, to);
            self.find_route(pack, saved);
        }
    }

    fn anchor(&self, pack: &Pack, place: u32) -> [f32; 2] {
        pack.maps[self.map].anchors[self.level as usize][place as usize]
    }

    /// Stedsnavnet med kommunen i parentes, siden flere steder heter det samme.
    /// Noen steder har kommunen i navnet fra før.
    fn label(&self, pack: &Pack, lang: Lang, place: u32) -> String {
        let name = lang.name(&pack.levels[self.level as usize].features[place as usize].names);
        match self.loaded.unit_at(self.anchor(pack, place)) {
            Some(unit) => {
                let unit = lang.name(&pack.levels[0].features[unit as usize].names);
                if unit == name || name.ends_with(&format!("({unit})")) {
                    name.to_string()
                } else {
                    format!("{name} ({unit})")
                }
            }
            None => name.to_string(),
        }
    }

    /// Setter en ende av ruten uten å lete etter den.
    fn set(&mut self, pack: &Pack, end: usize, spot: Spot) {
        let text = match &spot {
            Spot::Place(place) => {
                let places = &pack.levels[self.level as usize].features;
                places[*place as usize].names.nb.clone()
            }
            Spot::Address(point) => point.name.clone(),
        };
        self.ends[end] = End {
            text,
            chosen: Some(spot),
            ..End::default()
        };
        self.stop_waiting();
    }

    fn choose(&mut self, pack: &Pack, end: usize, spot: Spot, saved: &[SavedRoute]) {
        self.set(pack, end, spot);
        self.find_route(pack, saved);
    }

    /// Bytter fra og til, så ruten går motsatt vei. Den regnes ut på nytt,
    /// og kan gå en annen vei tilbake.
    fn swap(&mut self, pack: &Pack, saved: &[SavedRoute]) {
        self.ends.swap(0, 1);
        self.stop_waiting();
        self.find_route(pack, saved);
    }

    /// Svaret vi ventet på, gjelder ikke lenger.
    fn stop_waiting(&mut self) {
        self.waiting = None;
        self.request = None;
        self.trouble = None;
    }

    /// Endene av ruten slik de sendes og lagres, når begge er valgt.
    fn points(&self, pack: &Pack) -> Option<[Point; 2]> {
        let point = |end: &End| match end.chosen.as_ref()? {
            Spot::Address(point) => Some(point.clone()),
            Spot::Place(place) => {
                let feature = &pack.levels[self.level as usize].features[*place as usize];
                let projection = &pack.maps[self.map].projection;
                Some(Point {
                    name: feature.names.nb.clone(),
                    at: projection.to_geo(self.anchor(pack, *place)),
                    code: Some(feature.code.clone()),
                })
            }
        };
        let [from, to] = &self.ends;
        Some([point(from)?, point(to)?])
    }

    /// Om en av endene er en adresse, så ruten må hentes.
    fn addressed(&self) -> bool {
        let mut ends = self.ends.iter();
        ends.any(|end| matches!(end.chosen, Some(Spot::Address(_))))
    }

    /// Legger ruten mellom endene. Mellom to steder regnes den ut. Er en av
    /// dem en adresse, må den være blant de lagrede.
    fn find_route(&mut self, pack: &Pack, saved: &[SavedRoute]) {
        self.plan = None;
        let Some(points) = self.points(pack) else {
            return;
        };
        let places = &pack.levels[self.level as usize].features;
        let ends = [0, 1].map(|end| match self.ends[end].chosen {
            Some(Spot::Place(place)) => Some(place),
            _ => None,
        });
        let (route, key, roads) = if let [Some(from), Some(to)] = ends {
            if from == to {
                return;
            }
            let (from, to) = (self.anchor(pack, from), self.anchor(pack, to));
            let Some(route) = self.network.route(from, to) else {
                return;
            };
            let [from, to] = points.each_ref().map(|end| end.code.clone());
            let roads = route.main_roads(5000.0);
            let roads: Vec<String> = roads.iter().map(ToString::to_string).collect();
            let key = Key::Places(from.unwrap_or_default(), to.unwrap_or_default());
            (route, key, roads.join(" → "))
        } else {
            let id = SavedRoute::id(points.each_ref());
            let Some(found) = saved.iter().find(|route| route.id == id) else {
                return;
            };
            let route = found.route(&pack.maps[self.map].projection);
            (route, Key::Saved(id), found.roads.clone())
        };
        let names = [0, 1].map(|end| match ends[end] {
            Some(place) => places[place as usize].names.clone(),
            None => Names {
                nb: points[end].name.clone(),
                en: points[end].name.clone(),
                alt: vec![],
            },
        });
        self.plan = Some(Plan {
            route: Arc::new(route),
            key,
            names,
            ends,
            roads,
        });
    }

    fn ask(&mut self, url: String, errand: Errand) {
        self.asked += 1;
        self.trouble = None;
        self.request = Some(Request {
            id: self.asked,
            url,
        });
        self.waiting = Some(Waiting {
            id: self.asked,
            errand,
            seconds: 0.0,
        });
    }

    fn ask_address(&mut self, end: usize, text: String, loose: bool) {
        self.ends[end].found.clear();
        self.ends[end].trouble = None;
        let url = online::address_url(&text, loose);
        self.ask(url, Errand::Address { end, text, loose });
    }

    pub(crate) fn ask_route(&mut self, ends: [Point; 2]) {
        let url = online::route_url(ends.each_ref());
        self.ask(url, Errand::Route(ends));
    }

    /// Det plattformen skal hente nå.
    pub fn take_request(&mut self) -> Option<Request> {
        self.request.take()
    }

    /// Svaret på en forespørsel, eller `None` når det ikke kom noe. Gir ruten
    /// når det var en rute. Den legges når spilleren ser på veisiden, så et
    /// svar ikke bytter ut brettet i en runde som er i gang.
    pub fn answer(&mut self, id: u64, answer: Option<&str>) -> Option<SavedRoute> {
        let waiting = self.waiting.take_if(|waiting| waiting.id == id)?;
        self.request = None;
        let answer = answer.ok_or(Trouble::Unreachable);
        match waiting.errand {
            Errand::Address { end, text, loose } => match answer.and_then(online::addresses) {
                Ok(found) => self.ends[end].found = found,
                // Ingen treff kan være en skrivefeil.
                Err(Trouble::NoAddress) if !loose => self.ask_address(end, text, true),
                Err(trouble) => self.ends[end].trouble = Some(trouble),
            },
            Errand::Route(ends) => match answer.and_then(|answer| online::route(answer, ends)) {
                Ok(route) => return Some(route),
                Err(trouble) => self.trouble = Some(trouble),
            },
        }
        None
    }

    /// Brettene for ruten: kommunene veien går gjennom, og stedene langs den.
    pub fn boards(&self, pack: &Pack) -> Vec<Board> {
        let Some(plan) = &self.plan else {
            return Vec::new();
        };
        let title = |language: fn(&Names) -> &String, what: &str| {
            let [from, to] = plan.names.each_ref().map(language);
            match plan.ends {
                [Some(_), Some(_)] => format!("{from}–{to}: {what}"),
                _ => {
                    let [from, to] = without_shared_town([from, to]);
                    format!("{from} – {to}: {what}")
                }
            }
        };
        let id = match &plan.key {
            Key::Places(from, to) => format!("vei-{from}-{to}"),
            Key::Saved(id) => format!("vei-egen-{id}"),
        };
        let board = |what: &str, nb: &str, en: &str, level: u32, features: Vec<u32>| Board {
            id: format!("{id}-{what}"),
            name: Names {
                nb: title(|names| &names.nb, nb),
                en: title(|names| &names.en, en),
                alt: vec![],
            },
            map: self.map as u32,
            level,
            section: Section::Route,
            group: None,
            features,
        };

        let units = units_along(&plan.route, &self.loaded);
        let stops = waypoints::along(pack, self.map, self.level as usize, &plan.route, plan.ends);

        let mut boards = Vec::new();
        if units.len() >= MIN_BOARD {
            boards.push(board("kommuner", "kommuner", "municipalities", 0, units));
        }
        if stops.len() >= MIN_BOARD {
            boards.push(board("steder", "steder", "places", self.level, stops));
        }
        boards
    }

    /// Feltene for fra og til, de lagrede rutene og forslagene. Et trykk på en
    /// rute velger den og går rett til modusene. `online` sier om plattformen
    /// kan hente adresser og ruter.
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        pack: &Pack,
        saved: &[SavedRoute],
        online: bool,
        lang: Lang,
        palette: &Palette,
    ) -> Outcome {
        let before = self.plan.as_ref().map(|plan| plan.key.clone());
        // Ruten kan ha kommet mens spilleren så på noe annet.
        if self.plan.is_none() && self.addressed() {
            self.find_route(pack, saved);
        }
        self.wait(ui.ctx());
        // Brettene for ruten ligger i pakken. En rute kan være for kort til
        // å ha noen.
        let playable = pack.boards.iter().any(|b| b.section == Section::Route);
        let mut play = false;
        let mut pick: Option<(usize, Spot)> = None;
        let mut search: Option<usize> = None;
        let mut swap = false;
        let mut fetch = false;
        theme::card(palette).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let fields = ui.cursor().min;
            let mut bottom = [fields.y; 2];
            let width = ui.available_width() - theme::TOUCH;
            for (end, label) in [lang.pick("Fra", "From"), lang.pick("Til", "To")]
                .into_iter()
                .enumerate()
            {
                let mut entered = false;
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [34.0, 20.0],
                        egui::Label::new(theme::label(label, palette.ink_soft)),
                    );
                    let hint = match online {
                        true => lang.pick("Sted eller adresse", "Place or address"),
                        false => lang.pick("Skriv et sted", "Type a place"),
                    };
                    let field = egui::TextEdit::singleline(&mut self.ends[end].text)
                        .hint_text(hint)
                        // Knappen som bytter fra og til, står ved siden av.
                        .desired_width(ui.available_width() - theme::TOUCH - 8.0);
                    let field = ui.add(field);
                    crate::note_text_field(ui.ctx(), field.rect);
                    bottom[end] = field.rect.max.y;
                    entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if field.changed() {
                        let text = std::mem::take(&mut self.ends[end].text);
                        self.ends[end] = End {
                            text,
                            ..End::default()
                        };
                        self.stop_waiting();
                    }
                });
                if self.ends[end].chosen.is_none() {
                    ui.scope(|ui| {
                        // Knappen som bytter retning, står til høyre.
                        ui.set_max_width(width);
                        let places = self.search(pack, &self.ends[end].text);
                        // Linjeskift er et søk når det ikke er et sted å velge.
                        if online && entered && places.is_empty() && self.searchable(end) {
                            search = Some(end);
                        }
                        let places = places
                            .into_iter()
                            .map(|place| (self.label(pack, lang, place), Spot::Place(place)));
                        let found = self.ends[end].found.iter();
                        let found = found.map(|at| (at.name.clone(), Spot::Address(at.clone())));
                        let spots: Vec<(String, Spot)> = places.chain(found).collect();
                        let texts: Vec<&str> = spots.iter().map(|spot| spot.0.as_str()).collect();
                        if let Some(index) = pills(ui, palette, &texts) {
                            pick = Some((end, spots[index].1.clone()));
                        }
                        if online && self.address_search(ui, end, lang, palette) {
                            search = Some(end);
                        }
                    });
                }
            }
            // Midt på høyre side av feltene. Forslagene under et felt kan skyve
            // det andre nedover, og da står knappen ved det øverste.
            let middle = (fields.y + bottom[1].min(bottom[0] + 44.0)) / 2.0;
            let place = egui::Rect::from_center_size(
                egui::pos2(fields.x + width + theme::TOUCH / 2.0, middle),
                egui::Vec2::splat(theme::TOUCH),
            );
            let label = lang.pick("Bytt retning", "Swap direction");
            let mut corner = ui.new_child(egui::UiBuilder::new().max_rect(place));
            swap = crate::home::icon_button(&mut corner, palette, &icon::SWAP, label);
            if let Some(plan) = &self.plan {
                ui.add_space(4.0);
                ui.label(egui::RichText::new(summary(&plan.route, lang)).strong());
                if !plan.roads.is_empty() {
                    ui.label(theme::label(&plan.roads, palette.ink_soft));
                }
                ui.add_space(6.0);
                if playable {
                    play = wide_button(ui, palette, lang.pick("VELG MODUS", "CHOOSE A MODE"));
                } else {
                    let text = lang.pick(
                        "Ruten går forbi for få steder til en runde",
                        "The route passes too few places for a round",
                    );
                    ui.label(theme::label(text, palette.ink_soft));
                }
            } else if let Some(points) = self.points(pack) {
                if self.addressed() && points[0] != points[1] {
                    fetch = self.fetch_button(ui, online, lang, palette);
                } else {
                    let text = lang.pick(
                        "Fant ingen vei mellom stedene",
                        "No road between the places",
                    );
                    ui.label(theme::label(text, palette.bad));
                }
            }
        });

        let mut chosen: Option<Key> = None;
        let mut forget = None;
        ui.spacing_mut().item_spacing.y = 6.0;
        if !saved.is_empty() {
            heading(ui, lang.pick("Lagret på enheten", "Saved on this device"));
        }
        for route in saved {
            let [from, to] = route.ends.each_ref().map(|end| end.name.as_str());
            let kilometers = route.meters / 1000.0;
            let note = format!("{} {to} · {kilometers:.0} km", lang.pick("til", "to"));
            let size = egui::vec2(ui.available_width(), 52.0);
            let (row, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            let edge = row.right() - theme::TOUCH;
            let (open, remove) = row.split_left_right_at_x(edge);
            let mut open = ui.new_child(egui::UiBuilder::new().max_rect(open));
            if crate::home::board_row(&mut open, palette, from, &note) {
                chosen = Some(Key::Saved(route.id.clone()));
            }
            let remove =
                egui::Rect::from_center_size(remove.center(), egui::Vec2::splat(theme::TOUCH));
            let mut remove = ui.new_child(egui::UiBuilder::new().max_rect(remove));
            let label = format!("{} {from}–{to}", lang.pick("Fjern", "Remove"));
            if crate::home::icon_button(&mut remove, palette, &icon::REMOVE, &label) {
                forget = Some(route.id.clone());
            }
        }
        heading(ui, lang.pick("Forslag", "Ideas"));
        for (from, to) in SUGGESTED {
            let (Some(a), Some(b)) = (self.exact(pack, from), self.exact(pack, to)) else {
                continue;
            };
            if crate::home::board_row(ui, palette, &format!("{from}–{to}"), "") {
                let places = &pack.levels[self.level as usize].features;
                let code = |place: u32| places[place as usize].code.clone();
                chosen = Some(Key::Places(code(a), code(b)));
            }
        }

        if swap {
            self.swap(pack, saved);
        }
        if let Some(end) = search {
            let text = self.ends[end].text.clone();
            self.ask_address(end, text, false);
        }
        if fetch && let Some(points) = self.points(pack) {
            self.ask_route(points);
        }
        if let Some((end, spot)) = pick {
            self.choose(pack, end, spot, saved);
        }
        if let Some(key) = chosen {
            self.choose_key(pack, &key, saved);
            play = true;
        }
        if let Some(id) = &forget {
            let gone = Key::Saved(id.clone());
            if self.plan.as_ref().is_some_and(|plan| plan.key == gone) {
                self.ends = Default::default();
                self.plan = None;
            }
        }
        let cleared = self.plan.is_some() && self.ends.iter().any(|end| end.chosen.is_none());
        if cleared {
            self.plan = None;
        }
        Outcome {
            changed: before != self.plan.as_ref().map(|plan| plan.key.clone()),
            play,
            forget,
        }
    }

    /// Teller hvor lenge vi har ventet på nettet, og gir opp til slutt.
    fn wait(&mut self, ctx: &egui::Context) {
        let Some(waiting) = &mut self.waiting else {
            return;
        };
        waiting.seconds += crate::motion::dt(ctx);
        if waiting.seconds > PATIENCE {
            let id = waiting.id;
            self.answer(id, None);
        }
        ctx.request_repaint();
    }

    /// Om teksten i feltet er lang nok til å søke etter.
    fn searchable(&self, end: usize) -> bool {
        self.ends[end].text.trim().chars().count() >= online::SHORTEST
    }

    /// Knappen som søker etter teksten i et felt blant adressene, og hvordan
    /// det gikk. Ingenting sendes før spilleren trykker.
    fn address_search(&self, ui: &mut egui::Ui, end: usize, lang: Lang, palette: &Palette) -> bool {
        if !self.searchable(end) || !self.ends[end].found.is_empty() {
            return false;
        }
        let errand = self.waiting.as_ref().map(|waiting| &waiting.errand);
        if matches!(errand, Some(Errand::Address { end: other, .. }) if *other == end) {
            let text = lang.pick("Søker …", "Searching …");
            note(ui, text, palette.ink_soft);
            return false;
        }
        if let Some(trouble) = self.ends[end].trouble {
            note(ui, explain(trouble, lang), palette.bad);
        }
        let text = lang.pick(
            "Søk etter adressen på nett",
            "Search for the address online",
        );
        let pressed = pills(ui, palette, &[text]).is_some();
        let text = lang.pick(
            "Det du har skrevet sendes til Kartverket.",
            "What you typed is sent to Kartverket.",
        );
        note(ui, text, palette.ink_soft);
        pressed
    }

    /// Knappen som henter ruten, og hvordan det gikk.
    fn fetch_button(&self, ui: &mut egui::Ui, online: bool, lang: Lang, palette: &Palette) -> bool {
        ui.add_space(4.0);
        if self.waiting.is_some() {
            let text = lang.pick("Henter ruten …", "Fetching the route …");
            note(ui, text, palette.ink_soft);
            return false;
        }
        if !online {
            let text = lang.pick(
                "Ruten er ikke lagret på enheten",
                "The route is not saved on this device",
            );
            note(ui, text, palette.ink_soft);
            return false;
        }
        if let Some(trouble) = self.trouble {
            note(ui, explain(trouble, lang), palette.bad);
        }
        let pressed = wide_button(ui, palette, lang.pick("HENT RUTEN", "FETCH THE ROUTE"));
        let text = lang.pick(
            "Start og mål sendes til Statens vegvesen. Ruten lagres på enheten og virker uten nett etterpå.",
            "Start and end are sent to the Norwegian Public Roads Administration. The route is saved on this device and works offline afterwards.",
        );
        note(ui, text, palette.ink_soft);
        pressed
    }

    fn exact(&self, pack: &Pack, name: &str) -> Option<u32> {
        pack.levels[self.level as usize]
            .features
            .iter()
            .position(|place| place.names.nb == name && is_town(place))
            .map(|place| place as u32)
    }

    /// Opptil seks steder som passer med teksten. De som begynner med
    /// teksten kommer først, og byer og tettsteder før mindre steder.
    fn search(&self, pack: &Pack, text: &str) -> Vec<u32> {
        let wanted = normalize(text);
        if wanted.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<(bool, bool, &str, u32)> = pack.levels[self.level as usize]
            .features
            .iter()
            .enumerate()
            .filter_map(|(index, place)| {
                let found = [&place.names.nb, &place.names.en]
                    .into_iter()
                    .chain(&place.names.alt)
                    .filter_map(|name| normalize(name).find(&wanted))
                    .min()?;
                Some((
                    found != 0,
                    !is_town(place),
                    place.names.nb.as_str(),
                    index as u32,
                ))
            })
            .collect();
        hits.sort();
        hits.into_iter().take(6).map(|(.., place)| place).collect()
    }
}

/// Om stedet er en by eller et tettsted, og verken en severdighet eller et
/// mindre sted.
pub fn is_town(place: &Feature) -> bool {
    place.facts.story.is_none() && place.facts.known.is_none()
}

/// Adressene uten poststedet, når begge er på det samme.
fn without_shared_town([from, to]: [&str; 2]) -> [&str; 2] {
    match (from.rsplit_once(", "), to.rsplit_once(", ")) {
        (Some((from, here)), Some((to, there))) if here == there => [from, to],
        _ => [from, to],
    }
}

/// Hvorfor et søk eller en rute ikke ble noe av.
fn explain(trouble: Trouble, lang: Lang) -> &'static str {
    match trouble {
        Trouble::Unreachable => lang.pick(
            "Fikk ikke svar. Sjekk nettet og prøv igjen.",
            "No answer. Check your connection and try again.",
        ),
        Trouble::NoAddress => lang.pick(
            "Fant ingen adresse. Skriv gate, nummer og sted.",
            "No such address. Type the street, number and town.",
        ),
        Trouble::OffRoad(0) => lang.pick(
            "Starten ligger for langt fra en vei",
            "The start is too far from a road",
        ),
        Trouble::OffRoad(_) => lang.pick(
            "Målet ligger for langt fra en vei",
            "The end is too far from a road",
        ),
        Trouble::NoRoad => lang.pick(
            "Fant ingen vei mellom stedene",
            "No road between the places",
        ),
    }
}

/// En setning under en knapp.
fn note(ui: &mut egui::Ui, text: &str, color: egui::Color32) {
    ui.label(egui::RichText::new(text).small().color(color));
}

/// Overskriften over en liste med ruter.
fn heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(4.0);
    crate::motion::cascade(ui, |ui| {
        ui.label(egui::RichText::new(text).size(15.0));
    });
}

/// Knappen for det neste som skal skje, i full bredde.
fn wide_button(ui: &mut egui::Ui, palette: &Palette, text: &str) -> bool {
    let size = egui::vec2(ui.available_width(), theme::TOUCH);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, text));
    ui.painter()
        .rect_filled(rect, theme::BUTTON_RADIUS, palette.accent);
    if crate::hot(ui, &response) {
        ui.painter().rect_stroke(
            rect,
            theme::BUTTON_RADIUS,
            egui::Stroke::new(2.0, palette.ink),
            egui::StrokeKind::Inside,
        );
    }
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        egui::FontId::proportional(14.0),
        palette.on_accent,
    );
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// Valg i en rad som brytes mellom dem. Gir nummeret på det som ble trykket
/// på. [`crate::chip`] lager sitt eget område og blir derfor aldri flyttet til
/// neste linje, så knappene må stå rett i raden.
fn pills(ui: &mut egui::Ui, palette: &Palette, texts: &[&str]) -> Option<usize> {
    if texts.is_empty() {
        return None;
    }
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
        ui.spacing_mut().button_padding = egui::vec2(10.0, 6.0);
        for (index, text) in texts.iter().enumerate() {
            let button = egui::Button::new(theme::label(text, palette.ink))
                // Teksten skal ikke brytes. Raden brytes mellom valgene.
                .wrap_mode(egui::TextWrapMode::Extend)
                .fill(egui::Color32::TRANSPARENT)
                .stroke(egui::Stroke::new(1.0, palette.card_line))
                .corner_radius(6)
                .min_size(egui::vec2(34.0, 30.0));
            if ui.add(button).clicked() {
                picked = Some(index);
            }
        }
    });
    picked
}

/// Enhetene ruten går gjennom, i den rekkefølgen de kommer.
pub(crate) fn units_along(route: &Route, map: &LoadedMap) -> Vec<u32> {
    let mut units: Vec<u32> = Vec::new();
    for point in route.samples(400.0) {
        if let Some(unit) = map.unit_at(point)
            && !units.contains(&unit)
        {
            units.push(unit);
        }
    }
    units
}

fn summary(route: &Route, lang: Lang) -> String {
    let minutes = (route.minutes / 5.0).round() as u32 * 5;
    let mut text = format!(
        "{:.0} km · {} ",
        route.meters / 1000.0,
        lang.pick("ca.", "about")
    );
    if minutes >= 60 {
        text.push_str(&format!("{} {} ", minutes / 60, lang.pick("t", "h")));
    }
    text.push_str(&format!("{} min", minutes % 60));
    match route.ferries {
        0 => {}
        1 => text.push_str(lang.pick(" · 1 ferje", " · 1 ferry")),
        count => text.push_str(&format!(" · {count} {}", lang.pick("ferjer", "ferries"))),
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn planner() -> (Arc<Pack>, Planner) {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/packs/norge-2026.kartpack"
        );
        let pack = Arc::new(Pack::decode(&std::fs::read(path).unwrap()).unwrap());
        let planner = Planner::new(std::slice::from_ref(&pack), None, &[]).unwrap();
        (pack, planner)
    }

    #[test]
    fn a_shared_town_is_named_only_when_the_ends_differ() {
        let title = |from, to| without_shared_town([from, to]).join(" – ");
        assert_eq!(
            title("Storgata 1, Hamar", "Vangsvegen 9, Hamar"),
            "Storgata 1 – Vangsvegen 9"
        );
        assert_eq!(
            title("Storgata 1, Hamar", "Storgata 1, Gjøvik"),
            "Storgata 1, Hamar – Storgata 1, Gjøvik"
        );
        assert_eq!(
            title("Oslo", "Storgata 1, Gjøvik"),
            "Oslo – Storgata 1, Gjøvik"
        );
    }

    fn stops(pack: &Pack, planner: &Planner) -> Vec<String> {
        let boards = planner.boards(pack);
        let board = boards.last().unwrap();
        let places = &pack.levels[board.level as usize].features;
        let name = |&place: &u32| places[place as usize].names.nb.clone();
        board.features.iter().map(name).collect()
    }

    #[test]
    fn every_suggested_route_exists() {
        let (pack, mut planner) = planner();
        for (from, to) in SUGGESTED {
            let ends = [from, to].map(|name| planner.exact(&pack, name).unwrap());
            planner.choose(&pack, 0, Spot::Place(ends[0]), &[]);
            planner.choose(&pack, 1, Spot::Place(ends[1]), &[]);
            assert!(planner.plan.is_some(), "{from}–{to}");
        }
    }

    #[test]
    fn a_place_is_found_by_its_english_name_and_only_once() {
        let (pack, planner) = planner();
        let places = &pack.levels[planner.level as usize].features;
        let names = |text: &str| -> Vec<&str> {
            let hits = planner.search(&pack, text).into_iter();
            hits.map(|place| places[place as usize].names.nb.as_str())
                .collect()
        };
        assert_eq!(names("Hardanger Bridge"), ["Hardangerbrua"]);
        for name in ["Grotli", "Brokelandsheia", "Stiklestad"] {
            assert_eq!(names(name), [name]);
        }
    }

    /// Mellom Lesja og Åndalsnes er det ingen tettsteder på 87 kilometer.
    /// Der er stoppene plassene folk som kjører der kjenner.
    #[test]
    fn the_road_to_alesund_passes_the_places_people_know() {
        let (pack, mut planner) = planner();
        for (end, name) in ["Oslo", "Ålesund"].into_iter().enumerate() {
            let place = planner.exact(&pack, name).unwrap();
            planner.choose(&pack, end, Spot::Place(place), &[]);
        }
        let there = stops(&pack, &planner);
        let known = ["Hunderfossen", "Sjoa", "Lesjaverk", "Bjorli", "Trollveggen"];
        let found: Vec<&String> = there
            .iter()
            .filter(|stop| known.contains(&stop.as_str()))
            .collect();
        assert_eq!(found, known, "{there:?}");

        // Hamar og Eidsvoll ligger lenger fra E6 enn de små stedene får lov
        // til, men er store nok til å være med.
        for town in ["Eidsvoll", "Hamar"] {
            assert!(there.iter().any(|stop| stop == town), "{there:?}");
        }

        // Motsatt vei er det de samme stedene i motsatt rekkefølge.
        planner.swap(&pack, &[]);
        let back = stops(&pack, &planner);
        assert_eq!(back.first().unwrap(), "Ålesund");
        assert_eq!(back.last().unwrap(), "Oslo");
        assert!(
            known
                .iter()
                .all(|&name| back.iter().any(|stop| stop == name))
        );
    }
}
