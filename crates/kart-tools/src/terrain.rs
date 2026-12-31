//! Bygger terrenglag fra GeoJSON-en `tools/pipeline/build.sh terreng` skriver
//! og en definisjon i `data/terrain`. Flatene, elvene, veiene, jernbanen og
//! kraftnettet i et utsnitt ligger i hver sin fil.

use anyhow::{Context, Result, bail, ensure};
use kart_core::heights::Heights;
use kart_core::pack::{Names, Source, encode_points};
use kart_core::sea::Sea;
use kart_core::terrain::{
    Layer, LayerKind, LoadedTerrain, Region, RoadClass, RoadLayer, Terrain, encode_triangles,
};
use serde_json::Value;
use std::collections::BTreeMap;

use crate::pack::{point, polygon_area, triangle_area};

pub fn build(definition_path: &str, out_path: &str) -> Result<()> {
    let definition: Value = serde_json::from_str(&std::fs::read_to_string(definition_path)?)?;
    let mut regions = Vec::new();
    for region in definition["regions"].as_array().into_iter().flatten() {
        let maps: Vec<String> = region["maps"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|map| map.as_str().map(String::from))
            .collect();
        ensure!(!maps.is_empty(), "et utsnitt mangler maps");
        for map in &maps {
            ensure!(
                map.split('/').count() == 2,
                "{map} skal skrives som datasett/kart"
            );
        }
        let unit = region["unit"].as_f64().context("utsnitt uten unit")? as f32;
        let path = region["layers"].as_str().context("utsnitt uten layers")?;
        let collection: Value = serde_json::from_str(
            &std::fs::read_to_string(path).with_context(|| path.to_string())?,
        )?;
        let layers = build_layers(&collection, unit).with_context(|| path.to_string())?;
        ensure!(!layers.is_empty(), "{path} har ingen lag");
        println!("{}:", maps.join(", "));
        for (layer, stats) in &layers {
            println!(
                "  {:<16} {:>5} flater, {:>6} punkter, {:>6} trekanter, {:>9.0} km², {:>4.0} kB",
                match layer.kind {
                    LayerKind::Elevation(min) => format!("høyde fra {min} m"),
                    LayerKind::Forest => "skog".to_string(),
                    LayerKind::Urban => "tettbebyggelse".to_string(),
                    LayerKind::Ice => "isbreer".to_string(),
                    LayerKind::Lake => "innsjøer".to_string(),
                },
                stats.polygons,
                layer.vertices.len() / 2,
                layer.triangles.len() / 3,
                stats.area / 1e6,
                postcard::to_allocvec(layer)?.len() as f64 / 1000.0
            );
        }
        // Høydelagene ligger oppå hverandre. Et høyere lag som er større enn
        // det under, er satt sammen feil.
        let elevations: Vec<f64> = layers
            .iter()
            .filter(|(layer, _)| matches!(layer.kind, LayerKind::Elevation(_)))
            .map(|(_, stats)| stats.area)
            .collect();
        ensure!(
            elevations.is_sorted_by(|lower, higher| lower >= higher),
            "høydelagene i {path} blir ikke mindre med høyden"
        );
        // Elvene, veiene, jernbanen og kraftnettet er valgfrie. Et utsnitt
        // uten dem har bare flater. Det som kommer sist, tegnes øverst, så en
        // vei går over elva den krysser.
        let mut roads = Vec::new();
        for (key, what, classes) in [
            ("rivers", "elver", &[RoadClass::River][..]),
            ("roads", "veier", &[RoadClass::Minor, RoadClass::Main]),
            ("rails", "jernbane", &[RoadClass::Rail]),
            ("power", "kraftnett", &[RoadClass::Power]),
        ] {
            let Some(path) = region[key].as_str() else {
                continue;
            };
            let collection: Value = serde_json::from_str(
                &std::fs::read_to_string(path).with_context(|| path.to_string())?,
            )?;
            let found = build_roads(&collection, unit).with_context(|| path.to_string())?;
            ensure!(!found.is_empty(), "{path} har ingen {what}");
            ensure!(
                found
                    .iter()
                    .all(|(layer, _)| classes.contains(&layer.class)),
                "{path} skal bare ha {what}"
            );
            roads.extend(found);
        }
        for (layer, length) in &roads {
            println!(
                "  {:<16} {:>5} streker, {:>6} punkter, {:>9.0} km, {:>4.0} kB",
                match layer.class {
                    RoadClass::Main => "hovedveier",
                    RoadClass::Minor => "mindre veier",
                    RoadClass::Rail => "jernbane",
                    RoadClass::Power => "kraftnett",
                    RoadClass::River => "elver",
                },
                layer.lines.len(),
                layer.vertices.len() / 2,
                length / 1e3,
                postcard::to_allocvec(layer)?.len() as f64 / 1000.0
            );
        }
        regions.push(Region {
            maps,
            unit,
            layers: layers.into_iter().map(|(layer, _)| layer).collect(),
            roads: roads.into_iter().map(|(layer, _)| layer).collect(),
            heights: crate::heights::for_region(region)?,
            depths: crate::heights::depths_for_region(region)?,
        });
    }
    ensure!(!regions.is_empty(), "definisjonen har ingen utsnitt");

    let name = |language: &str| -> Result<String> {
        Ok(definition["name"][language]
            .as_str()
            .with_context(|| format!("mangler name.{language}"))?
            .to_string())
    };
    let terrain = Terrain {
        name: Names {
            nb: name("nb")?,
            en: name("en")?,
            alt: vec![],
        },
        sources: sources(&definition),
        regions,
    };
    let bytes = terrain.encode();
    ensure!(
        Terrain::decode(&bytes).as_ref() == Ok(&terrain),
        "terrenglagene overlever ikke en tur-retur"
    );
    for region in &terrain.regions {
        ensure!(
            LoadedTerrain::from_region(region).is_some(),
            "terrenglagene kan ikke pakkes ut"
        );
        ensure!(
            (region.heights.as_ref()).is_none_or(|heights| Heights::from_map(heights).is_some()),
            "høydene kan ikke pakkes ut"
        );
        ensure!(
            (region.depths.as_ref()).is_none_or(|depths| Sea::from_map(depths).is_some()),
            "dybdene kan ikke pakkes ut"
        );
    }
    std::fs::write(out_path, &bytes)?;
    println!(
        "{out_path}: {} utsnitt, {:.0} kB",
        terrain.regions.len(),
        bytes.len() as f64 / 1000.0
    );
    Ok(())
}

