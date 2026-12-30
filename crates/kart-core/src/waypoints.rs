//! Stoppene langs en vei: byene, tettstedene og severdighetene veien går
//! forbi, og mindre steder der det ellers er langt mellom stoppene. Nær en by
//! er et stopp et tettsted, men på en lang og tom strekning er det plassen
//! folk som kjører der kjenner, som Bjorli mellom Lesja og Åndalsnes.

use crate::pack::{Feature, Pack};
use crate::route::Route;

/// Et sted ligger langs veien når det er nærmere enn dette, i meter. En større
/// by kan ligge lenger unna, se [`reach`].
const NEAR_ROAD: f32 = 2500.0;
/// En by med minst så mange innbyggere er stor nok til å ligge lenger unna.
const LARGE_TOWN: u32 = 5000;
/// Hvor mange meter lenger unna en by på 1000 innbyggere kunne ligget. Det er
/// omtrent radien i den, og radien følger roten av folketallet.
const TOWN_RADIUS: f32 = 400.0;
/// Ingen by ligger langs veien når den er lenger unna enn dette, i meter.
const FARTHEST: f32 = 5000.0;
/// En severdighet nærmere et annet stopp enn dette, i meter langs veien,
/// faller bort. Hvilken av dem som kommer først, er ikke noe å gjette på.
const LANDMARK_APART: f32 = 2000.0;
/// Er det lenger enn dette mellom to stopp, i meter, fylles strekningen med
/// mindre steder.
const LONG_GAP: f32 = 17_000.0;
/// Er det bare lite kjente steder å fylle med, må strekningen være lenger enn
/// dette, og lite kjent er mindre enn [`OBSCURE`].
const EMPTY_GAP: f32 = 30_000.0;
const OBSCURE: u8 = 5;
/// En severdighet nærmere enn dette, i meter langs veien, ligger i byen ruten
/// går fra eller til, og er ikke noe en kjører forbi.
const LEAVING_TOWN: f32 = 8000.0;
/// Et mindre sted ligger minst så langt fra stoppene på hver side, i meter.
const SMALL_APART: f32 = 4000.0;
/// Hvor mye av kjentheten et mindre sted taper per kilometer det ligger fra
/// veien.
const LOST_PER_KM: f32 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// Stedet ruten går fra eller til. Det er alltid et stopp.
    End,
    /// En by eller et tettsted. Det er et stopp når veien går forbi.
    Town,
    Landmark,
    /// Et mindre sted, og hvor kjent det er. Det er bare et stopp når det
    /// fyller en lang strekning.
    Small(u8),
}

impl Kind {
    fn of(feature: &Feature) -> Self {
        match (&feature.facts.story, feature.facts.known) {
            (Some(_), _) => Self::Landmark,
            (None, Some(known)) => Self::Small(known),
            (None, None) => Self::Town,
        }
    }
}

/// Hvor langt fra veien et sted kan ligge, i meter. Punktet til et sted er
/// midt i det, og hovedveien går gjerne utenom en by. Hamar ligger 2,5 km fra
/// E6, men er byen folk som kjører der kjenner.
fn reach(kind: Kind, population: Option<u32>) -> f32 {
    match (kind, population) {
        (Kind::Town, Some(people)) if people >= LARGE_TOWN => {
            (NEAR_ROAD + TOWN_RADIUS * (people as f32 / 1000.0).sqrt()).min(FARTHEST)
        }
        _ => NEAR_ROAD,
    }
}

#[derive(Clone, Copy, Debug)]
struct Candidate<'a> {
    feature: u32,
    name: &'a str,
    kind: Kind,
    /// Avstanden fra veien, og hvor langt langs den stedet ligger, i meter.
    away: f32,
    along: f32,
}

