//! Stoppene langs en vei: byene, tettstedene og severdighetene veien går
//! forbi, og mindre steder der det ellers er langt mellom stoppene. Nær en by
//! er et stopp et tettsted, men på en lang og tom strekning er det plassen
//! folk som kjører der kjenner, som Bjorli mellom Lesja og Åndalsnes.

use crate::pack::{Feature, Pack};
use crate::route::Route;

/// Et sted ligger langs veien når det er nærmere enn dette, i meter. En større
/// by kan ligge lenger unna, se [`Spacing::reach`].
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

/// Avstandene som avgjør hva som er et stopp, i meter.
#[derive(Clone, Copy, Debug)]
struct Spacing {
    near_road: f32,
    /// Hvor mye av sin egen radius en større by får i tillegg.
    town_share: f32,
    landmark_apart: f32,
    long_gap: f32,
    empty_gap: f32,
    leaving_town: f32,
    small_apart: f32,
}

impl Spacing {
    /// Mellom to byer.
    const BETWEEN_TOWNS: Self = Self {
        near_road: NEAR_ROAD,
        town_share: 1.0,
        landmark_apart: LANDMARK_APART,
        long_gap: LONG_GAP,
        empty_gap: EMPTY_GAP,
        leaving_town: LEAVING_TOWN,
        small_apart: SMALL_APART,
    };

    /// Mellom to adresser, `meters` fra hverandre langs veien. En kort tur
    /// går gjerne gjennom én by, og da er stoppene bydelene og strøkene. De
    /// ligger tettere, og veien må gå nærmere dem. En tur på
    /// [`FULL_LENGTH`] eller mer er som mellom to byer.
    fn local(meters: f32) -> Self {
        let share = (meters / FULL_LENGTH).clamp(0.0, 1.0);
        let full = Self::BETWEEN_TOWNS;
        Self {
            near_road: full.near_road * share.max(0.5),
            town_share: (meters / TOWN_LENGTH).clamp(0.0, 1.0),
            landmark_apart: (full.landmark_apart * share).max(400.0),
            long_gap: (full.long_gap * share).max(1200.0),
            empty_gap: (full.empty_gap * share).max(2000.0),
            leaving_town: full.leaving_town * share,
            small_apart: (full.small_apart * share).max(500.0),
        }
    }

    /// Hvor langt fra veien et sted kan ligge, i meter. Punktet til et sted er
    /// midt i det, og hovedveien går gjerne utenom en by. Hamar ligger 2,5 km
    /// fra E6, men er byen folk som kjører der kjenner.
    fn reach(self, kind: Kind, population: Option<u32>) -> f32 {
        match (kind, population) {
            (Kind::Town, Some(people)) if people >= LARGE_TOWN => {
                let radius = TOWN_RADIUS * (people as f32 / 1000.0).sqrt();
                let farthest = self.farthest();
                (self.near_road + self.town_share * radius).min(farthest)
            }
            _ => self.near_road,
        }
    }

    /// Så langt fra veien kan ingen by ligge, i meter.
    fn farthest(self) -> f32 {
        self.near_road + self.town_share * (FARTHEST - NEAR_ROAD)
    }
}