/// Kildene i en terrengdefinisjon.
pub fn sources(definition: &Value) -> Vec<Source> {
    let sources = definition["sources"].as_array().into_iter().flatten();
    sources
        .map(|s| Source {
            name: s["name"].as_str().unwrap_or_default().into(),
            license: s["license"].as_str().unwrap_or_default().into(),
            attribution: s["attribution"].as_str().unwrap_or_default().into(),
            url: s["url"].as_str().unwrap_or_default().into(),
        })
        .collect()
}

struct LayerStats {
    polygons: usize,
    /// I kvadrerte kartenheter.
    area: f64,
}

/// Ett lag per slag i samlingen: høydelagene nedenfra og opp, så isbreer,
/// skog, tettbebyggelse og innsjøer. Det er rekkefølgen de tegnes i.
fn build_layers(collection: &Value, unit: f32) -> Result<Vec<(Layer, LayerStats)>> {
    let mut polygons: BTreeMap<(u8, u16), Vec<&Value>> = BTreeMap::new();
    for feature in collection["features"].as_array().into_iter().flatten() {
        let properties = &feature["properties"];
        let key = match properties["layer"].as_str() {
            Some("elevation") => {
                let min = properties["min"].as_u64().context("høydelag uten min")?;
                ensure!(min > 0 && min <= u16::MAX as u64, "uventet høyde {min}");
                (0, min as u16)
            }
            Some("ice") => (1, 0),
            Some("forest") => (2, 0),
            Some("urban") => (3, 0),
            Some("lake") => (4, 0),
            other => bail!("ukjent lag {other:?}"),
        };
        let geometry = &feature["geometry"];
        let parts: Vec<&Value> = match geometry["type"].as_str() {
            Some("Polygon") => vec![&geometry["coordinates"]],
            Some("MultiPolygon") => geometry["coordinates"]
                .as_array()
                .into_iter()
                .flatten()
                .collect(),
            // Et lag kan være tomt i et utsnitt, som skog der kilden ikke har det.
            None => Vec::new(),
            other => bail!("uventet geometritype {other:?}"),
        };
        polygons.entry(key).or_default().extend(parts);
    }

    let mut layers = Vec::new();
    for ((rank, min), polygons) in polygons {
        let kind = match rank {
            0 => LayerKind::Elevation(min),
            1 => LayerKind::Ice,
            2 => LayerKind::Forest,
            3 => LayerKind::Urban,
            _ => LayerKind::Lake,
        };
        let mut vertices: Vec<[f32; 2]> = Vec::new();
        let mut indices: Vec<u32> = Vec::new();
        let mut stats = LayerStats {
            polygons: 0,
            area: 0.0,
        };
        for polygon in polygons {
            let Some(Rings { points, holes }) = rings(polygon, unit)? else {
                continue;
            };
            let flat: Vec<f64> = points
                .iter()
                .flat_map(|p| [p[0] as f64, p[1] as f64])
                .collect();
            let mut triangles = earcutr::earcut(&flat, &holes, 2)
                .map_err(|error| anyhow::anyhow!("triangulering feilet: {error:?}"))?;
            let odd = crate::mesh::refine(&points, &mut triangles);
            // En slik trekant vrenges når kartet krummer, og gir en strek
            // tvers over halvgjennomsiktige flater.
            ensure!(
                odd == 0,
                "{odd} trekanter er uten flate eller ligger feil vei i {kind:?} ved {:?}",
                points[0]
            );
            let ring_area = polygon_area(&points, &holes);
            let covered: f64 = triangles
                .as_chunks::<3>()
                .0
                .iter()
                .map(|t| triangle_area([points[t[0]], points[t[1]], points[t[2]]]))
                .sum();
            // Rutenettet kan få to kanter til å krysse i en trang passasje.
            // Det gir et lite avvik, som godtas.
            let slack = ring_area * 0.01 + 64.0 * (unit as f64).powi(2);
            ensure!(
                (ring_area - covered).abs() <= slack,
                "trekantene dekker ikke en flate i {kind:?} ved {:?}: {ring_area:.0} mot {covered:.0}",
                points[0]
            );
            let start = vertices.len() as u32;
            indices.extend(triangles.iter().map(|&index| start + index as u32));
            vertices.extend(points);
            stats.polygons += 1;
            stats.area += covered;
        }
        // Et lag kan være tomt i et utsnitt, som land over 4000 meter i Europa.
        if indices.is_empty() {
            continue;
        }
        layers.push((
            Layer {
                kind,
                vertices: encode_points(&vertices, unit),
                triangles: encode_triangles(&indices),
            },
            stats,
        ));
    }
    Ok(layers)
}

