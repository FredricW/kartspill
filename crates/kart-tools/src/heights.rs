//! Høydene i en terrengfil, som skygger og hever kartet i 3D. Rutenettene
//! lages av `tools/pipeline/build.sh hoyder`. Her tas det bort som ligger
//! langt fra landet det spilles på, for der tegnes kartet knapt.

use anyhow::{Context, Result, ensure};
use kart_core::map::{CONTEXT, LoadedMap};
use kart_core::pack::Pack;
use kart_core::terrain::{HeightMap, Terrain};
use serde_json::Value;
use std::path::Path;

const PACK_DIR: &str = "assets/packs";
/// Så langt fra enhetene på kartet høydene er hele, og så langt unna de er
/// borte, som andel av den lengste siden av kartet.
const WHOLE: f32 = 0.03;
const GONE: f32 = 0.06;

/// Bytter ut høydene i en terrengfil som alt er bygd. Lagene røres ikke.
pub fn replace(definition_path: &str, terrain_path: &str) -> Result<()> {
    let definition: Value = serde_json::from_str(&std::fs::read_to_string(definition_path)?)?;
    let mut terrain = Terrain::decode(&std::fs::read(terrain_path)?)
        .map_err(|error| anyhow::anyhow!("{terrain_path}: {error}"))?;
    for region in definition["regions"].as_array().into_iter().flatten() {
        let maps: Vec<&str> = region["maps"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let built = terrain
            .regions
            .iter_mut()
            .find(|built| built.maps == maps)
            .with_context(|| format!("{terrain_path} mangler {}", maps.join(", ")))?;
        built.heights = for_region(region)?;
    }
    let bytes = terrain.encode();
    std::fs::write(terrain_path, &bytes)?;
    println!("{terrain_path}: {:.0} kB", bytes.len() as f64 / 1000.0);
    Ok(())
}

/// Høydene til et utsnitt i en terrengdefinisjon, eller `None` når det ikke
/// har noen.
pub fn for_region(region: &Value) -> Result<Option<HeightMap>> {
    let Some(path) = region["heights"].as_str() else {
        return Ok(None);
    };
    let header: Value =
        serde_json::from_str(&std::fs::read_to_string(path).with_context(|| path.to_string())?)?;
    let numbers: Vec<f32> = header["bounds"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|value| value.as_f64().map(|value| value as f32))
        .collect();
    let bounds: [f32; 4] = numbers
        .try_into()
        .map_err(|_| anyhow::anyhow!("{path}: bounds skal ha fire tall"))?;
    let step = header["step"].as_f64().context("høydene mangler step")? as f32;
    let image =
        Path::new(path).with_file_name(header["image"].as_str().context("høydene mangler image")?);
    let (size, mut steps) = kart_ui::decode_heights(&std::fs::read(&image)?)
        .with_context(|| format!("{} er ikke et bilde av høyder", image.display()))?;

    let mut near = vec![f32::MAX; steps.len()];
    for name in region["maps"].as_array().into_iter().flatten() {
        let name = name.as_str().context("et utsnitt mangler maps")?;
        mark_units(name, bounds, size, &mut near)?;
    }
    ensure!(near.contains(&0.0), "{path} dekker ikke kartet");
    spread(size, &mut near);
    let side = size[0].max(size[1]) as f32;
    for (step, near) in steps.iter_mut().zip(near) {
        let left = ((GONE - near / side) / (GONE - WHOLE)).clamp(0.0, 1.0);
        *step = (f32::from(*step) * left * left * (3.0 - 2.0 * left)).round() as u16;
    }

    let heights = HeightMap {
        bounds,
        step,
        png: encode(size, &steps)?,
    };
    println!(
        "  høyder           {:>5} x {} ruter, {:>4.0} kB",
        size[0],
        size[1],
        heights.png.len() as f64 / 1000.0
    );
    Ok(Some(heights))
}

/// Setter avstanden til null i rutene som ligger i en enhet på kartet.
fn mark_units(name: &str, bounds: [f32; 4], size: [u32; 2], near: &mut [f32]) -> Result<()> {
    let (dataset, map_id) = name.split_once('/').context("maps er datasett/kart")?;
    let map = std::fs::read_dir(PACK_DIR)?
        .filter_map(|entry| Pack::decode(&std::fs::read(entry.ok()?.path()).ok()?).ok())
        .filter(|pack| pack.meta.dataset == dataset)
        .find_map(|pack| {
            let index = pack.maps.iter().position(|map| map.id == map_id)?;
            LoadedMap::from_pack(&pack, index)
        })
        .with_context(|| format!("fant ikke kartet {name} i {PACK_DIR}"))?;
    let cell = [0, 1].map(|axis| (bounds[axis + 2] - bounds[axis]) / size[axis] as f32);
    // Kartet over havene har ingen enheter på land. Da er alt land med.
    let has_land = dataset != "verden-natur";
    for corners in map.indices.as_chunks::<3>().0 {
        if has_land && map.vertex_units[corners[0] as usize] == CONTEXT {
            continue;
        }
        let triangle = corners.map(|index| {
            let point = map.positions[index as usize];
            [0, 1].map(|axis| (point[axis] - bounds[axis]) / cell[axis])
        });
        let range = |axis: usize| {
            let values = triangle.map(|point| point[axis]);
            let low = values.into_iter().fold(f32::MAX, f32::min).floor().max(0.0) as u32;
            let high = values.into_iter().fold(0.0, f32::max).ceil() as u32;
            low..high.min(size[axis])
        };
        for y in range(1) {
            for x in range(0) {
                let at = [x as f32 + 0.5, y as f32 + 0.5];
                if kart_core::geo::point_in_triangle(at, triangle) {
                    near[(y * size[0] + x) as usize] = 0.0;
                }
            }
        }
    }
    Ok(())
}

/// Fyller ut avstanden til nærmeste rute med null, i ruter. To feiinger, fram
/// og tilbake, gir avstanden på noen få prosent nær.
fn spread([width, height]: [u32; 2], near: &mut [f32]) {
    let (width, height) = (width as isize, height as isize);
    let diagonal = std::f32::consts::SQRT_2;
    let mut sweep = |x: isize, y: isize, way: isize| {
        let mut best = near[(y * width + x) as usize];
        for (dx, dy, step) in [
            (-way, 0, 1.0),
            (0, -way, 1.0),
            (-way, -way, diagonal),
            (way, -way, diagonal),
        ] {
            let (x, y) = (x + dx, y + dy);
            if (0..width).contains(&x) && (0..height).contains(&y) {
                best = best.min(near[(y * width + x) as usize] + step);
            }
        }
        near[(y * width + x) as usize] = best;
    };
    for y in 0..height {
        for x in 0..width {
            sweep(x, y, 1);
        }
    }
    for y in (0..height).rev() {
        for x in (0..width).rev() {
            sweep(x, y, -1);
        }
    }
}

fn encode(size: [u32; 2], steps: &[u16]) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, size[0], size[1]);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Sixteen);
    encoder.set_compression(png::Compression::High);
    let mut writer = encoder.write_header()?;
    let raw: Vec<u8> = steps.iter().flat_map(|step| step.to_be_bytes()).collect();
    writer.write_image_data(&raw)?;
    writer.finish()?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distances_spread_in_every_direction() {
        let mut near = vec![f32::MAX; 81];
        near[4 * 9 + 4] = 0.0;
        spread([9, 9], &mut near);
        assert_eq!(near[4 * 9 + 8], 4.0);
        assert_eq!(near[4], 4.0);
        assert!((near[0] - 4.0 * std::f32::consts::SQRT_2).abs() < 1e-3);
        assert!((near[80] - near[0]).abs() < 1e-3);
    }

    #[test]
    fn an_image_of_heights_survives_a_round_trip() {
        let steps: Vec<u16> = (0..12).map(|step| step * 5000).collect();
        let image = encode([4, 3], &steps).unwrap();
        assert_eq!(kart_ui::decode_heights(&image), Some(([4, 3], steps)));
    }
}
