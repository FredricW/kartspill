//! Ruter mellom adresser. De hentes fra nettet når spilleren ber om det, og
//! lagres på enheten, så de kan spilles igjen uten nett.
//!
//! Her er det som skal spørres om, og det som kommer tilbake. Plattformen
//! henter adressene den får av [`crate::App::take_request`], og gir svaret
//! til [`crate::App::answer`]. Adressene kommer fra Kartverket og rutene fra
//! Statens vegvesen. Alt annet i spillet virker uten nett.

use kart_core::pack::{decode_points, encode_points, fingerprint};
use kart_core::projection::Projection;
use kart_core::route::{Route, simplify};
use serde::{Deserialize, Deserializer, Serialize};

const ADDRESSES: &str = "https://ws.geonorge.no/adresser/v1/sok";
const ROUTES: &str = "https://www.vegvesen.no/ws/no/vegvesen/ruteplan/routingservice_v3_0/open/routingservice/api/Route/best";
/// Kildene, slik de står på innstillingssiden.
pub const SOURCES: [&str; 2] = [
    "Adresser, søk på nett · © Kartverket · CC BY 4.0",
    "Ruter mellom adresser, hentet på nett · Statens vegvesen · NLOD",
];
/// Så mange adresser vises for et søk.
const HITS: usize = 6;
/// Færre tegn enn dette er ikke et søk.
pub const SHORTEST: usize = 3;
/// Streken forenkles så mye, i meter. Den følger fortsatt veien på det
/// nærmeste kartet kan vises.
const TOLERANCE: f32 = 8.0;
/// En lagret strek er heltall i så store deler av en grad, rundt én meter.
const UNIT: f32 = 1e-5;

/// Noe plattformen skal hente. Svaret gis tilbake med samme nummer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub id: u64,
    pub url: String,
}

/// Hvorfor et svar ikke var til hjelp.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// Tjenesten svarte ikke, eller med noe annet enn det den pleier.
    Unreachable,
    NoAddress,
    /// Enden med dette nummeret ligger for langt fra en vei.
    OffRoad(usize),
    NoRoad,
}

/// Enden av en rute: en adresse, eller et sted i kartpakken.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub name: String,
    /// Lengde- og breddegrad.
    pub at: [f64; 2],
    /// Koden til stedet i kartpakken. `None` for en adresse.
    pub code: Option<String>,
}

/// En rute som er hentet og lagret på enheten.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedRoute {
    pub id: String,
    pub ends: [Point; 2],
    pub meters: f32,
    pub minutes: f32,
    pub ferries: u32,
    /// Veiene ruten følger, slik tjenesten skriver dem.
    pub roads: String,
    /// Streken i lengde- og breddegrader, delta-kodet i [`UNIT`].
    line: Vec<i32>,
}

impl SavedRoute {
    /// Navnet en rute mellom to steder har. Det er det samme hver gang, så
    /// en rute som er hentet, blir funnet igjen og hentes ikke en gang til.
    pub fn id(ends: [&Point; 2]) -> String {
        let text = ends.map(|end| format!("{}@{:.5},{:.5}", end.name, end.at[0], end.at[1]));
        format!("{:016x}", fingerprint(text.join("|").as_bytes()))
    }

    /// Ruten på et kart.
    pub fn route(&self, projection: &Projection) -> Route {
        let points = decode_points(&self.line, UNIT);
        Route {
            points: points
                .iter()
                .map(|at| projection.to_map(f64::from(at[0]), f64::from(at[1])))
                .collect(),
            meters: self.meters,
            minutes: self.minutes,
            roads: Vec::new(),
            ferries: self.ferries,
            addressed: [0, 1].map(|end| self.ends[end].code.is_none()),
        }
    }
}

/// Leser de lagrede rutene én for én. En som ikke lar seg lese, skal ikke ta
/// med seg de andre eller resten av innstillingene.
pub fn lenient<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<SavedRoute>, D::Error> {
    let value = serde_json::Value::deserialize(from)?;
    let routes = value.as_array().cloned().unwrap_or_default();
    Ok(routes
        .into_iter()
        .filter_map(|route| serde_json::from_value(route).ok())
        .collect())
}