/// Ett lag per klasse i samlingen, med lengden i kartenheter: elvene først, så
/// de mindre veiene, hovedveiene, jernbanen og kraftnettet. Det er
/// rekkefølgen de tegnes i.
fn build_roads(collection: &Value, unit: f32) -> Result<Vec<(RoadLayer, f64)>> {
    let mut lines: BTreeMap<u8, Vec<&Value>> = BTreeMap::new();
    for feature in collection["features"].as_array().into_iter().flatten() {
        let rank = match feature["properties"]["road"].as_str() {
            Some("river") => 0,
            Some("minor") => 1,
            Some("main") => 2,
            Some("rail") => 3,
            Some("power") => 4,
            other => bail!("ukjent veiklasse {other:?}"),
        };
        let geometry = &feature["geometry"];
        let parts: Vec<&Value> = match geometry["type"].as_str() {
            Some("LineString") => vec![&geometry["coordinates"]],
            Some("MultiLineString") => geometry["coordinates"]
                .as_array()
                .into_iter()
                .flatten()
                .collect(),
            // En klasse kan være tom i et utsnitt.
            None => Vec::new(),
            other => bail!("uventet veigeometri {other:?}"),
        };
        lines.entry(rank).or_default().extend(parts);
    }

    let mut layers = Vec::new();
    for (rank, lines) in lines {
        let mut vertices: Vec<[f32; 2]> = Vec::new();
        let mut counts = Vec::new();
        let mut length = 0.0;
        for line in lines {
            let points = snapped(line, unit)?;
            // En vei som er kortere enn rutenettet faller sammen til ett punkt.
            if points.len() < 2 {
                continue;
            }
            length += points
                .windows(2)
                .map(|pair| {
                    f64::hypot(
                        (pair[1][0] - pair[0][0]) as f64,
                        (pair[1][1] - pair[0][1]) as f64,
                    )
                })
                .sum::<f64>();
            counts.push(points.len() as u32);
            vertices.extend(points);
        }
        if counts.is_empty() {
            continue;
        }
        layers.push((
            RoadLayer {
                class: match rank {
                    0 => RoadClass::River,
                    1 => RoadClass::Minor,
                    2 => RoadClass::Main,
                    3 => RoadClass::Rail,
                    _ => RoadClass::Power,
                },
                vertices: encode_points(&vertices, unit),
                lines: counts,
            },
            length,
        ));
    }
    Ok(layers)
}