/// Så lang er en tur mellom to adresser når den er like lang som en tur
/// mellom to byer, i meter.
const FULL_LENGTH: f32 = 170_000.0;
/// På en tur så lang får en større by hele radien sin, i meter. Den er like stor
/// uansett hvor langt en kjører, så den kommer inn før resten av avstandene. På
/// en kort tur er en by noen kilometer unna ikke et sted en kjører forbi.
const TOWN_LENGTH: f32 = 50_000.0;
/// Et sted ligger foran starten eller bak målet når det nærmeste punktet på
/// ruten er så nær enden av den, i meter.
const AT_END: f32 = 1.0;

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
/// `level`. `ends` er stedene ruten går mellom, eller `None` der den begynner
/// eller slutter på en adresse.
pub fn along(
    pack: &Pack,
    map: usize,
    level: usize,
    route: &Route,
    ends: [Option<u32>; 2],
) -> Vec<u32> {
    let (Some(level_features), Some(anchors)) = (
        pack.levels.get(level).map(|level| &level.features),
        pack.maps.get(map).and_then(|map| map.anchors.get(level)),
    ) else {
        return Vec::new();
    };
    let length: f32 = {
        let pairs = route.points.windows(2);
        pairs
            .map(|pair| (pair[0][0] - pair[1][0]).hypot(pair[0][1] - pair[1][1]))
            .sum()
    };
    let spacing = match ends {
        [Some(_), Some(_)] => Spacing::BETWEEN_TOWNS,
        _ => Spacing::local(length),
    };
    let farthest = spacing.farthest();
    // De fleste stedene ligger langt fra ruten, og måles ikke mot den.
    let mut frame = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for &[x, y] in &route.points {
        frame = [
            frame[0].min(x - farthest),
            frame[1].min(y - farthest),
            frame[2].max(x + farthest),
            frame[3].max(y + farthest),
        ];
    }
    let candidates = level_features
        .iter()
        .zip(anchors)
        .enumerate()
        .filter_map(|(index, (feature, &at))| {
            let end = ends.contains(&Some(index as u32));
            let framed =
                (frame[0]..=frame[2]).contains(&at[0]) && (frame[1]..=frame[3]).contains(&at[1]);
            if !end && !framed {
                return None;
            }
            let (away, along) = route.nearest(at);
            let kind = if end { Kind::End } else { Kind::of(feature) };
            (end || away <= spacing.reach(kind, feature.facts.population)).then(|| Candidate {
                feature: index as u32,
                name: &feature.names.nb,
                kind,
                away,
                along,
            })
        })
        .collect();
    choose(between(candidates, ends, length), spacing)
}

/// Stedene mellom endene. En ende kan ligge et stykke fra veien, som
/// Trolltunga, og da kan et sted ved veien ligge før den eller etter den.
/// Reisen går fra og til endene, så de andre stedene der er ikke med.
///
/// Begynner ruten på en adresse, ligger stedene bak den ved starten. Bare
/// byen den er i, er med av dem. Det samme gjelder målet.
fn between(mut candidates: Vec<Candidate>, ends: [Option<u32>; 2], length: f32) -> Vec<Candidate> {
    let mut bounds = [AT_END, length - AT_END];
    let mut towns = [None; 2];
    for (index, end) in ends.into_iter().enumerate() {
        match end {
            Some(end) => {
                let mut found = candidates.iter();
                let Some(place) = found.find(|candidate| candidate.feature == end) else {
                    return Vec::new();
                };
                bounds[index] = place.along;
            }
            None => {
                let outside = |along: f32| match index {
                    0 => along <= bounds[0],
                    _ => along >= bounds[1],
                };
                towns[index] = candidates
                    .iter()
                    .filter(|place| place.kind == Kind::Town && outside(place.along))
                    .min_by(|a, b| a.away.total_cmp(&b.away))
                    .map(|town| town.feature);
            }
        }
    }
    candidates.retain(|candidate| {
        candidate.kind == Kind::End
            || towns.contains(&Some(candidate.feature))
            || (candidate.along > bounds[0] && candidate.along < bounds[1])
    });
    candidates
}