/// Stoppene langs `route` i den rekkefølgen de kommer, som forekomster på
/// `level`. `from` og `to` er stedene ruten går mellom.
pub fn along(pack: &Pack, map: usize, level: usize, route: &Route, ends: [u32; 2]) -> Vec<u32> {
    let (Some(level_features), Some(anchors)) = (
        pack.levels.get(level).map(|level| &level.features),
        pack.maps.get(map).and_then(|map| map.anchors.get(level)),
    ) else {
        return Vec::new();
    };
    // De fleste stedene ligger langt fra ruten, og måles ikke mot den.
    let mut frame = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for &[x, y] in &route.points {
        frame = [
            frame[0].min(x - FARTHEST),
            frame[1].min(y - FARTHEST),
            frame[2].max(x + FARTHEST),
            frame[3].max(y + FARTHEST),
        ];
    }
    let candidates = level_features
        .iter()
        .zip(anchors)
        .enumerate()
        .filter_map(|(index, (feature, &at))| {
            let end = ends.contains(&(index as u32));
            let framed =
                (frame[0]..=frame[2]).contains(&at[0]) && (frame[1]..=frame[3]).contains(&at[1]);
            if !end && !framed {
                return None;
            }
            let (away, along) = route.nearest(at);
            let kind = if end { Kind::End } else { Kind::of(feature) };
            (end || away <= reach(kind, feature.facts.population)).then(|| Candidate {
                feature: index as u32,
                name: &feature.names.nb,
                kind,
                away,
                along,
            })
        })
        .collect();
    choose(between(candidates, ends))
}

/// Stedene mellom endene. En ende kan ligge et stykke fra veien, som
/// Trolltunga, og da kan et sted ved veien ligge før den eller etter den.
/// Reisen går fra og til endene, så de andre stedene der er ikke med.
fn between(mut candidates: Vec<Candidate>, ends: [u32; 2]) -> Vec<Candidate> {
    let [from, to] = ends.map(|end| {
        candidates
            .iter()
            .find(|candidate| candidate.feature == end)
            .map(|candidate| candidate.along)
    });
    let (Some(from), Some(to)) = (from, to) else {
        return Vec::new();
    };
    candidates.retain(|candidate| {
        candidate.kind == Kind::End || (candidate.along > from && candidate.along < to)
    });
    candidates
}

