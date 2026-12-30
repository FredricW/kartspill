//! Veimodus: velg to steder, få ruten mellom dem, og spill kommunene og
//! stedene veien går gjennom.

use std::sync::Arc;

use kart_core::map::LoadedMap;
use kart_core::names::normalize;
use kart_core::pack::{Board, Feature, Names, Pack, Section};
use kart_core::route::{RoadNetwork, Route};
use kart_core::waypoints;

use crate::icon;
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

pub struct Planner {
    pub pack: usize,
    map: usize,
    level: u32,
    loaded: LoadedMap,
    network: RoadNetwork,
    ends: [End; 2],
    pub plan: Option<Plan>,
}

#[derive(Default)]
struct End {
    text: String,
    chosen: Option<u32>,
}

pub struct Plan {
    pub route: Arc<Route>,
    /// Kodene til stedene ruten går mellom.
    pub codes: [String; 2],
}

/// Hva som skjedde i [`Planner::ui`].
pub struct Outcome {
    /// Ruten er endret, og brettene må lages på nytt.
    pub changed: bool,
    /// Spilleren vil velge modus for ruten.
    pub play: bool,
}

impl Planner {
    /// Finner pakken med veinett. `saved` er kodene til sist valgte steder.
    pub fn new(packs: &[Arc<Pack>], saved: Option<&(String, String)>) -> Option<Self> {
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
        };
        if let Some(codes) = saved {
            planner.choose_codes(pack, codes);
        }
        Some(planner)
    }

    /// Legger ruten mellom stedene med disse kodene, hvis de finnes.
    pub fn choose_codes(&mut self, pack: &Pack, (from, to): &(String, String)) {
        let places = &pack.levels[self.level as usize].features;
        let find = |code: &String| places.iter().position(|place| &place.code == code);
        if let (Some(from), Some(to)) = (find(from), find(to)) {
            self.choose(pack, 0, from as u32);
            self.choose(pack, 1, to as u32);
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

    fn choose(&mut self, pack: &Pack, end: usize, place: u32) {
        self.ends[end].chosen = Some(place);
        self.ends[end].text = pack.levels[self.level as usize].features[place as usize]
            .names
            .nb
            .clone();
        self.find_route(pack);
    }

    /// Bytter fra og til, så ruten går motsatt vei. Den regnes ut på nytt,
    /// og kan gå en annen vei tilbake.
    fn swap(&mut self, pack: &Pack) {
        self.ends.swap(0, 1);
        self.find_route(pack);
    }

    fn find_route(&mut self, pack: &Pack) {
        self.plan = None;
        let [Some(from), Some(to)] = [self.ends[0].chosen, self.ends[1].chosen] else {
            return;
        };
        if from == to {
            return;
        }
        let Some(route) = self
            .network
            .route(self.anchor(pack, from), self.anchor(pack, to))
        else {
            return;
        };
        let places = &pack.levels[self.level as usize].features;
        self.plan = Some(Plan {
            route: Arc::new(route),
            codes: [from, to].map(|place| places[place as usize].code.clone()),
        });
    }

    /// Brettene for ruten: kommunene veien går gjennom, og stedene langs den.
    pub fn boards(&self, pack: &Pack) -> Vec<Board> {
        let Some(plan) = &self.plan else {
            return Vec::new();
        };
        let [Some(from), Some(to)] = [self.ends[0].chosen, self.ends[1].chosen] else {
            return Vec::new();
        };
        let places = &pack.levels[self.level as usize].features;
        let title = |language: fn(&Names) -> &String, what: &str| {
            format!(
                "{}–{}: {what}",
                language(&places[from as usize].names),
                language(&places[to as usize].names)
            )
        };
        let board = |what: &str, nb: &str, en: &str, level: u32, features: Vec<u32>| Board {
            id: format!("vei-{}-{}-{what}", plan.codes[0], plan.codes[1]),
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
        let stops = waypoints::along(pack, self.map, self.level as usize, &plan.route, [from, to]);

        let mut boards = Vec::new();
        if units.len() >= MIN_BOARD {
            boards.push(board("kommuner", "kommuner", "municipalities", 0, units));
        }
        if stops.len() >= MIN_BOARD {
            boards.push(board("steder", "steder", "places", self.level, stops));
        }
        boards
    }

    /// Feltene for fra og til, og forslagene under. Et trykk på et forslag
    /// velger ruten og går rett til modusene.
    pub fn ui(&mut self, ui: &mut egui::Ui, pack: &Pack, lang: Lang, palette: &Palette) -> Outcome {
        // Brettene for ruten ligger i pakken. En rute kan være for kort til
        // å ha noen.
        let playable = pack.boards.iter().any(|b| b.section == Section::Route);
        let mut play = false;
        let mut pick: Option<(usize, u32)> = None;
        let mut swap = false;
        theme::card(palette).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let fields = ui.cursor().min;
            let mut bottom = [fields.y; 2];
            let width = ui.available_width() - theme::TOUCH;
            for (end, label) in [lang.pick("Fra", "From"), lang.pick("Til", "To")]
                .into_iter()
                .enumerate()
            {
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [34.0, 20.0],
                        egui::Label::new(theme::label(label, palette.ink_soft)),
                    );
                    let field = egui::TextEdit::singleline(&mut self.ends[end].text)
                        .hint_text(lang.pick("Skriv et sted", "Type a place"))
                        // Knappen som bytter fra og til, står ved siden av.
                        .desired_width(ui.available_width() - theme::TOUCH - 8.0);
                    let field = ui.add(field);
                    crate::note_text_field(ui.ctx(), field.rect);
                    bottom[end] = field.rect.max.y;
                    if field.changed() {
                        self.ends[end].chosen = None;
                    }
                });
                if self.ends[end].chosen.is_none() {
                    let matches = self.search(pack, &self.ends[end].text);
                    if !matches.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            // Knappen som bytter retning, står til høyre.
                            ui.set_max_width(width);
                            ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                            // Teksten i en knapp skal ikke brytes. Raden brytes mellom knappene.
                            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                            ui.spacing_mut().button_padding = egui::vec2(10.0, 6.0);
                            for place in matches {
                                if pill(ui, palette, &self.label(pack, lang, place)) {
                                    pick = Some((end, place));
                                }
                            }
                        });
                    }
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
                let roads: Vec<String> = plan
                    .route
                    .main_roads(5000.0)
                    .iter()
                    .map(ToString::to_string)
                    .collect();
                ui.label(theme::label(&roads.join(" → "), palette.ink_soft));
                ui.add_space(6.0);
                if playable {
                    let text = lang.pick("VELG MODUS", "CHOOSE A MODE");
                    let size = egui::vec2(ui.available_width(), theme::TOUCH);
                    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
                    response
                        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, text));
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
                    play = response
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked();
                } else {
                    let text = lang.pick(
                        "Ruten går forbi for få steder til en runde",
                        "The route passes too few places for a round",
                    );
                    ui.label(theme::label(text, palette.ink_soft));
                }
            } else if self.ends.iter().all(|end| end.chosen.is_some()) {
                ui.label(theme::label(
                    lang.pick(
                        "Fant ingen vei mellom stedene",
                        "No road between the places",
                    ),
                    palette.bad,
                ));
            }
        });

        let mut suggested: Option<(u32, u32)> = None;
        ui.add_space(4.0);
        crate::motion::cascade(ui, |ui| {
            ui.label(egui::RichText::new(lang.pick("Forslag", "Ideas")).size(15.0));
        });
        ui.spacing_mut().item_spacing.y = 6.0;
        for (from, to) in SUGGESTED {
            let (Some(a), Some(b)) = (self.exact(pack, from), self.exact(pack, to)) else {
                continue;
            };
            if crate::home::board_row(ui, palette, &format!("{from}–{to}"), "") {
                suggested = Some((a, b));
            }
        }

        let before = self.plan.as_ref().map(|plan| plan.codes.clone());
        if swap {
            self.swap(pack);
        }
        if let Some((end, place)) = pick {
            self.choose(pack, end, place);
        }
        if let Some((from, to)) = suggested {
            self.choose(pack, 0, from);
            self.choose(pack, 1, to);
            play = true;
        }
        let cleared = self.plan.is_some() && self.ends.iter().any(|end| end.chosen.is_none());
        if cleared {
            self.plan = None;
        }
        Outcome {
            changed: before != self.plan.as_ref().map(|plan| plan.codes.clone()),
            play,
        }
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

/// Et valg i en rad som brytes. [`crate::chip`] lager sitt eget område og
/// blir derfor aldri flyttet til neste linje.
fn pill(ui: &mut egui::Ui, palette: &Palette, text: &str) -> bool {
    let button = egui::Button::new(theme::label(text, palette.ink))
        .fill(egui::Color32::TRANSPARENT)
        .stroke(egui::Stroke::new(1.0, palette.card_line))
        .corner_radius(6)
        .min_size(egui::vec2(34.0, 30.0));
    ui.add(button).clicked()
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
        "{:.0} km · {} {} {} {} min",
        route.meters / 1000.0,
        lang.pick("ca.", "about"),
        minutes / 60,
        lang.pick("t", "h"),
        minutes % 60
    );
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
        let planner = Planner::new(std::slice::from_ref(&pack), None).unwrap();
        (pack, planner)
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
            planner.choose(&pack, 0, ends[0]);
            planner.choose(&pack, 1, ends[1]);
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
            planner.choose(&pack, end, place);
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
        planner.swap(&pack);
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
