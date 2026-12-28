//! Linjen med fakta som vises når svaret er gitt: folketall, areal, høyde,
//! lengde, effekten til et kraftverk, plassen på brettet, hvor forekomsten ligger og severdighetene i en
//! kommune eller by.

use kart_core::map::LoadedMap;
use kart_core::pack::{Board, Facts, Pack, Section};

use crate::text::Lang;

/// Faktaene om `feature` på brettet, som én linje. `None` når spillet ikke
/// vet noe om den.
pub fn line(
    pack: &Pack,
    map: &LoadedMap,
    board: &Board,
    feature: u32,
    lang: Lang,
) -> Option<String> {
    let level = pack.levels.get(board.level as usize)?;
    let this = level.features.get(feature as usize)?;
    let facts = &this.facts;
    let mut parts: Vec<String> = Vec::new();

    if let Some(capital) = &facts.capital {
        parts.push(format!(
            "{} {}",
            lang.pick("Hovedstad", "Capital"),
            lang.name(capital)
        ));
    }
    if let Some(plant) = &facts.plant {
        parts.extend(power(plant.megawatts, lang));
    }
    if let Some(height) = facts.height {
        parts.push(format!(
            "{} {}",
            count(height.into(), lang),
            lang.pick("moh.", "m")
        ));
    }
    if let Some(population) = facts.population {
        parts.push(format!(
            "{} {}",
            people(population.into(), lang),
            lang.pick("innb.", "people")
        ));
    }
    if let Some(km2) = facts.area {
        parts.push(format!("{} km²", area(km2, lang)));
    }
    if let Some(km) = facts.length {
        parts.push(format!("{} km", area(km, lang)));
    }
    if let Some((place, of)) = rank(level.features.as_slice(), board, facts) {
        parts.push(format!(
            "{} {place} {} {of}",
            lang.pick("nr.", "no."),
            lang.pick("av", "of")
        ));
    }
    if let Some(plant) = &facts.plant {
        if let Some(turbines) = plant.turbines {
            let what = match turbines {
                1 => lang.pick("turbin", "turbine"),
                _ => lang.pick("turbiner", "turbines"),
            };
            parts.push(format!("{turbines} {what}"));
        }
        if let Some(head) = plant.head {
            parts.push(format!(
                "{} m {}",
                count(head.into(), lang),
                lang.pick("fallhøyde", "head")
            ));
        }
        if let Some(since) = plant.since {
            parts.push(format!("{} {since}", lang.pick("i drift fra", "opened")));
        }
    }
    if let Some((last, first)) = facts.within.split_last() {
        // «Østfold, Vestfold og Akershus».
        parts.push(if first.is_empty() {
            last.clone()
        } else {
            format!("{} {} {last}", first.join(", "), lang.pick("og", "and"))
        });
    }

    let name_of = |level: u32, feature: u32| {
        let feature = pack
            .levels
            .get(level as usize)?
            .features
            .get(feature as usize)?;
        Some((lang.name(&feature.names), feature.parent))
    };
    if level.lines {
        // En strek går gjennom mange enheter, og ligger ikke i én.
    } else if level.backdrop.is_some() {
        // Et sted: enheten det ligger i, og gruppen over.
        let at = *pack
            .maps
            .get(board.map as usize)?
            .anchors
            .get(board.level as usize)?
            .get(feature as usize)?;
        // Utenfor alle flater: små øystater har et punkt, men ingen flate.
        // Da er det enheten med samme kode.
        let unit = map.unit_at(at).or_else(|| {
            let units = &pack.levels.first()?.features;
            Some(units.iter().position(|unit| unit.code == this.code)? as u32)
        });
        if let Some((unit, parent)) = unit.and_then(|unit| name_of(0, unit)) {
            if unit != lang.name(&this.names) {
                parts.push(unit.to_string());
            }
            if let Some((parent, _)) = parent.and_then(|parent| name_of(1, parent)) {
                parts.push(parent.to_string());
            }
        }
    } else if board.level == 0 {
        // En enhet: gruppen den hører til, hvis brettet har flere grupper.
        let shared = board.features.iter().all(|&other| {
            level.features.get(other as usize).map(|other| other.parent) == Some(this.parent)
        });
        let parent = this.parent.and_then(|parent| name_of(1, parent));
        if let Some((parent, _)) =
            parent.filter(|(name, _)| !shared && *name != lang.name(&this.names))
        {
            parts.push(parent.to_string());
        }
    } else if let Some(below) = pack.levels.get(board.level as usize - 1) {
        // En gruppe: hvor mange den har under seg.
        let members = below
            .features
            .iter()
            .filter(|member| member.parent == Some(feature))
            .count();
        if members > 1 {
            parts.push(format!(
                "{members} {}",
                lang.name(&below.name).to_lowercase()
            ));
        }
    }

    let sights = sights(pack, map, board, feature);
    if !sights.is_empty() {
        let names: Vec<&str> = sights
            .iter()
            .take(SIGHTS_SHOWN)
            .map(|&sight| lang.name(&pack.levels[sight.0].features[sight.1].names))
            .collect();
        let label = match names.len() {
            1 => lang.pick("Severdighet", "Landmark"),
            _ => lang.pick("Severdigheter", "Landmarks"),
        };
        let more = sights.len() - names.len();
        parts.push(if more > 0 {
            format!(
                "{label}: {} {} {more} {}",
                names.join(", "),
                lang.pick("og", "and"),
                lang.pick("til", "more")
            )
        } else {
            format!("{label}: {}", names.join(", "))
        });
    }

    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// Hvor mange severdigheter linjen nevner ved navn.
const SIGHTS_SHOWN: usize = 3;

/// Hvor langt fra en by en severdighet kan ligge og likevel høre til den,
/// i kartenheter (meter).
const SIGHT_RADIUS: f32 = 15_000.0;

/// Severdighetene i kommunen, eller i kommunen til byen og nær den, som
/// nivå og forekomst. De nærmeste står først i en by, og ellers står de etter
/// navnet. Tom for alle andre brett, og i pakker uten severdigheter.
fn sights(pack: &Pack, map: &LoadedMap, board: &Board, feature: u32) -> Vec<(usize, usize)> {
    let Some(sight_level) = pack
        .levels
        .iter()
        .position(|level| level.id == crate::LANDMARK_LEVEL)
    else {
        return Vec::new();
    };
    let Some(level) = pack.levels.get(board.level as usize) else {
        return Vec::new();
    };
    let Some(anchors) = pack
        .maps
        .get(board.map as usize)
        .map(|geometry| &geometry.anchors)
    else {
        return Vec::new();
    };
    let Some(spots) = anchors.get(sight_level) else {
        return Vec::new();
    };
    // Kommunen severdighetene må ligge i, og byen de skal ligge nær.
    let (unit, near) = if board.level == 0 && level.backdrop.is_none() {
        (feature, None)
    } else if level.id == TOWN_LEVEL
        // Langs en vei kan severdigheten være neste stopp.
        || (level.id == crate::PLACE_LEVEL && board.section != Section::Route)
    {
        let Some(&at) = anchors
            .get(board.level as usize)
            .and_then(|anchors| anchors.get(feature as usize))
        else {
            return Vec::new();
        };
        let Some(unit) = map.unit_at(at) else {
            return Vec::new();
        };
        (unit, Some(at))
    } else {
        return Vec::new();
    };
    let distance = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    let mut found: Vec<(f32, &str, usize)> = spots
        .iter()
        .enumerate()
        .filter(|&(_, &spot)| map.unit_at(spot) == Some(unit))
        .filter_map(|(sight, &spot)| {
            let name = &pack.levels[sight_level].features.get(sight)?.names.nb;
            match near {
                Some(at) => {
                    let away = distance(spot, at);
                    (away <= SIGHT_RADIUS).then_some((away, name.as_str(), sight))
                }
                None => Some((0.0, name.as_str(), sight)),
            }
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(b.1)));
    found
        .into_iter()
        .map(|(_, _, sight)| (sight_level, sight))
        .collect()
}

/// Nivået med byene. En by får severdighetene i nærheten på linjen.
const TOWN_LEVEL: &str = "by";

/// Plassen blant forekomstene på brettet, og hvor mange de er.
/// Fjell rangeres etter høyde. Flater uten folketall rangeres etter areal,
/// streker etter lengde, og kraftverk etter effekt.
fn rank(
    features: &[kart_core::pack::Feature],
    board: &Board,
    facts: &Facts,
) -> Option<(usize, usize)> {
    let measure = |facts: &Facts| match (facts.height, facts.population) {
        _ if facts.plant.is_some() => facts.plant.map(|plant| plant.megawatts),
        (Some(height), _) => Some(f32::from(height)),
        (None, None) => facts.area.or(facts.length),
        (None, Some(_)) => None,
    };
    // Et kraftverk uten kjent effekt har 0, og ligger etter alle de andre.
    let mine = measure(facts).filter(|&mine| mine > 0.0 || facts.plant.is_none())?;
    let mut ahead = 0;
    for &other in &board.features {
        // Mangler én målet, sier plassen ingenting.
        if measure(&features.get(other as usize)?.facts)? > mine {
            ahead += 1;
        }
    }
    (board.features.len() > 1).then_some((ahead + 1, board.features.len()))
}

/// Et heltall med skille mellom tusener.
fn count(value: u64, lang: Lang) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            // Hardt mellomrom, så tallet ikke deles over to linjer.
            out.push_str(lang.pick("\u{a0}", ","));
        }
        out.push(digit);
    }
    out
}

