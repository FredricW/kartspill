//! Verktøy for kartdata. Foreløpig bare spike-kommandoen fra Fase 0.

mod offscreen;

use anyhow::{Context, Result, bail};
use serde_json::Value;
use std::io::Write;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("spike-mesh") => {
            let input = args.get(2).context("mangler sti til GeoJSON")?;
            let output = args.get(3).context("mangler sti til utfil")?;
            spike_mesh(input, output)
        }
        Some("spike-render") => {
            let mesh = args.get(2).context("mangler sti til mesh")?;
            let output = args.get(3).context("mangler sti til png")?;
            let size = |i: usize, default: u32| {
                args.get(i).and_then(|s| s.parse().ok()).unwrap_or(default)
            };
            offscreen::render(mesh, output, size(4, 1179), size(5, 2556))
        }
        _ => bail!(
            "bruk: kart-tools spike-mesh <kommuner.geojson> <ut.mesh>\n      kart-tools spike-render <mesh> <ut.png> [bredde høyde]"
        ),
    }
}

/// Leser Kartverkets kommunefil rått og skriver triangulerte flater og
/// grenselinjer i et enkelt binærformat som spike-appen bygger inn.
///
/// Format (little endian): fire u32 (punkter, indekser, linjestykker, flater),
/// så punkter (x: f32, y: f32, flate: u32), indekser (u32) og linjestykker
/// (ax, ay, bx, by: f32). Koordinatene er meter fra midten av datasettet.
fn spike_mesh(input: &str, output: &str) -> Result<()> {
    let text = std::fs::read_to_string(input)?;
    // Kartverket leverer filen med UTF-8 BOM.
    let text = text.trim_start_matches('\u{feff}');
    let root: Value = serde_json::from_str(text)?;
    let features = root["features"].as_array().context("ingen features")?;

    let mut polygons: Vec<Vec<Vec<[f64; 2]>>> = Vec::new();
    let mut polygon_feature: Vec<u32> = Vec::new();
    let mut lines: Vec<Vec<[f64; 2]>> = Vec::new();
    let mut feature_count = 0u32;

    for feature in features {
        let geometry = &feature["geometry"];
        match geometry["type"].as_str() {
            Some("MultiPolygon") => {
                for polygon in geometry["coordinates"].as_array().into_iter().flatten() {
                    polygons.push(rings(polygon));
                    polygon_feature.push(feature_count);
                }
                feature_count += 1;
            }
            Some("Polygon") => {
                polygons.push(rings(&geometry["coordinates"]));
                polygon_feature.push(feature_count);
                feature_count += 1;
            }
            Some("LineString") => lines.push(points(&geometry["coordinates"])),
            _ => {}
        }
    }

    let (mut min, mut max) = ([f64::MAX; 2], [f64::MIN; 2]);
    for point in polygons.iter().flatten().flatten() {
        for axis in 0..2 {
            min[axis] = min[axis].min(point[axis]);
            max[axis] = max[axis].max(point[axis]);
        }
    }
    let center = [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0];
    // y peker nordover i kildedataene og nedover på skjermen.
    let local = |p: &[f64; 2]| [(p[0] - center[0]) as f32, (center[1] - p[1]) as f32];

    let mut vertices: Vec<([f32; 2], u32)> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    for (polygon, &feature) in polygons.iter().zip(&polygon_feature) {
        let mut flat: Vec<f64> = Vec::new();
        let mut holes: Vec<usize> = Vec::new();
        for (ring_index, ring) in polygon.iter().enumerate() {
            if ring_index > 0 {
                holes.push(flat.len() / 2);
            }
            // Siste punkt gjentar det første i GeoJSON.
            let ring = &ring[..ring.len().saturating_sub(1)];
            for point in ring {
                flat.push(point[0] - center[0]);
                flat.push(point[1] - center[1]);
            }
        }
        let triangles = earcutr::earcut(&flat, &holes, 2)
            .map_err(|error| anyhow::anyhow!("triangulering feilet: {error:?}"))?;
        let base = vertices.len() as u32;
        for pair in flat.as_chunks::<2>().0 {
            vertices.push(([pair[0] as f32, -pair[1] as f32], feature));
        }
        indices.extend(triangles.iter().map(|&i| base + i as u32));
    }

    let mut segments: Vec<[f32; 4]> = Vec::new();
    for line in &lines {
        for pair in line.windows(2) {
            let (a, b) = (local(&pair[0]), local(&pair[1]));
            segments.push([a[0], a[1], b[0], b[1]]);
        }
    }

    let mut out = std::io::BufWriter::new(std::fs::File::create(output)?);
    for count in [
        vertices.len(),
        indices.len(),
        segments.len(),
        feature_count as usize,
    ] {
        out.write_all(&(count as u32).to_le_bytes())?;
    }
    for (position, feature) in &vertices {
        out.write_all(&position[0].to_le_bytes())?;
        out.write_all(&position[1].to_le_bytes())?;
        out.write_all(&feature.to_le_bytes())?;
    }
    for index in &indices {
        out.write_all(&index.to_le_bytes())?;
    }
    for segment in &segments {
        for value in segment {
            out.write_all(&value.to_le_bytes())?;
        }
    }
    out.flush()?;

    println!(
        "{} flater, {} punkter, {} trekanter, {} linjestykker, utstrekning {:.0} x {:.0} km",
        feature_count,
        vertices.len(),
        indices.len() / 3,
        segments.len(),
        (max[0] - min[0]) / 1000.0,
        (max[1] - min[1]) / 1000.0
    );
    Ok(())
}

fn rings(polygon: &Value) -> Vec<Vec<[f64; 2]>> {
    polygon
        .as_array()
        .into_iter()
        .flatten()
        .map(points)
        .collect()
}

fn points(coordinates: &Value) -> Vec<[f64; 2]> {
    coordinates
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| Some([p.get(0)?.as_f64()?, p.get(1)?.as_f64()?]))
        .collect()
}