/// Ringene i et polygon etter hverandre: først omrisset, så hullene.
struct Rings {
    points: Vec<[f32; 2]>,
    /// Hvor hvert hull begynner i `points`.
    holes: Vec<usize>,
}

/// Ringene i et polygon, eller `None` når polygonet ikke har noen flate.
///
/// Punktene skal alt ligge på rutenettet filen lagrer, for det er der
/// pipelinen har ryddet flatene. Trekantene lages av de samme punktene som
/// lagres, så de passer nøyaktig.
fn rings(polygon: &Value, unit: f32) -> Result<Option<Rings>> {
    let mut points: Vec<[f32; 2]> = Vec::new();
    let mut holes = Vec::new();
    for (index, ring) in polygon.as_array().into_iter().flatten().enumerate() {
        let mut snapped = snapped(ring, unit)?;
        // Siste punkt i en ring gjentar det første.
        while snapped.len() > 1 && snapped.first() == snapped.last() {
            snapped.pop();
        }
        if snapped.len() < 3 || ring_is_flat(&snapped) {
            if index == 0 {
                return Ok(None);
            }
            continue;
        }
        if index > 0 {
            holes.push(points.len());
        }
        points.extend(snapped);
    }
    Ok((!points.is_empty()).then_some(Rings { points, holes }))
}

/// Punktene i en ring eller en strek i kartkoordinater, uten punkter som
/// gjentar det forrige. Punktene skal alt ligge på rutenettet.
fn snapped(line: &Value, unit: f32) -> Result<Vec<[f32; 2]>> {
    let mut snapped: Vec<[f32; 2]> = Vec::new();
    for at in line.as_array().into_iter().flatten().filter_map(point) {
        let steps = at.map(|axis| (axis / unit as f64).round());
        ensure!(
            (0..2).all(|axis| (steps[axis] * unit as f64 - at[axis]).abs() <= 1e-6 * unit as f64),
            "punktet {at:?} ligger ikke på rutenettet på {unit}. \
             Stemmer unit med rutenettet i tools/pipeline/build.sh?"
        );
        // y vokser nedover i kartet og oppover i kilden.
        let at = [steps[0] as f32 * unit, -steps[1] as f32 * unit];
        if snapped.last() != Some(&at) {
            snapped.push(at);
        }
    }
    Ok(snapped)
}

