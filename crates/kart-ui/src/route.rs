//! Veimodus: velg to steder, få ruten mellom dem, og spill kommunene og
//! stedene veien går gjennom.

use std::sync::Arc;

use kart_core::map::LoadedMap;
use kart_core::names::normalize;
use kart_core::pack::{Board, Names, Pack, Section};
use kart_core::route::{RoadNetwork, Route};

use crate::text::Lang;
use crate::theme::{self, Palette};

/// Nivået i pakken med stedene rutene går mellom.
const PLACE_LEVEL: &str = "sted";
/// Et sted ligger langs veien når det er nærmere enn dette, i meter.
const NEAR_ROAD: f32 = 2500.0;
/// Færre enn dette er for lite til en runde.
const MIN_BOARD: usize = 4;
/// Strekninger som foreslås når ingenting er valgt.
const SUGGESTED: &[(&str, &str)] = &[
    ("Oslo", "Bergen"),
    ("Oslo", "Trondheim"),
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
        if let Some((from, to)) = saved {
            let places = &pack.levels[level as usize].features;
            let find = |code: &String| places.iter().position(|place| &place.code == code);
            if let (Some(from), Some(to)) = (find(from), find(to)) {
                planner.choose(pack, 0, from as u32);
                planner.choose(pack, 1, to as u32);
            }
        }
        Some(planner)
    }

    fn anchor(&self, pack: &Pack, place: u32) -> [f32; 2] {
        pack.maps[self.map].anchors[self.level as usize][place as usize]
    }

    /// Stedsnavnet med kommunen i parentes, siden flere steder heter det samme.
    fn label(&self, pack: &Pack, lang: Lang, place: u32) -> String {
        let name = lang.name(&pack.levels[self.level as usize].features[place as usize].names);
        match self.loaded.unit_at(self.anchor(pack, place)) {
            Some(unit) => {
                let unit = lang.name(&pack.levels[0].features[unit as usize].names);
                if unit == name {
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

        let mut units: Vec<u32> = Vec::new();
        for point in plan.route.samples(400.0) {
            if let Some(unit) = self.loaded.unit_at(point)
                && !units.contains(&unit)
            {
                units.push(unit);
            }
        }
        let mut near: Vec<(f32, u32)> = (0..places.len() as u32)
            .filter_map(|place| {
                let (away, along) = plan.route.nearest(self.anchor(pack, place));
                (away <= NEAR_ROAD || place == from || place == to).then_some((along, place))
            })
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));

        let mut boards = Vec::new();
        if units.len() >= MIN_BOARD {
            boards.push(board("kommuner", "kommuner", "municipalities", 0, units));
        }
        if near.len() >= MIN_BOARD {
            let near = near.into_iter().map(|(_, place)| place).collect();
            boards.push(board("steder", "steder", "places", self.level, near));
        }
        boards
    }

    /// Feltene for fra og til. Gir `true` når ruten er endret.
    pub fn ui(&mut self, ui: &mut egui::Ui, pack: &Pack, lang: Lang, palette: &Palette) -> bool {
        let mut pick: Option<(usize, u32)> = None;
        theme::card(palette).show(ui, |ui| {
            ui.set_width(ui.available_width());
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
                        .desired_width(ui.available_width());
                    let field = ui.add(field);
                    crate::note_text_field(ui.ctx(), field.rect);
                    if field.changed() {
                        self.ends[end].chosen = None;
                    }
                });
                if self.ends[end].chosen.is_none() {
                    let matches = self.search(pack, &self.ends[end].text);
                    if !matches.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                            // Teksten i en knapp skal ikke brytes. Raden brytes mellom knappene.
                            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                            ui.spacing_mut().button_padding = egui::vec2(10.0, 6.0);
                            for place in matches {
                                if pill(ui, palette, false, &self.label(pack, lang, place)) {
                                    pick = Some((end, place));
                                }
                            }
                        });
                    }
                }
            }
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
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
            // Teksten i en knapp skal ikke brytes. Raden brytes mellom knappene.
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            ui.spacing_mut().button_padding = egui::vec2(10.0, 6.0);
            ui.label(theme::label(
                lang.pick("Forslag", "Ideas"),
                palette.ink_soft,
            ));
            for (from, to) in SUGGESTED {
                let (Some(a), Some(b)) = (self.exact(pack, from), self.exact(pack, to)) else {
                    continue;
                };
                let selected = self.ends[0].chosen == Some(a) && self.ends[1].chosen == Some(b);
                if pill(ui, palette, selected, &format!("{from}–{to}")) {
                    suggested = Some((a, b));
                }
            }
        });

        let before = self.plan.as_ref().map(|plan| plan.codes.clone());
        if let Some((end, place)) = pick {
            self.choose(pack, end, place);
        }
        if let Some((from, to)) = suggested {
            self.choose(pack, 0, from);
            self.choose(pack, 1, to);
        }
        let cleared = self.plan.is_some() && self.ends.iter().any(|end| end.chosen.is_none());
        if cleared {
            self.plan = None;
        }
        before != self.plan.as_ref().map(|plan| plan.codes.clone())
    }

    fn exact(&self, pack: &Pack, name: &str) -> Option<u32> {
        pack.levels[self.level as usize]
            .features
            .iter()
            .position(|place| place.names.nb == name)
            .map(|place| place as u32)
    }

    /// Opptil seks steder som passer med teksten. De som begynner med
    /// teksten kommer først.
    fn search(&self, pack: &Pack, text: &str) -> Vec<u32> {
        let wanted = normalize(text);
        if wanted.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<(bool, &str, u32)> = pack.levels[self.level as usize]
            .features
            .iter()
            .enumerate()
            .filter_map(|(index, place)| {
                let found = std::iter::once(&place.names.nb)
                    .chain(&place.names.alt)
                    .filter_map(|name| normalize(name).find(&wanted))
                    .min()?;
                Some((found != 0, place.names.nb.as_str(), index as u32))
            })
            .collect();
        hits.sort();
        hits.into_iter()
            .take(6)
            .map(|(_, _, place)| place)
            .collect()
    }
}

/// Et valg i en rad som brytes. [`crate::chip`] lager sitt eget område og
/// blir derfor aldri flyttet til neste linje.
fn pill(ui: &mut egui::Ui, palette: &Palette, selected: bool, text: &str) -> bool {
    let (fill, ink, line) = if selected {
        (palette.accent, palette.on_accent, palette.accent)
    } else {
        (egui::Color32::TRANSPARENT, palette.ink, palette.card_line)
    };
    let button = egui::Button::new(theme::label(text, ink))
        .fill(fill)
        .stroke(egui::Stroke::new(1.0, line))
        .corner_radius(6)
        .min_size(egui::vec2(34.0, 30.0));
    ui.add(button).clicked()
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