fn decimal(value: f64, decimals: usize, lang: Lang) -> String {
    format!("{value:.decimals$}").replace('.', lang.pick(",", "."))
}

/// Et folketall. Fra en million og opp kortes det til millioner eller
/// milliarder.
fn people(value: u64, lang: Lang) -> String {
    let millions = value as f64 / 1e6;
    if millions >= 1000.0 {
        format!(
            "{} {}",
            decimal(millions / 1000.0, 2, lang),
            lang.pick("mrd.", "billion")
        )
    } else if millions >= 1.0 {
        format!(
            "{} {}",
            decimal(millions, usize::from(millions < 100.0), lang),
            lang.pick("mill.", "million")
        )
    } else {
        count(value, lang)
    }
}

/// Effekten til et kraftverk, i kilowatt når det er under en megawatt. `None`
/// når den ikke er kjent.
pub(crate) fn power(megawatts: f32, lang: Lang) -> Option<String> {
    let kilowatts = (megawatts * 1000.0).round() as u64;
    match kilowatts {
        0 => None,
        1..1000 => Some(format!("{kilowatts} kW")),
        _ => Some(format!("{} MW", area(megawatts, lang))),
    }
}

/// Et areal i kvadratkilometer, en lengde i kilometer eller en effekt i
/// megawatt. Små tall får
/// én desimal.
fn area(km2: f32, lang: Lang) -> String {
    if km2 < 10.0 {
        decimal(km2.into(), 1, lang)
    } else {
        count(km2.round() as u64, lang)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_follow_the_language() {
        assert_eq!(count(291_940, Lang::Nb), "291\u{a0}940");
        assert_eq!(count(291_940, Lang::En), "291,940");
        assert_eq!(count(825, Lang::Nb), "825");
        assert_eq!(people(5_360_000, Lang::Nb), "5,4 mill.");
        assert_eq!(people(328_000_000, Lang::En), "328 million");
        assert_eq!(people(1_400_000_000, Lang::Nb), "1,40 mrd.");
        assert_eq!(area(3.44, Lang::Nb), "3,4");
        assert_eq!(area(385_207.0, Lang::En), "385,207");
        assert_eq!(power(0.06, Lang::Nb).as_deref(), Some("60 kW"));
        assert_eq!(power(4.56, Lang::Nb).as_deref(), Some("4,6 MW"));
        assert_eq!(power(0.0, Lang::Nb), None);
    }

    #[test]
    fn rank_counts_the_larger_ones_on_the_board() {
        let feature = |area: f32| kart_core::pack::Feature {
            entity: String::new(),
            code: String::new(),
            names: Default::default(),
            parent: None,
            water: false,
            facts: Facts {
                area: Some(area),
                ..Facts::default()
            },
        };
        let features = [feature(5.0), feature(9.0), feature(2.0), feature(7.0)];
        let board = Board {
            id: String::new(),
            name: Default::default(),
            map: 0,
            level: 0,
            section: Default::default(),
            group: None,
            features: vec![0, 1, 3],
        };
        assert_eq!(rank(&features, &board, &features[0].facts), Some((3, 3)));
        assert_eq!(rank(&features, &board, &features[1].facts), Some((1, 3)));
        // Folketall betyr at flaten ikke er natur, og da rangeres den ikke.
        let town = Facts {
            population: Some(10),
            area: Some(5.0),
            ..Facts::default()
        };
        assert_eq!(rank(&features, &board, &town), None);
        // En strek rangeres etter lengden.
        let line = Facts {
            length: Some(8.0),
            ..Facts::default()
        };
        assert_eq!(rank(&features, &board, &line), Some((2, 3)));
    }

    /// Et kraftverk rangeres etter effekten, også når det mangler en høyde.
    #[test]
    fn a_power_plant_tells_its_size_and_age() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/packs/norge-2026.kartpack"
        );
        let pack = Pack::decode(&std::fs::read(path).unwrap()).unwrap();
        let map = LoadedMap::from_pack(&pack, 0).unwrap();
        let said = |board: &str, name: &str| {
            let board = pack.boards.iter().find(|b| b.id == board).unwrap();
            let features = &pack.levels[board.level as usize].features;
            let feature = *board
                .features
                .iter()
                .find(|&&feature| features[feature as usize].names.nb == name)
                .unwrap();
            line(&pack, &map, board, feature, Lang::Nb).unwrap()
        };
        let kvilldal = said("vannkraft-storste", "Kvilldal");
        for part in [
            "1\u{a0}240 MW",
            "nr. 1 av 40",
            "537 m",
            "1981",
            "Suldal",
            "Rogaland",
        ] {
            assert!(kvilldal.contains(part), "{part} mangler i {kvilldal}");
        }
        // Et brett per fylke har de små også, og alle ligger i fylket.
        for board in pack
            .boards
            .iter()
            .filter(|b| b.id.starts_with("kraftverk-i-"))
        {
            for &feature in &board.features {
                let at = pack.maps[0].anchors[board.level as usize][feature as usize];
                let unit = map.unit_at(at).unwrap() as usize;
                let county = pack.levels[0].features[unit].parent.unwrap() as usize;
                let county = &pack.levels[1].features[county].names.nb;
                assert!(
                    board.name.nb.ends_with(county),
                    "{} {county}",
                    board.name.nb
                );
            }
        }
        let smola = said("vindkraft", "Smøla");
        assert!(smola.contains("66 turbiner"), "{smola}");
    }

    /// Faktalinjen til en kommune eller by nevner severdighetene der.
    #[test]
    fn a_municipality_and_a_town_name_their_landmarks() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/packs/norge-2026.kartpack"
        );
        let pack = Pack::decode(&std::fs::read(path).unwrap()).unwrap();
        let map = LoadedMap::from_pack(&pack, 0).unwrap();
        let board_on = |level: &str| {
            let level = pack.levels.iter().position(|l| l.id == level).unwrap();
            Board {
                id: String::new(),
                name: Default::default(),
                map: 0,
                level: level as u32,
                section: Default::default(),
                group: None,
                features: (0..pack.levels[level].features.len() as u32).collect(),
            }
        };
        let named = |board: &Board, name: &str| {
            let features = &pack.levels[board.level as usize].features;
            features.iter().position(|f| f.names.nb == name).unwrap() as u32
        };

        let municipalities = board_on("kommune");
        let trondheim = named(&municipalities, "Trondheim");
        let said = line(&pack, &map, &municipalities, trondheim, Lang::Nb).unwrap();
        assert!(said.contains("Nidarosdomen"), "{said}");

        let towns = board_on("by");
        let bergen = named(&towns, "Bergen");
        let said = line(&pack, &map, &towns, bergen, Lang::En).unwrap();
        assert!(said.contains("Bryggen"), "{said}");

        // Et tettsted på brettet til fylket nevner dem også, men ikke når det
        // er et stopp langs en vei.
        let mut places = board_on(crate::PLACE_LEVEL);
        let geiranger = named(&places, "Geiranger");
        assert!(!sights(&pack, &map, &places, geiranger).is_empty());
        let said = |name: &str| {
            line(&pack, &map, &places, named(&places, name), Lang::Nb).unwrap_or_default()
        };
        assert!(
            said("Hellesylt").starts_with("243 innb."),
            "{}",
            said("Hellesylt")
        );
        // Tettstedet er delt mellom kommunene, og hver by får sin del.
        assert!(said("Stavanger").starts_with("140\u{a0}797 innb."));
        // Lillestrøm er vokst sammen med Oslo og har ikke noe eget tall.
        assert!(!said("Lillestrøm").contains("innb."));
        places.section = Section::Route;
        assert!(sights(&pack, &map, &places, geiranger).is_empty());

        // Et fjell nevner ikke severdighetene rundt seg.
        let mountains = board_on("fjell");
        assert!(sights(&pack, &map, &mountains, 0).is_empty());
    }
}