fn choose(mut candidates: Vec<Candidate>, spacing: Spacing) -> Vec<u32> {
    candidates.sort_by(|a, b| a.along.total_cmp(&b.along));
    let mut stops: Vec<Candidate> = candidates
        .iter()
        .copied()
        .filter(|candidate| match candidate.kind {
            Kind::End => true,
            Kind::Town => candidate.away <= spacing.near_road,
            _ => false,
        })
        .collect();
    for candidate in &candidates {
        let apart = stops.iter().all(|stop| {
            let least = match stop.kind {
                Kind::End => spacing.leaving_town,
                _ => spacing.landmark_apart,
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
            stop.kind != Kind::Landmark
                || (stop.along - candidate.along).abs() >= spacing.landmark_apart
        });
        if candidate.kind == Kind::Town && candidate.away > spacing.near_road && apart {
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
            .filter(|place| {
                place.along - from >= spacing.small_apart && to - place.along >= spacing.small_apart
            })
            .filter(|place| stops.iter().all(|stop| stop.name != place.name))
            .filter_map(|place| match place.kind {
                Kind::Small(known) => {
                    let least = if known < OBSCURE {
                        spacing.empty_gap
                    } else {
                        spacing.long_gap
                    };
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

    /// Stoppene mellom to byer.
    fn chosen(places: Vec<Candidate>) -> Vec<u32> {
        choose(places, Spacing::BETWEEN_TOWNS)
    }

    #[test]
    fn a_long_gap_is_filled_with_the_best_known_places() {
        let stops = chosen(vec![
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
        let stops = chosen(vec![
            at(0, "Oslo", Kind::End, 0.0),
            at(1, "Strømmen", Kind::Town, 14.0),
            at(2, "Kløfta", Kind::End, 28.0),
            at(3, "Berger", Kind::Small(20), 7.0),
        ]);
        assert_eq!(stops, vec![0, 1, 2]);
    }

    #[test]
    fn a_landmark_is_a_stop_unless_it_is_on_top_of_another() {
        let stops = chosen(vec![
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
            chosen(vec![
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
        let stops = chosen(vec![
            at(0, "A", Kind::End, 0.0),
            at(1, "B", Kind::End, 18.0),
            far,
            at(3, "Nær", Kind::Small(6), 9.0),
        ]);
        assert_eq!(stops, vec![0, 3, 1]);
    }

    #[test]
    fn a_larger_town_may_lie_farther_from_the_road() {
        let reach = |kind, people| Spacing::BETWEEN_TOWNS.reach(kind, people);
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
        let stops = chosen(vec![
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
        let places = between(places, [Some(1), Some(3)], 92_000.0);
        assert_eq!(chosen(places), vec![1, 2, 3]);
    }

    #[test]
    fn the_same_name_does_not_come_twice() {
        let stops = chosen(vec![
            at(0, "Sel", Kind::End, 0.0),
            at(1, "Dovre", Kind::End, 20.0),
            at(2, "Sel", Kind::Small(9), 10.0),
        ]);
        assert_eq!(stops, vec![0, 1]);
    }

    /// Fra en adresse i Ålesund til en i Spjelkavik, 11 kilometer.
    #[test]
    fn a_short_trip_between_addresses_stops_in_the_quarters_of_the_town() {
        let mut moa = at(5, "Moa", Kind::Small(4), 11.0);
        moa.away = 900.0;
        let places = vec![
            // Bak starten: byen er med, og strøket er det ikke.
            at(0, "Ålesund", Kind::Town, 0.0),
            at(1, "Skansen", Kind::Small(9), 0.0),
            at(2, "Nørvøy", Kind::Small(7), 3.0),
            at(3, "Hatlane", Kind::Small(6), 6.0),
            at(4, "Spjelkavik", Kind::Town, 9.5),
            moa,
        ];
        let stops = choose(
            between(places.clone(), [None, None], 11_000.0),
            Spacing::local(11_000.0),
        );
        assert_eq!(stops, vec![0, 2, 3, 4]);
        // Med avstandene mellom byer blir bare byene igjen.
        assert_eq!(chosen(between(places, [None, None], 11_000.0)), vec![0, 4]);
    }

    #[test]
    fn a_long_trip_between_addresses_is_like_one_between_towns() {
        let (local, full) = (Spacing::local(400_000.0), Spacing::BETWEEN_TOWNS);
        assert_eq!(format!("{local:?}"), format!("{full:?}"));
    }

    #[test]
    fn a_larger_town_lies_farther_away_only_on_a_longer_trip() {
        let hamar = |meters| Spacing::local(meters).reach(Kind::Town, Some(28_000));
        // Hamar ligger 2,6 km fra E6.
        assert!(hamar(10_000.0) < 2000.0);
        assert!(hamar(70_000.0) > 2600.0);
        // Ingen by ligger utenfor feltet stedene måles i.
        for meters in [1000.0, 10_000.0, 70_000.0, 400_000.0] {
            let spacing = Spacing::local(meters);
            let oslo = spacing.reach(Kind::Town, Some(700_000));
            assert!(oslo <= spacing.farthest() && spacing.farthest() <= FARTHEST);
        }
    }
}