/// Om ringen har falt sammen til en strek på rutenettet.
fn ring_is_flat(ring: &[[f32; 2]]) -> bool {
    polygon_area(ring, &[]) == 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collection(features: Value) -> Value {
        serde_json::json!({ "type": "FeatureCollection", "features": features })
    }

    fn square(layer: &str, min: Option<u32>, x: f64, side: f64) -> Value {
        serde_json::json!({
            "type": "Feature",
            "properties": { "layer": layer, "min": min },
            "geometry": {
                "type": "Polygon",
                "coordinates": [[[x, 0.0], [x + side, 0.0], [x + side, side], [x, side], [x, 0.0]]],
            },
        })
    }

    #[test]
    fn layers_come_in_drawing_order() {
        let collection = collection(serde_json::json!([
            square("lake", None, 0.0, 50.0),
            square("urban", None, 0.0, 100.0),
            square("elevation", Some(1200), 0.0, 200.0),
            square("forest", None, 0.0, 300.0),
            square("elevation", Some(600), 0.0, 400.0),
        ]));
        let layers = build_layers(&collection, 10.0).unwrap();
        let kinds: Vec<LayerKind> = layers.iter().map(|(layer, _)| layer.kind).collect();
        assert_eq!(
            kinds,
            [
                LayerKind::Elevation(600),
                LayerKind::Elevation(1200),
                LayerKind::Forest,
                LayerKind::Urban,
                LayerKind::Lake,
            ]
        );
        assert_eq!(layers[0].1.area, 400.0 * 400.0);
    }

    #[test]
    fn points_keep_their_place_with_y_down() {
        let collection = collection(serde_json::json!([square("forest", None, 0.0, 110.0)]));
        let layers = build_layers(&collection, 10.0).unwrap();
        let region = Region {
            maps: vec![],
            unit: 10.0,
            layers: layers.into_iter().map(|(layer, _)| layer).collect(),
            roads: vec![],
            heights: None,
            depths: None,
        };
        let loaded = LoadedTerrain::from_region(&region).unwrap();
        assert_eq!(
            loaded.positions,
            [[0.0, 0.0], [110.0, 0.0], [110.0, -110.0], [0.0, -110.0]]
        );
        assert_eq!(loaded.indices.len(), 6);
    }

    #[test]
    fn points_off_the_grid_stop_the_build() {
        let collection = collection(serde_json::json!([square("forest", None, 3.0, 100.0)]));
        assert!(build_layers(&collection, 10.0).is_err());
    }

    #[test]
    fn shapes_without_area_disappear() {
        let flat = serde_json::json!({
            "type": "Feature",
            "properties": { "layer": "forest" },
            "geometry": {
                "type": "Polygon",
                "coordinates": [[[500.0, 0.0], [600.0, 0.0], [700.0, 0.0], [500.0, 0.0]]],
            },
        });
        let collection = collection(serde_json::json!([
            square("forest", None, 0.0, 100.0),
            flat
        ]));
        let layers = build_layers(&collection, 10.0).unwrap();
        assert_eq!(layers[0].1.polygons, 1);
    }

    #[test]
    fn empty_layers_are_left_out() {
        let empty = serde_json::json!({
            "type": "Feature",
            "properties": { "layer": "elevation", "min": 4000 },
            "geometry": null,
        });
        let collection = collection(serde_json::json!([
            square("forest", None, 0.0, 100.0),
            empty
        ]));
        let layers = build_layers(&collection, 10.0).unwrap();
        assert_eq!(layers.len(), 1);
        assert_eq!(layers[0].0.kind, LayerKind::Forest);
    }

    fn road(class: &str, kind: &str, coordinates: Value) -> Value {
        serde_json::json!({
            "type": "Feature",
            "properties": { "road": class },
            "geometry": { "type": kind, "coordinates": coordinates },
        })
    }

    #[test]
    fn roads_come_with_the_main_ones_last() {
        let collection = collection(serde_json::json!([
            road(
                "main",
                "LineString",
                serde_json::json!([[0, 0], [30, 40], [30, 40], [30, 140]])
            ),
            road(
                "minor",
                "MultiLineString",
                serde_json::json!([
                    [[0, 0], [100, 0]],
                    [[200, 0], [200, 0]],
                    [[0, 50], [50, 50]]
                ])
            ),
        ]));
        let roads = build_roads(&collection, 10.0).unwrap();
        let classes: Vec<RoadClass> = roads.iter().map(|(layer, _)| layer.class).collect();
        assert_eq!(classes, [RoadClass::Minor, RoadClass::Main]);
        // Veien som falt sammen til ett punkt er borte.
        assert_eq!(roads[0].0.lines, [2, 2]);
        assert_eq!(roads[0].1, 150.0);
        // Punktet som gjentok det forrige er borte.
        assert_eq!(roads[1].0.lines, [3]);
        assert_eq!(roads[1].1, 150.0);
        let region = Region {
            maps: vec![],
            unit: 10.0,
            layers: vec![],
            roads: roads.into_iter().map(|(layer, _)| layer).collect(),
            heights: None,
            depths: None,
        };
        let loaded = LoadedTerrain::from_region(&region).unwrap();
        // y vokser nedover i kartet.
        assert_eq!(loaded.road_segments[2], [0.0, 0.0, 30.0, -40.0]);
    }

    #[test]
    fn the_railway_is_drawn_above_the_roads_and_the_rivers_below() {
        let lines = collection(serde_json::json!([
            road("rail", "LineString", serde_json::json!([[0, 0], [0, 50]])),
            road("main", "LineString", serde_json::json!([[0, 0], [50, 0]])),
            road("minor", "LineString", serde_json::json!([[0, 0], [50, 50]])),
            road("river", "LineString", serde_json::json!([[0, 50], [50, 0]])),
        ]));
        let lines = build_roads(&lines, 10.0).unwrap();
        let classes: Vec<RoadClass> = lines.iter().map(|(layer, _)| layer.class).collect();
        assert_eq!(
            classes,
            [
                RoadClass::River,
                RoadClass::Minor,
                RoadClass::Main,
                RoadClass::Rail
            ]
        );
    }

    #[test]
    fn roads_off_the_grid_or_of_unknown_class_stop_the_build() {
        let off = collection(serde_json::json!([road(
            "main",
            "LineString",
            serde_json::json!([[0, 0], [33, 40]])
        )]));
        assert!(build_roads(&off, 10.0).is_err());
        let unknown = collection(serde_json::json!([road(
            "sti",
            "LineString",
            serde_json::json!([[0, 0], [30, 40]])
        )]));
        assert!(build_roads(&unknown, 10.0).is_err());
    }

    #[test]
    fn unknown_layers_stop_the_build() {
        let collection = collection(serde_json::json!([square("myr", None, 0.0, 100.0)]));
        assert!(build_layers(&collection, 10.0).is_err());
    }
}
