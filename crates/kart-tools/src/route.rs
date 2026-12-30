//! Skriver stoppene langs en rute, så utvalget kan leses over uten å spille.

use anyhow::{Context, Result, ensure};
use kart_core::pack::Pack;
use kart_core::route::RoadNetwork;
use kart_core::waypoints;

/// `ends` er navnene på stedene, to og to. Uten navn skrives alle rutene
/// appen foreslår.
pub fn list(pack_path: &str, ends: &[String]) -> Result<()> {
    ensure!(
        ends.len().is_multiple_of(2),
        "stedene hører sammen to og to, fra og til"
    );
    let pack = Pack::decode(&std::fs::read(pack_path).with_context(|| pack_path.to_string())?)
        .map_err(|error| anyhow::anyhow!("{pack_path}: {error}"))?;
    let map = pack
        .maps
        .iter()
        .position(|map| map.roads.is_some())
        .context("pakken har ikke veinett")?;
    let level = pack
        .levels
        .iter()
        .position(|level| level.id == kart_ui::PLACE_LEVEL)
        .context("pakken har ikke steder")?;
    let network = RoadNetwork::from_map(&pack.maps[map]).context("veinettet er tomt")?;
    let places = &pack.levels[level].features;
    let anchors = &pack.maps[map].anchors[level];
    let find = |name: &str| -> Result<u32> {
        let named = || {
            let places = places.iter().enumerate();
            places.filter(|(_, place)| place.names.nb == name)
        };
        // Byer og tettsteder går foran mindre steder med samme navn.
        named()
            .find(|(_, place)| kart_ui::is_town(place))
            .or_else(|| named().next())
            .map(|(index, _)| index as u32)
            .with_context(|| format!("fant ikke {name}"))
    };
    let pairs: Vec<(&str, &str)> = if ends.is_empty() {
        kart_ui::SUGGESTED.to_vec()
    } else {
        ends.as_chunks::<2>()
            .0
            .iter()
            .map(|[from, to]| (from.as_str(), to.as_str()))
            .collect()
    };
    for (from, to) in pairs {
        let ends = [find(from)?, find(to)?];
        let route = network
            .route(anchors[ends[0] as usize], anchors[ends[1] as usize])
            .with_context(|| format!("fant ingen vei fra {from} til {to}"))?;
        let stops = waypoints::along(&pack, map, level, &route, ends.map(Some));
        println!(
            "\n{from}–{to}: {:.0} km, {} stopp",
            route.meters / 1000.0,
            stops.len()
        );
        let mut before = 0.0;
        for stop in stops {
            let place = &places[stop as usize];
            let (away, along) = route.nearest(anchors[stop as usize]);
            let kind = match (&place.facts.story, place.facts.known) {
                (Some(_), _) => "◆".to_string(),
                (None, Some(known)) => format!("+{known}"),
                (None, None) => String::new(),
            };
            println!(
                "{:6.0} km {:+5.0} {kind:>4} {} ({away:.0} m fra veien)",
                along / 1000.0,
                (along - before) / 1000.0,
                place.names.nb
            );
            before = along;
        }
    }
    Ok(())
}