fn choose(mut candidates: Vec<Candidate>) -> Vec<u32> {
    candidates.sort_by(|a, b| a.along.total_cmp(&b.along));
    let mut stops: Vec<Candidate> = candidates
        .iter()
        .copied()
        .filter(|candidate| match candidate.kind {
            Kind::End => true,
            Kind::Town => candidate.away <= NEAR_ROAD,
            _ => false,
        })
        .collect();
    for candidate in &candidates {
        let apart = stops.iter().all(|stop| {
            let least = match stop.kind {
                Kind::End => LEAVING_TOWN,
                _ => LANDMARK_APART,
            };
            (stop.along - candidate.along).abs() >= least
        });
        if candidate.kind == Kind::Landmark && apart {
            stops.push(*candidate);
        }
    }
    // En større by et stykke unna viker for en severdighet ved veien, som
    // Ski for Tusenfryd.
    for candidate in &candidates {
        let apart = stops.iter().all(|stop| {
            stop.kind != Kind::Landmark || (stop.along - candidate.along).abs() >= LANDMARK_APART
        });
        if candidate.kind == Kind::Town && candidate.away > NEAR_ROAD && apart {
            stops.push(*candidate);
        }
    }
    stops.sort_by(|a, b| a.along.total_cmp(&b.along));

    // Hver lange strekning deles av det best kjente stedet på den, og så ses
    // de to delene på hver for seg.
    let mut index = 0;
    while index + 1 < stops.len() {
        let (from, to) = (stops[index].along, stops[index + 1].along);
        let best = candidates
            .iter()
            .filter(|place| place.along - from >= SMALL_APART && to - place.along >= SMALL_APART)
            .filter(|place| stops.iter().all(|stop| stop.name != place.name))
            .filter_map(|place| match place.kind {
                Kind::Small(known) => {
                    let least = if known < OBSCURE { EMPTY_GAP } else { LONG_GAP };
                    if to - from <= least {
                        return None;
                    }
                    let score = f32::from(known) - LOST_PER_KM * place.away / 1000.0;
                    Some((score, *place))
                }
                _ => None,
            })
            .max_by(|a, b| a.0.total_cmp(&b.0));
        match best {
            Some((_, place)) => stops.insert(index + 1, place),
            None => index += 1,
        }
    }
    stops.into_iter().map(|stop| stop.feature).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(feature: u32, name: &'static str, kind: Kind, km: f32) -> Candidate<'static> {
        Candidate {
            feature,
            name,
            kind,
            away: 0.0,
            along: km * 1000.0,
        }
    }

    #[test]
    fn a_long_gap_is_filled_with_the_best_known_places() {
        let stops = choose(vec![
            at(0, "Lesja", Kind::End, 0.0),
            at(1, "Åndalsnes", Kind::End, 40.0),
            at(2, "Bjorli", Kind::Small(10), 20.0),
            // Like ved Bjorli, og mindre kjent.
            at(3, "Øverdalen", Kind::Small(5), 22.0),
            at(4, "Verma", Kind::Small(8), 30.0),
        ]);
        assert_eq!(stops, vec![0, 2, 4, 1]);
    }

    #[test]
    fn small_places_stay_out_where_the_towns_are_close() {
        let stops = choose(vec![
            at(0, "Oslo", Kind::End, 0.0),
            at(1, "Strømmen", Kind::Town, 14.0),
            at(2, "Kløfta", Kind::End, 28.0),
            at(3, "Berger", Kind::Small(20), 7.0),
        ]);
        assert_eq!(stops, vec![0, 1, 2]);
    }

    #[test]
    fn a_landmark_is_a_stop_unless_it_is_on_top_of_another() {
        let stops = choose(vec![
            at(0, "Lillehammer", Kind::End, 0.0),
            at(4, "Maihaugen", Kind::Landmark, 3.0),
            at(5, "Fåberg", Kind::Town, 7.0),
            at(1, "Hunderfossen", Kind::Landmark, 14.0),
            at(2, "Tretten", Kind::Town, 28.0),
            at(3, "Tretten bru", Kind::Landmark, 27.5),
            at(6, "Dombås", Kind::End, 40.0),
        ]);
        // Maihaugen ligger i byen reisen begynner i.
        assert_eq!(stops, vec![0, 5, 1, 2, 6]);
    }

    #[test]
    fn a_little_known_place_only_fills_a_very_long_gap() {
        let between = |km: f32| {
            choose(vec![
                at(0, "Karasjok", Kind::End, 0.0),
                at(1, "Tana bru", Kind::End, km),
                at(2, "Laksjok", Kind::Small(1), 12.0),
            ])
        };
        assert_eq!(between(25.0), vec![0, 1]);
        assert_eq!(between(35.0), vec![0, 2, 1]);
    }

    #[test]
    fn a_place_far_from_the_road_loses_to_one_beside_it() {
        let mut far = at(2, "Borte", Kind::Small(10), 9.0);
        far.away = 2400.0;
        let stops = choose(vec![
            at(0, "A", Kind::End, 0.0),
            at(1, "B", Kind::End, 18.0),
            far,
            at(3, "Nær", Kind::Small(6), 9.0),
        ]);
        assert_eq!(stops, vec![0, 3, 1]);
    }

    #[test]
    fn a_larger_town_may_lie_farther_from_the_road() {
        let town = |people| reach(Kind::Town, people);
        assert_eq!(town(None), NEAR_ROAD);
        assert_eq!(town(Some(LARGE_TOWN - 1)), NEAR_ROAD);
        assert!(town(Some(16_000)) > 4000.0);
        assert!(town(Some(28_000)) > town(Some(16_000)));
        assert_eq!(town(Some(700_000)), FARTHEST);
        // En severdighet og et mindre sted må ligge ved veien.
        assert_eq!(reach(Kind::Landmark, Some(28_000)), NEAR_ROAD);
        assert_eq!(reach(Kind::Small(20), Some(28_000)), NEAR_ROAD);
    }

    #[test]
    fn a_town_away_from_the_road_gives_way_to_a_landmark_beside_it() {
        let far = |feature, name, km| Candidate {
            away: 3900.0,
            ..at(feature, name, Kind::Town, km)
        };
        let stops = choose(vec![
            at(0, "Oslo", Kind::End, 0.0),
            at(1, "Tusenfryd", Kind::Landmark, 23.0),
            far(2, "Ski", 24.0),
            far(3, "Moss", 59.0),
            at(4, "Fredrikstad", Kind::End, 90.0),
        ]);
        assert_eq!(stops, vec![0, 1, 3, 4]);
    }

    #[test]
    fn a_route_starts_and_stops_at_its_ends() {
        let places = vec![
            at(0, "Tyssedal", Kind::Town, 0.0),
            at(1, "Trolltunga", Kind::End, 1.0),
            at(2, "Odda", Kind::Town, 7.0),
            at(3, "Bergen", Kind::End, 90.0),
            at(4, "Laksevåg", Kind::Town, 92.0),
        ];
        assert_eq!(choose(between(places, [1, 3])), vec![1, 2, 3]);
    }

    #[test]
    fn the_same_name_does_not_come_twice() {
        let stops = choose(vec![
            at(0, "Sel", Kind::End, 0.0),
            at(1, "Dovre", Kind::End, 20.0),
            at(2, "Sel", Kind::Small(9), 10.0),
        ]);
        assert_eq!(stops, vec![0, 1]);
    }
}
