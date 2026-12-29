//! Reise: stoppene langs en vei eller en jernbanelinje i den rekkefølgen de
//! kommer, og streken mellom dem. Spilleren står på ett stopp og skal si
//! hvilket som kommer etter, før toget eller bilen er fram.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::game::Rng;
use crate::map::{LoadedLines, LoadedMap};
use crate::pack::{Pack, Section};

/// Endene av to deler av et spor som ligger nærmere enn dette, i meter,
/// regnes som sammenhengende. Bane NOR deler sporene ved hvert sporskifte,
/// og en del kan ende midt på en annen.
const GAP: f32 = 1500.0;
/// En stasjon som ligger lenger enn dette fra sporet, kobles ikke til det.
const OFF_TRACK: f32 = 3000.0;
/// En strekning uten spor mellom to stasjoner koster så mye mer enn
/// luftlinjen, så sporet velges når det finnes.
const NO_TRACK: f32 = 3.0;
/// Så tett ruten prøves for å finne hvor den går inn i en ny flate, i meter.
const AREA_STEP: f32 = 200.0;
/// En posisjon lenger fra streken enn dette, i meter, er ikke på reisen.
pub const OFF_ROUTE: f32 = 1500.0;
/// Så langt må spilleren ha flyttet seg langs streken før retningen er
/// kjent, i meter. Det er mer enn posisjonen hopper når den står stille.
const UNDER_WAY: f32 = 150.0;
/// Så nær stoppet den virkelige posisjonen må være for at spilleren er
/// framme, i meter. En stasjon er lang, og posisjonen er ikke helt nøyaktig.
pub const ARRIVED: f32 = 150.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Journey {
    /// Streken fra første til siste stopp, i kartenheter.
    pub path: Vec<[f32; 2]>,
    /// Hvor langt langs streken hvert punkt i den ligger.
    travelled: Vec<f32>,
    /// Stoppene i rekkefølge, med forekomsten og hvor langt langs streken
    /// den ligger.
    pub stops: Vec<Stop>,
    /// Stoppene før reisen begynte, når den er en del av en lengre reise.
    /// De er passert og er ikke svar.
    pub behind: Vec<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stop {
    pub feature: u32,
    pub along: f32,
}

impl Journey {
    /// En reise langs en strek som allerede går i riktig retning, som en
    /// rute i veinettet. Hvert stopp legges på punktet nærmest det på streken.
    pub fn along(path: Vec<[f32; 2]>, stops: impl IntoIterator<Item = (u32, [f32; 2])>) -> Self {
        let travelled = travelled(&path);
        let mut stops: Vec<Stop> = stops
            .into_iter()
            .map(|(feature, at)| Stop {
                feature,
                along: nearest(&path, &travelled, at),
            })
            .collect();
        stops.sort_by(|a, b| a.along.total_cmp(&b.along));
        Self {
            path,
            travelled,
            stops,
            behind: Vec::new(),
        }
    }

    /// En reise gjennom flater, som kommunene langs en vei. Et stopp er
    /// stedet streken går inn i flaten for første gang. `area_at` gir
    /// forekomsten under et punkt, og bare `areas` regnes med.
    pub fn through_areas(
        path: Vec<[f32; 2]>,
        areas: &[u32],
        area_at: impl Fn([f32; 2]) -> Option<u32>,
    ) -> Self {
        let travelled = travelled(&path);
        let mut journey = Self {
            path,
            travelled,
            stops: Vec::new(),
            behind: Vec::new(),
        };
        let length = journey.length();
        let steps = (length / AREA_STEP).ceil() as usize;
        for step in 0..=steps {
            let along = (step as f32 * AREA_STEP).min(length);
            let Some(area) = area_at(journey.point_at(along)) else {
                continue;
            };
            let seen = journey.stops.iter().any(|stop| stop.feature == area);
            if areas.contains(&area) && !seen {
                journey.stops.push(Stop {
                    feature: area,
                    along,
                });
            }
        }
        journey
    }

    /// En togreise langs en jernbanelinje. Rekkefølgen finnes langs sporet:
    /// stasjonene bindes sammen der sporet er kortest mellom dem, og reisen
    /// er den lengste veien gjennom det. Stasjoner på en sidelinje er ikke
    /// med, for toget går ikke dit og tilbake.
    pub fn by_rail(track: &[Vec<[f32; 2]>], stations: &[(u32, [f32; 2])]) -> Option<Self> {
        if stations.len() < 2 {
            return None;
        }
        let graph = Track::new(track);
        let snapped: Vec<Option<u32>> = stations.iter().map(|&(_, at)| graph.snap(at)).collect();
        // Avstanden langs sporet mellom alle par av stasjoner, og veien.
        let searches: Vec<Option<Search>> = snapped
            .iter()
            .map(|node| node.map(|node| graph.search(node)))
            .collect();
        let count = stations.len();
        let cost = |a: usize, b: usize| -> f32 {
            let along = match (&searches[a], snapped[b]) {
                (Some(search), Some(node)) => search.best[node as usize],
                _ => f32::INFINITY,
            };
            if along.is_finite() {
                along
            } else {
                NO_TRACK * distance(stations[a].1, stations[b].1)
            }
        };

        // Det minste treet som binder stasjonene sammen (Prim).
        let mut linked = vec![false; count];
        let mut best = vec![(f32::INFINITY, usize::MAX); count];
        let mut neighbors: Vec<Vec<(usize, f32)>> = vec![Vec::new(); count];
        best[0].0 = 0.0;
        for _ in 0..count {
            let next = (0..count)
                .filter(|&station| !linked[station])
                .min_by(|&a, &b| best[a].0.total_cmp(&best[b].0))?;
            linked[next] = true;
            let (weight, from) = best[next];
            if from != usize::MAX {
                neighbors[next].push((from, weight));
                neighbors[from].push((next, weight));
            }
            for other in 0..count {
                if !linked[other] {
                    let weight = cost(next, other);
                    if weight < best[other].0 {
                        best[other] = (weight, next);
                    }
                }
            }
        }

        // Den lengste veien gjennom treet: lengst fra en vilkårlig stasjon,
        // og så lengst derfra.
        let (start, _) = farthest(&neighbors, 0);
        let (end, came_from) = farthest(&neighbors, start);
        let mut order = vec![end];
        while let Some(&last) = order.last()
            && last != start
        {
            order.push(came_from[last]);
        }
        order.reverse();

        // Streken følger sporet mellom stasjonene, og luftlinjen der det
        // ikke finnes spor. En stasjon ligger på punktet nærmest den på
        // sporet, så toget ikke tar en sving innom.
        let on_track = |station: usize| {
            snapped[station].map_or(stations[station].1, |node| graph.points[node as usize])
        };
        let mut path = vec![on_track(order[0])];
        let mut along_at = vec![0usize];
        for pair in order.windows(2) {
            let [a, b] = [pair[0], pair[1]];
            let leg = match (&searches[a], snapped[b]) {
                (Some(search), Some(node)) => search.path_to(node),
                _ => None,
            };
            if let Some(leg) = &leg {
                path.extend(leg.iter().map(|&node| graph.points[node as usize]));
            }
            if leg.is_none() {
                path.push(on_track(b));
            }
            along_at.push(path.len() - 1);
        }
        let travelled = travelled(&path);
        let stops = order
            .iter()
            .zip(along_at)
            .map(|(&station, index)| Stop {
                feature: stations[station].0,
                along: travelled[index],
            })
            .collect();
        Some(Self {
            path,
            travelled,
            stops,
            behind: Vec::new(),
        })
    }

    /// Reisen på et brett, hvis brettet har en. Et brett med en rute reiser
    /// langs `route`, innom stedene eller gjennom flatene på brettet, som
    /// kommunene. `map` er kartet brettet ligger på. Et brett med stasjoner
    /// som alle ligger på samme bane, reiser langs den.
    pub fn for_board(
        pack: &Pack,
        board: usize,
        route: Option<&[[f32; 2]]>,
        map: &LoadedMap,
    ) -> Option<Self> {
        let board = pack.boards.get(board)?;
        let level = pack.levels.get(board.level as usize)?;
        if level.lines {
            return None;
        }
        if level.backdrop.is_none() {
            let journey = Self::through_areas(route?.to_vec(), &board.features, |point| {
                pack.feature_of(board.level, map.unit_at(point)?)
            });
            return (journey.stops.len() >= 2).then_some(journey);
        }
        let anchors = pack
            .maps
            .get(board.map as usize)?
            .anchors
            .get(board.level as usize)?;
        let stations: Vec<(u32, [f32; 2])> = board
            .features
            .iter()
            .map(|&feature| Some((feature, *anchors.get(feature as usize)?)))
            .collect::<Option<_>>()?;
        let journey = match (board.section, route) {
            (Section::Route, Some(route)) => Self::along(route.to_vec(), stations),
            (Section::Route, None) => return None,
            _ => {
                let (lines_level, line) =
                    shared_line(pack, board.features.as_slice(), board.level)?;
                let lines = LoadedLines::from_pack(pack, board.map as usize, lines_level)?;
                Self::by_rail(lines.features.get(line as usize)?, &stations)?
            }
        };
        (journey.stops.len() >= 2).then_some(journey)
    }

    /// Om brettet kan spilles som en reise. Raskere enn å lage den.
    pub fn possible(pack: &Pack, board: usize) -> bool {
        let Some(board) = pack.boards.get(board) else {
            return false;
        };
        let Some(level) = pack.levels.get(board.level as usize) else {
            return false;
        };
        // En rute går gjennom kommunene og forbi stedene.
        !level.lines
            && (board.section == Section::Route
                || level.backdrop.is_some()
                    && shared_line(pack, &board.features, board.level).is_some())
    }

    /// Delen av reisen en runde spiller: høyst `count` strekninger. Med
    /// `anywhere` begynner den et tilfeldig sted og går i tilfeldig retning,
    /// ellers fra starten.
    pub fn trip(self, count: Option<usize>, seed: u64, anywhere: bool) -> Self {
        let mut rng = Rng::new(seed);
        let mut journey = if anywhere && rng.next_u64() & 1 == 1 {
            self.reversed()
        } else {
            self
        };
        let legs = journey.stops.len() - 1;
        let wanted = count.unwrap_or(legs).clamp(1, legs);
        if wanted < legs {
            let first = match anywhere {
                true => (rng.next_u64() % (legs - wanted + 1) as u64) as usize,
                false => 0,
            };
            journey = journey.window(first, wanted + 1);
        }
        journey
    }

    /// Reisen innom akkurat disse stoppene, i den rekkefølgen, fra det første
    /// til det siste. Rekkefølgen sier hvilken vei den går. Gir `None` når
    /// stoppene ikke kommer slik i noen av retningene.
    pub fn through(self, stops: &[u32]) -> Option<Self> {
        let places = |journey: &Self| -> Option<Vec<usize>> {
            let place = |feature: &u32| {
                let mut on_journey = journey.stops.iter();
                on_journey.position(|stop| stop.feature == *feature)
            };
            let places: Vec<usize> = stops.iter().map(place).collect::<Option<_>>()?;
            places
                .windows(2)
                .all(|pair| pair[0] < pair[1])
                .then_some(places)
        };
        let (journey, places) = match places(&self) {
            Some(places) => (self, places),
            None => {
                let turned = self.reversed();
                let places = places(&turned)?;
                (turned, places)
            }
        };
        let &[first, .., last] = places.as_slice() else {
            return None;
        };
        let mut journey = journey.window(first, last - first + 1);
        journey.stops.retain(|stop| stops.contains(&stop.feature));
        Some(journey)
    }

    fn reversed(&self) -> Self {
        let total = self.length();
        let path: Vec<[f32; 2]> = self.path.iter().rev().copied().collect();
        Self {
            travelled: travelled(&path),
            path,
            stops: self
                .stops
                .iter()
                .rev()
                .map(|stop| Stop {
                    feature: stop.feature,
                    along: total - stop.along,
                })
                .collect(),
            behind: Vec::new(),
        }
    }

    /// Stoppene fra `first` og `count` videre, med streken mellom dem.
    fn window(&self, first: usize, count: usize) -> Self {
        let stops = &self.stops[first..first + count];
        let (from, to) = (stops[0].along, stops[count - 1].along);
        let path = self.stretch(from, to);
        Self {
            travelled: travelled(&path),
            path,
            stops: stops
                .iter()
                .map(|stop| Stop {
                    feature: stop.feature,
                    along: stop.along - from,
                })
                .collect(),
            behind: self.stops[..first]
                .iter()
                .map(|stop| stop.feature)
                .collect(),
        }
    }

    /// Avstanden fra `at` til streken, og hvor langt langs den spilleren er.
    pub fn locate(&self, at: [f32; 2]) -> (f32, f32) {
        closest(&self.path, &self.travelled, at)
    }

    pub fn length(&self) -> f32 {
        self.travelled.last().copied().unwrap_or(0.0)
    }

    pub fn features(&self) -> Vec<u32> {
        self.stops.iter().map(|stop| stop.feature).collect()
    }

    /// Punktet `along` kartenheter fra starten, langs streken.
    pub fn point_at(&self, along: f32) -> [f32; 2] {
        let Some(&first) = self.path.first() else {
            return [0.0, 0.0];
        };
        let index = self.travelled.partition_point(|&at| at <= along);
        if index == 0 {
            return first;
        }
        if index >= self.path.len() {
            return *self.path.last().unwrap_or(&first);
        }
        let (a, b) = (self.path[index - 1], self.path[index]);
        let span = self.travelled[index] - self.travelled[index - 1];
        let t = if span > 0.0 {
            (along - self.travelled[index - 1]) / span
        } else {
            0.0
        };
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
    }

    /// Streken mellom to punkter på reisen, til å tegne den.
    pub fn stretch(&self, from: f32, to: f32) -> Vec<[f32; 2]> {
        let mut line = vec![self.point_at(from)];
        line.extend(
            self.path
                .iter()
                .zip(&self.travelled)
                .filter(|&(_, &along)| along > from && along < to)
                .map(|(&point, _)| point),
        );
        line.push(self.point_at(to));
        line
    }
}

/// Finner ut hvor på reisen spilleren er, og hvilken vei det går, fra
/// posisjonen til enheten. Spilleren må være i bevegelse langs streken før
/// retningen er kjent. En reise som fortsetter, har retningen fra før.
pub struct Locator {
    journey: Journey,
    /// Hvor mange stopp det er svart på, når reisen fortsetter.
    answered: Option<usize>,
    /// Der langs streken den første posisjonen på den var.
    first: Option<f32>,
}

/// Det [`Locator`] vet så langt.
#[derive(Clone, Debug, PartialEq)]
pub enum Located {
    /// Posisjonen er så mange meter fra streken.
    Away(f32),
    /// På streken, men ikke flyttet seg langt nok til å vise retningen.
    Still,
    /// Forbi det siste stoppet. Det er ikke noe neste å spørre om.
    Past,
    /// Reisen herfra: fra stoppet spilleren sist passerte, i retningen det
    /// går, til enden.
    Ready(Journey),
}

impl Locator {
    pub fn new(journey: Journey) -> Self {
        Self {
            journey,
            answered: None,
            first: None,
        }
    }

    /// Finner ut hvor på en halvferdig reise spilleren er nå. Den går i
    /// riktig retning, og det er svart på de første `answered` stoppene etter
    /// starten. Stoppene spilleren har passert siden, faller ut av reisen.
    pub fn onward(journey: Journey, answered: usize) -> Self {
        Self {
            journey,
            answered: Some(answered),
            first: None,
        }
    }

    /// En ny posisjon, i kartenheter.
    pub fn feed(&mut self, at: [f32; 2]) -> Located {
        let (away, along) = self.journey.locate(at);
        if away > OFF_ROUTE {
            self.first = None;
            return Located::Away(away);
        }
        if let Some(answered) = self.answered {
            let reached = self
                .journey
                .stops
                .iter()
                .rposition(|stop| stop.along - ARRIVED <= along)
                .unwrap_or(0);
            if reached + 1 >= self.journey.stops.len() {
                return Located::Past;
            }
            let mut journey = self.journey.clone();
            if reached > answered {
                journey.stops.drain(answered..reached);
            }
            return Located::Ready(journey);
        }
        let moved = along - *self.first.get_or_insert(along);
        if moved.abs() < UNDER_WAY {
            return Located::Still;
        }
        let (journey, along) = if moved < 0.0 {
            (self.journey.reversed(), self.journey.length() - along)
        } else {
            (self.journey.clone(), along)
        };
        let stops = journey.stops.len();
        let behind = journey
            .stops
            .iter()
            .rposition(|stop| stop.along <= along)
            .unwrap_or(0);
        if behind + 1 >= stops {
            return Located::Past;
        }
        Located::Ready(journey.window(behind, stops - behind))
    }
}

/// Linjen alle forekomstene på et punktnivå ligger på, som banen alle
/// stasjonene på et brett hører til. Gir linjenivået og forekomsten på det.
fn shared_line(pack: &Pack, features: &[u32], level: u32) -> Option<(u32, u32)> {
    let points = &pack.levels.get(level as usize)?.features;
    let first = points.get(*features.first()? as usize)?;
    pack.levels
        .iter()
        .enumerate()
        .filter(|(_, level)| level.lines)
        .find_map(|(index, lines)| {
            first.facts.within.iter().find_map(|name| {
                let line = lines
                    .features
                    .iter()
                    .position(|line| &line.names.nb == name)?;
                let shared = features.iter().all(|&feature| {
                    points
                        .get(feature as usize)
                        .is_some_and(|point| point.facts.within.contains(name))
                });
                shared.then_some((index as u32, line as u32))
            })
        })
}

fn distance(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn travelled(path: &[[f32; 2]]) -> Vec<f32> {
    let mut total = 0.0;
    let mut travelled = Vec::with_capacity(path.len());
    for (index, &point) in path.iter().enumerate() {
        if index > 0 {
            total += distance(path[index - 1], point);
        }
        travelled.push(total);
    }
    travelled
}

/// Hvor langt langs streken punktet nærmest `at` ligger.
fn nearest(path: &[[f32; 2]], travelled: &[f32], at: [f32; 2]) -> f32 {
    closest(path, travelled, at).1
}

/// Avstanden fra `at` til streken, og hvor langt langs den punktet nærmest
/// `at` ligger.
fn closest(path: &[[f32; 2]], travelled: &[f32], at: [f32; 2]) -> (f32, f32) {
    let mut best = (f32::INFINITY, 0.0);
    for (index, pair) in path.windows(2).enumerate() {
        let [a, b] = [pair[0], pair[1]];
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let length = dx * dx + dy * dy;
        let t = if length > 0.0 {
            (((at[0] - a[0]) * dx + (at[1] - a[1]) * dy) / length).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let point = [a[0] + dx * t, a[1] + dy * t];
        let away = distance(point, at);
        if away < best.0 {
            best = (away, travelled[index] + t * length.sqrt());
        }
    }
    if path.len() == 1 {
        best = (distance(path[0], at), 0.0);
    }
    best
}

/// Den lengst borte i treet fra `from`, og hvem hver ble nådd fra.
fn farthest(neighbors: &[Vec<(usize, f32)>], from: usize) -> (usize, Vec<usize>) {
    let mut reach = vec![f32::NAN; neighbors.len()];
    let mut came_from = vec![usize::MAX; neighbors.len()];
    reach[from] = 0.0;
    let mut stack = vec![from];
    while let Some(node) = stack.pop() {
        for &(next, weight) in &neighbors[node] {
            if reach[next].is_nan() {
                reach[next] = reach[node] + weight;
                came_from[next] = node;
                stack.push(next);
            }
        }
    }
    let end = (0..neighbors.len())
        .filter(|&node| !reach[node].is_nan())
        .max_by(|&a, &b| reach[a].total_cmp(&reach[b]))
        .unwrap_or(from);
    (end, came_from)
}

/// Sporet som en graf: hvert punkt er en node, og naboer langs en del er
/// koblet. Endene av en del kobles til punktet nærmest dem på andre deler.
struct Track {
    points: Vec<[f32; 2]>,
    edges: Vec<Vec<(u32, f32)>>,
}

struct Search {
    best: Vec<f32>,
    came_from: Vec<u32>,
    source: u32,
}

impl Search {
    /// Nodene fra kilden til `target`, uten kilden.
    fn path_to(&self, target: u32) -> Option<Vec<u32>> {
        if !self.best[target as usize].is_finite() {
            return None;
        }
        let mut nodes = Vec::new();
        let mut node = target;
        while node != self.source {
            nodes.push(node);
            node = self.came_from[node as usize];
        }
        nodes.reverse();
        Some(nodes)
    }
}

impl Track {
    fn new(parts: &[Vec<[f32; 2]>]) -> Self {
        let mut points = Vec::new();
        let mut edges: Vec<Vec<(u32, f32)>> = Vec::new();
        let mut part_of = Vec::new();
        let mut ends = Vec::new();
        for (part_index, part) in parts.iter().enumerate() {
            let first = points.len() as u32;
            for (index, &point) in part.iter().enumerate() {
                points.push(point);
                part_of.push(part_index);
                edges.push(Vec::new());
                if index > 0 {
                    let (a, b) = (first + index as u32 - 1, first + index as u32);
                    let length = distance(part[index - 1], point);
                    edges[a as usize].push((b, length));
                    edges[b as usize].push((a, length));
                }
            }
            if !part.is_empty() {
                ends.push(first);
                ends.push(first + part.len() as u32 - 1);
            }
        }
        for end in ends {
            let at = points[end as usize];
            let closest = (0..points.len())
                .filter(|&other| part_of[other] != part_of[end as usize])
                .map(|other| (other, distance(points[other], at)))
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((other, length)) = closest
                && length <= GAP
            {
                edges[end as usize].push((other as u32, length));
                edges[other].push((end, length));
            }
        }
        Self { points, edges }
    }

    /// Punktet på sporet nærmest `at`.
    fn snap(&self, at: [f32; 2]) -> Option<u32> {
        let (node, away) = self
            .points
            .iter()
            .enumerate()
            .map(|(node, &point)| (node as u32, distance(point, at)))
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        (away <= OFF_TRACK).then_some(node)
    }

    /// Korteste vei langs sporet fra `source` til alle punktene (Dijkstra).
    fn search(&self, source: u32) -> Search {
        let mut best = vec![f32::INFINITY; self.points.len()];
        let mut came_from = vec![u32::MAX; self.points.len()];
        best[source as usize] = 0.0;
        // Avstandene sorteres som heltall i centimeter.
        let mut queue = BinaryHeap::new();
        queue.push(Reverse((0u64, source)));
        while let Some(Reverse((cost, node))) = queue.pop() {
            let cost = cost as f32 / 100.0;
            if cost > best[node as usize] + 0.01 {
                continue;
            }
            for &(next, length) in &self.edges[node as usize] {
                let total = best[node as usize] + length;
                if total < best[next as usize] {
                    best[next as usize] = total;
                    came_from[next as usize] = node;
                    queue.push(Reverse(((total * 100.0) as u64, next)));
                }
            }
        }
        Search {
            best,
            came_from,
            source,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stops_along_a_route_come_in_the_order_they_are_passed() {
        let path = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]];
        let journey = Journey::along(path, [(7, [10.5, 8.0]), (3, [1.0, 0.5]), (5, [9.0, 0.0])]);
        assert_eq!(journey.features(), vec![3, 5, 7]);
        assert_eq!(journey.length(), 20.0);
        assert_eq!(journey.point_at(15.0), [10.0, 5.0]);
    }

    #[test]
    fn a_road_enters_each_area_once_in_the_order_it_meets_them() {
        // Tre flater etter hverandre langs x, og veien går tilbake inn i den
        // første. Flate 9 er ikke på brettet.
        let path = vec![[0.0, 0.0], [2500.0, 0.0], [500.0, 0.0]];
        let area_at = |[x, _]: [f32; 2]| match x {
            x if x < 1000.0 => Some(4),
            x if x < 1500.0 => Some(9),
            x if x < 2000.0 => Some(2),
            _ => Some(6),
        };
        let journey = Journey::through_areas(path, &[2, 4, 6], area_at);
        assert_eq!(journey.features(), vec![4, 2, 6]);
        assert_eq!(journey.stops[1].along, 1600.0);
    }

    #[test]
    fn a_railway_follows_the_track_and_leaves_out_branches() {
        // Et spor som går rundt en vik, i to deler som møtes, og en
        // sidelinje fra midten. Luftlinjen over viken er kortere enn sporet.
        let main = vec![[0.0, 0.0], [0.0, 10_000.0], [5_000.0, 10_000.0]];
        let rest = vec![[5_000.0, 10_000.0], [10_000.0, 10_000.0], [10_000.0, 0.0]];
        let branch = vec![[5_000.0, 10_000.0], [5_000.0, 20_000.0]];
        let stations = [
            (0, [10_000.0, 0.0]),
            (1, [0.0, 0.0]),
            (2, [0.0, 10_000.0]),
            (3, [10_000.0, 10_000.0]),
            (4, [5_000.0, 11_000.0]),
            (5, [5_100.0, 20_000.0]),
        ];
        let journey = Journey::by_rail(&[main, rest, branch], &stations).unwrap();
        let mut order = journey.features();
        if order[0] != 1 {
            order.reverse();
        }
        // Sidelinjen til stasjon 5 er kortere enn resten av sporet.
        assert_eq!(order, vec![1, 2, 4, 3, 0]);
        // Langs sporet, ikke over viken.
        assert!(
            (journey.length() - 30_000.0).abs() < 1.0,
            "{}",
            journey.length()
        );
        // Avstanden er målt langs sporet, ikke over viken.
        let stops: Vec<f32> = journey.stops.iter().map(|stop| stop.along).collect();
        assert!(stops.windows(2).all(|pair| pair[0] < pair[1]), "{stops:?}");
    }

    #[test]
    fn the_locator_waits_for_movement_and_starts_at_the_stop_behind() {
        let path = vec![[0.0, 0.0], [10_000.0, 0.0]];
        let journey = Journey::along(path, (0..6).map(|stop| (stop, [stop as f32 * 2000.0, 0.0])));
        let mut locator = Locator::new(journey);
        assert_eq!(locator.feed([5000.0, 4000.0]), Located::Away(4000.0));
        assert_eq!(locator.feed([5000.0, 50.0]), Located::Still);
        assert_eq!(locator.feed([5100.0, 0.0]), Located::Still);
        // Mot null: stopp 3 ligger bak, så reisen går 3, 2, 1, 0.
        let Located::Ready(trip) = locator.feed([4700.0, 0.0]) else {
            panic!("retningen burde vært kjent");
        };
        assert_eq!(trip.features(), vec![3, 2, 1, 0]);
        assert_eq!(trip.behind, vec![5, 4]);
        let (away, along) = trip.locate([4700.0, 0.0]);
        assert!(away < 1.0 && (along - 1300.0).abs() < 1.0, "{along}");

        let mut end = Locator::new(Journey::along(
            vec![[0.0, 0.0], [10_000.0, 0.0]],
            (0..6).map(|stop| (stop, [stop as f32 * 2000.0, 0.0])),
        ));
        end.feed([9800.0, 0.0]);
        assert_eq!(end.feed([10_000.0, 0.0]), Located::Past);
    }

    #[test]
    fn a_journey_goes_on_from_the_stop_the_player_has_come_to() {
        let path = vec![[0.0, 0.0], [10_000.0, 0.0]];
        let journey = Journey::along(path, (0..6).map(|stop| (stop, [stop as f32 * 2000.0, 0.0])));
        // Mot null, fra stopp 4. Rekkefølgen sier hvilken vei det går.
        let trip = journey.clone().through(&[4, 3, 2, 1, 0]).unwrap();
        assert_eq!(
            (trip.features(), trip.length()),
            (vec![4, 3, 2, 1, 0], 8000.0)
        );
        assert_eq!(trip.behind, vec![5]);
        assert!(journey.clone().through(&[4, 1, 2]).is_none());
        assert!(journey.clone().through(&[4, 9]).is_none());
        assert!(journey.clone().through(&[4]).is_none());

        // Det er svart på stopp 3.
        let located = |x: f32, y: f32| Locator::onward(trip.clone(), 1).feed([x, y]);
        assert_eq!(located(5000.0, 4000.0), Located::Away(4000.0));
        // Spilleren er ikke kommet til stopp 2, og har ikke passert noe.
        assert_eq!(located(5000.0, 0.0), Located::Ready(trip.clone()));
        assert_eq!(located(7000.0, 0.0), Located::Ready(trip.clone()));
        // Stopp 2 er passert, og det spørres om stopp 1 etter det.
        let Located::Ready(rest) = located(3000.0, 0.0) else {
            panic!("reisen burde fortsatt");
        };
        assert_eq!(rest.features(), vec![4, 2, 1, 0]);
        assert_eq!(rest.stops[1].along, 4000.0);
        // En reise som har mistet et stopp, kan også fortsette.
        assert_eq!(journey.through(&rest.features()), Some(rest));
        assert_eq!(located(100.0, 0.0), Located::Past);
    }

    #[test]
    fn a_trip_is_a_window_of_the_journey_and_may_turn() {
        let path = vec![[0.0, 0.0], [100.0, 0.0]];
        let journey = Journey::along(path, (0..11).map(|stop| (stop, [stop as f32 * 10.0, 0.0])));
        for seed in 0..20 {
            let trip = journey.clone().trip(Some(3), seed, true);
            assert_eq!(trip.stops.len(), 4);
            assert_eq!(trip.stops[0].along, 0.0);
            assert!((trip.length() - 30.0).abs() < 1e-3);
            let features = trip.features();
            // Stoppene før delen er passert.
            assert!(trip.behind.iter().all(|stop| {
                (*stop as i32 - features[0] as i32).signum()
                    == -(features[1] as i32 - features[0] as i32).signum()
            }));
            let step = features[1] as i32 - features[0] as i32;
            assert!(step == 1 || step == -1);
            assert!(
                features
                    .windows(2)
                    .all(|pair| pair[1] as i32 - pair[0] as i32 == step)
            );
        }
        let whole = journey.clone().trip(None, 1, false);
        assert_eq!(whole.features(), journey.features());
        // En planlagt rute begynner der den er planlagt fra.
        let start = journey.clone().trip(Some(3), 5, false);
        assert_eq!(start.features(), vec![0, 1, 2, 3]);
    }
}