/// Gjør en tekst om til en del av en nettadresse.
fn escape(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(char::from(byte));
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Søket etter en adresse. Det første søket krever at ordene er riktige, men
/// det siste kan være halvt. Et løst søk tåler skrivefeil, og brukes når det
/// første ikke fant noe.
pub fn address_url(text: &str, loose: bool) -> String {
    // Stjernen er for spilleren et tegn som alle andre.
    let words = text.replace('*', " ");
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    let (wild, loose) = match loose {
        true => ("", "&fuzzy=true"),
        false => ("*", ""),
    };
    format!(
        "{ADDRESSES}?sok={}{wild}{loose}&treffPerSide={HITS}\
         &filtrer=adresser.adressetekst,adresser.poststed,adresser.representasjonspunkt",
        escape(&words)
    )
}

/// Adressene i svaret på et søk.
pub fn addresses(answer: &str) -> Result<Vec<Point>, Trouble> {
    #[derive(Deserialize)]
    struct Answer {
        adresser: Vec<Address>,
    }
    #[derive(Deserialize)]
    struct Address {
        adressetekst: String,
        poststed: Option<String>,
        representasjonspunkt: Place,
    }
    #[derive(Deserialize)]
    struct Place {
        lat: f64,
        lon: f64,
    }
    let answer: Answer = serde_json::from_str(answer).map_err(|_| Trouble::Unreachable)?;
    let mut found: Vec<Point> = Vec::new();
    for address in answer.adresser {
        let name = match address.poststed {
            Some(town) => format!("{}, {}", address.adressetekst, titled(&town)),
            None => address.adressetekst,
        };
        if found.iter().any(|other| other.name == name) {
            continue;
        }
        let Place { lat, lon } = address.representasjonspunkt;
        found.push(Point {
            name,
            at: [lon, lat],
            code: None,
        });
    }
    match found.is_empty() {
        true => Err(Trouble::NoAddress),
        false => Ok(found),
    }
}

/// Poststedene kommer med store bokstaver. «MO I RANA» blir «Mo i Rana».
fn titled(name: &str) -> String {
    let words = name.split(' ').enumerate().map(|(index, word)| {
        let word = word.to_lowercase();
        if index > 0 && ["i", "på", "og", "ved"].contains(&word.as_str()) {
            return word;
        }
        let mut start = true;
        word.chars()
            .flat_map(|letter| {
                let upper = std::mem::replace(&mut start, letter == '-');
                match upper {
                    true => letter.to_uppercase().collect::<Vec<_>>(),
                    false => vec![letter],
                }
            })
            .collect()
    });
    words.collect::<Vec<String>>().join(" ")
}

/// Spørsmålet om en rute.
pub fn route_url(ends: [&Point; 2]) -> String {
    let stops = ends.map(|end| format!("{:.6},{:.6}", end.at[0], end.at[1]));
    format!(
        "{ROUTES}?Stops={}&InputSRS=EPSG_4326&OutputSRS=EPSG_4326&ReturnFields=Geometry&Lang=Norwegian",
        stops.join(";")
    )
}

/// Ruten i svaret på [`route_url`]. Tjenesten gir gjerne flere, og den første
/// er den beste.
pub fn route(answer: &str, ends: [Point; 2]) -> Result<SavedRoute, Trouble> {
    #[derive(Deserialize)]
    struct Answer {
        #[serde(default)]
        routes: Vec<Found>,
        /// Står der når noe er galt.
        code: Option<u32>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Found {
        route_name: Option<String>,
        features: Vec<Part>,
    }
    #[derive(Deserialize)]
    struct Part {
        geometry: Geometry,
        properties: Properties,
    }
    #[derive(Deserialize)]
    struct Geometry {
        coordinates: Vec<Vec<f64>>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Properties {
        /// Sekunder og meter.
        time: f64,
        length: f64,
        road_features: Option<Features>,
    }
    #[derive(Deserialize)]
    struct Features {
        #[serde(default)]
        ferger: Vec<serde::de::IgnoredAny>,
    }

    let answer: Answer = serde_json::from_str(answer).map_err(|_| Trouble::Unreachable)?;
    match answer.code {
        Some(9200) => return Err(Trouble::OffRoad(0)),
        Some(9201) => return Err(Trouble::OffRoad(1)),
        Some(_) => return Err(Trouble::NoRoad),
        None => {}
    }
    let best = answer.routes.into_iter().next().ok_or(Trouble::NoRoad)?;
    let parts = best.features.iter();
    let line: Vec<[f32; 2]> = parts
        .flat_map(|part| &part.geometry.coordinates)
        .filter_map(|at| Some([*at.first()? as f32, *at.get(1)? as f32]))
        .collect();
    let sum = |of: fn(&Properties) -> f64| {
        let parts = best.features.iter();
        parts.map(|part| of(&part.properties)).sum::<f64>() as f32
    };
    let meters = sum(|part| part.length);
    if line.len() < 2 || meters <= 0.0 {
        return Err(Trouble::NoRoad);
    }
    Ok(SavedRoute {
        id: SavedRoute::id([&ends[0], &ends[1]]),
        ends,
        meters,
        minutes: sum(|part| part.time) / 60.0,
        ferries: sum(|part| {
            let features = part.road_features.as_ref();
            features.map_or(0.0, |features| features.ferger.len() as f64)
        }) as u32,
        roads: best.route_name.unwrap_or_default().replace('/', " → "),
        line: encode_points(&thinned(&line), UNIT),
    })
}

/// Streken forenklet. Det gjøres på et kart i meter, for en grad er ikke like
/// lang i øst og nord.
fn thinned(line: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let map = Projection::Utm { zone: 33 };
    let line: Vec<[f32; 2]> = line
        .iter()
        .map(|at| map.to_map(f64::from(at[0]), f64::from(at[1])))
        .collect();
    simplify(&line, TOLERANCE)
        .into_iter()
        .map(|at| map.to_geo(at).map(|degrees| degrees as f32))
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn point(name: &str, lon: f64, lat: f64) -> Point {
        Point {
            name: name.to_string(),
            at: [lon, lat],
            code: None,
        }
    }

    /// Et svar fra Statens vegvesen, skåret ned til det som leses.
    pub(crate) fn answer(line: &[[f64; 2]], meters: f64, name: &str) -> String {
        let (first, second) = line.split_at(line.len() / 2);
        let part = |line: &[[f64; 2]], ferries: &str| {
            format!(
                r#"{{"type":"Feature","geometry":{{"type":"LineString","coordinates":{line:?}}},
                "properties":{{"time":1800,"length":{},"roadFeatures":{{"ferger":[{ferries}],"weights":[]}}}}}}"#,
                meters / 2.0
            )
        };
        format!(
            r#"{{"routes":[{{"routeName":"{name}","features":[{},{}]}}],"externalApiStatus":null}}"#,
            part(first, ""),
            part(second, r#"{"navn":"Eidsdal-Linge"}"#)
        )
    }

    #[test]
    fn an_address_is_asked_for_as_it_is_typed() {
        let url = address_url(" Storgata 1  lillehamm*", false);
        assert!(url.contains("?sok=Storgata%201%20lillehamm*&treffPerSide"));
        let url = address_url("Ålgata 1&x", true);
        assert!(url.contains("?sok=%C3%85lgata%201%26x&fuzzy=true&"));
    }

    #[test]
    fn addresses_are_named_with_the_town_they_are_in() {
        let answer = r#"{"adresser":[
            {"adressetekst":"Ranheimgata 1","poststed":"MO I RANA",
             "representasjonspunkt":{"epsg":"EPSG:4258","lat":66.31,"lon":14.14}},
            {"adressetekst":"Ranheimgata 1","poststed":"MO I RANA",
             "representasjonspunkt":{"epsg":"EPSG:4258","lat":66.31,"lon":14.14}},
            {"adressetekst":"Storgata 1","poststed":"NORD-FRON",
             "representasjonspunkt":{"epsg":"EPSG:4258","lat":61.5,"lon":9.9}}]}"#;
        let found = addresses(answer).unwrap();
        let names: Vec<&str> = found.iter().map(|point| point.name.as_str()).collect();
        assert_eq!(names, ["Ranheimgata 1, Mo i Rana", "Storgata 1, Nord-Fron"]);
        assert_eq!(found[0].at, [14.14, 66.31]);
        assert_eq!(addresses(r#"{"adresser":[]}"#), Err(Trouble::NoAddress));
        assert_eq!(addresses("<html>"), Err(Trouble::Unreachable));
    }

    #[test]
    fn a_fetched_route_is_the_same_after_it_is_saved() {
        let ends = [point("A", 10.47, 61.11), point("B", 10.69, 60.79)];
        let line = [[10.47, 61.11], [10.5, 61.0], [10.6, 60.9], [10.69, 60.79]];
        let route = route(&answer(&line, 46_000.0, "E6/Rv4"), ends.clone()).unwrap();
        assert_eq!((route.meters, route.minutes), (46_000.0, 60.0));
        assert_eq!((route.ferries, route.roads.as_str()), (1, "E6 → Rv4"));
        assert_eq!(route.id, SavedRoute::id([&ends[0], &ends[1]]));
        assert_ne!(route.id, SavedRoute::id([&ends[1], &ends[0]]));

        let text = serde_json::to_string(&route).unwrap();
        let saved: SavedRoute = serde_json::from_str(&text).unwrap();
        assert_eq!(saved, route);
        let map = Projection::Utm { zone: 33 };
        let laid = saved.route(&map);
        assert_eq!((laid.points.len(), laid.addressed), (4, [true, true]));
        for (at, [lon, lat]) in laid.points.iter().zip(line) {
            assert!(map.distance(*at, map.to_map(lon, lat)) < 3.0);
        }
    }

    #[test]
    fn a_route_that_is_not_there_says_why() {
        let ends = || [point("A", 10.0, 60.0), point("B", 2.0, 62.0)];
        let refused = |code: u32| {
            let answer = format!(r#"{{"code":{code},"message":"for langt unna"}}"#);
            route(&answer, ends()).unwrap_err()
        };
        assert_eq!(refused(9200), Trouble::OffRoad(0));
        assert_eq!(refused(9201), Trouble::OffRoad(1));
        assert_eq!(refused(1), Trouble::NoRoad);
        assert_eq!(route(r#"{"routes":[]}"#, ends()), Err(Trouble::NoRoad));
        assert_eq!(route("Bad Gateway", ends()), Err(Trouble::Unreachable));
        // Fra et sted til seg selv.
        let nowhere = answer(&[[10.0, 60.0], [10.0, 60.0]], 0.0, "");
        assert_eq!(route(&nowhere, ends()), Err(Trouble::NoRoad));
    }
}
