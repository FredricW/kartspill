//! Høydene i en terrengfil, som skygger og hever kartet i 3D. Rutenettene
//! lages av `tools/pipeline/build.sh hoyder`. Her tas det bort som ligger
//! langt fra landet det spilles på, for der tegnes kartet knapt, og resten
//! deles i et grovt rutenett og finere lag.

use anyhow::{Context, Result, ensure};
use kart_core::heights::{Heights, Near, TILE};
use kart_core::map::{CONTEXT, LoadedMap};
use kart_core::pack::Pack;
use kart_core::sea::SHALLOWEST;
use kart_core::terrain::{DepthMap, HeightLayer, HeightMap, Terrain};
use kart_core::wavelet;
use serde_json::Value;
use std::path::Path;

const PACK_DIR: &str = "assets/packs";
/// Så langt fra enhetene på kartet høydene er hele, og så langt unna de er
/// borte, som andel av den lengste siden av kartet.
const WHOLE: f32 = 0.03;
const GONE: f32 = 0.06;
/// Så mange av de groveste rutene bruker overgangen til en annen høydemodell.
const BLENDED: f32 = 12.0;

/// Bytter ut høydene, dybdene og kildene i en terrengfil som alt er bygd. Lagene røres
/// ikke.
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
        built.depths = depths_for_region(region)?;
    }
    terrain.sources = crate::terrain::sources(&definition);
    let bytes = terrain.encode();
    std::fs::write(terrain_path, &bytes)?;
    println!("{terrain_path}: {:.0} kB", bytes.len() as f64 / 1000.0);
    Ok(())
}

/// Et rutenett fra `tools/pipeline/build.sh hoyder` eller `dybder`: bildene, og
/// en beskrivelse av dem.
struct Grid<'a> {
    path: &'a str,
    header: Value,
    bounds: [f32; 4],
    /// Meter per trinn i bildene.
    step: f32,
    /// Ett trinn for hvert lag, fra det groveste til det fineste.
    rounding: Vec<f32>,
}

impl<'a> Grid<'a> {
    fn open(path: &'a str) -> Result<Self> {
        let header: Value = serde_json::from_str(
            &std::fs::read_to_string(path).with_context(|| path.to_string())?,
        )?;
        let numbers = |name: &str| -> Vec<f32> {
            let values = header[name].as_array().into_iter().flatten();
            values
                .filter_map(|value| value.as_f64().map(|value| value as f32))
                .collect()
        };
        let bounds: [f32; 4] = numbers("bounds")
            .try_into()
            .map_err(|_| anyhow::anyhow!("{path}: bounds skal ha fire tall"))?;
        let step = header["step"]
            .as_f64()
            .with_context(|| format!("{path} mangler step"))? as f32;
        let rounding = numbers("rounding");
        ensure!(!rounding.is_empty(), "{path} mangler rounding");
        Ok(Self {
            path,
            bounds,
            step,
            rounding,
            header,
        })
    }

    /// Størrelsen på et av bildene, og tallene i meter rad for rad.
    fn image(&self, name: &str) -> Result<([u32; 2], Vec<f32>)> {
        let file = self.header[name]
            .as_str()
            .with_context(|| format!("{} mangler {name}", self.path))?;
        let (size, steps) = read(&Path::new(self.path).with_file_name(file))?;
        let meters = steps.into_iter().map(|value| f32::from(value) * self.step);
        Ok((size, meters.collect()))
    }
}

/// Dybdene i havet rundt et utsnitt, eller `None` når det ikke har noen.
pub fn depths_for_region(region: &Value) -> Result<Option<DepthMap>> {
    let Some(path) = region["depths"].as_str() else {
        return Ok(None);
    };
    let grid = Grid::open(path)?;
    let (size, meters) = grid.image("image")?;
    let mut roots: Vec<f32> = meters.into_iter().map(f32::sqrt).collect();
    let land = grid.header["land"]
        .as_array()
        .and_then(|land| {
            Some([
                land.first()?.as_f64()? as f32,
                land.get(1)?.as_f64()? as f32,
            ])
        })
        .with_context(|| format!("{path}: land skal ha to tall"))?;
    let mut inland: Vec<f32> = roots
        .iter()
        .map(|&root| if root > 0.0 { 0.0 } else { f32::MAX })
        .collect();
    spread(size, &mut inland);
    fill_land(size, &mut roots);
    let name = region["maps"][0]
        .as_str()
        .context("et utsnitt mangler maps")?;
    let projection = load_map(name)?.projection;
    for (at, (root, &inland)) in roots.iter_mut().zip(&inland).enumerate() {
        // Kartet over hele verden er rundt, og hjørnene er ikke noe sted.
        let place = [at as u32 % size[0], at as u32 / size[0]];
        let place = [0, 1].map(|axis| {
            let [from, to] = [grid.bounds[axis], grid.bounds[axis + 2]];
            from + (to - from) * (place[axis] as f32 + 0.5) / size[axis] as f32
        });
        let [lon, lat] = projection.to_geo(place);
        let back = projection.to_map(lon, lat);
        let cell = (grid.bounds[2] - grid.bounds[0]) / size[0] as f32;
        if lat.abs() > 90.0 || (back[0] - place[0]).hypot(back[1] - place[1]) > cell {
            *root = 0.0;
            continue;
        }
        // Null betyr land, så selv det grunneste havet er dypere enn det.
        let left = ((land[1] - inland) / (land[1] - land[0])).clamp(0.0, 1.0);
        *root = root.max(SHALLOWEST) * left;
    }
    let mut map = layers(grid.bounds, size, roots, &grid.rounding[..1])?;
    let layer = map.layers.pop().context("mangler lag")?;
    println!(
        "  havdybder        {:>5} x {} ruter, {:>4.0} kB",
        size[0],
        size[1],
        layer.tiles.iter().map(Vec::len).sum::<usize>() as f64 / 1000.0
    );
    Ok(Some(DepthMap {
        bounds: grid.bounds,
        size,
        layer,
    }))
}

/// Fyller rutene uten dybde med snittet av havet rundt. Kysten på kartet er
/// finere enn rutene, så fargen må fortsette litt innenfor den.
fn fill_land(size: [u32; 2], depths: &mut [f32]) {
    if !depths.contains(&0.0) {
        return;
    }
    if size[0].min(size[1]) < 2 {
        let there = depths.iter().filter(|depth| **depth > 0.0);
        let mean = there.clone().sum::<f32>() / there.count().max(1) as f32;
        depths.iter_mut().for_each(|depth| {
            if *depth <= 0.0 {
                *depth = mean;
            }
        });
        return;
    }
    let [width, height] = size.map(|side| side as usize);
    let half = size.map(|side| side.div_ceil(2));
    let mut sums = vec![(0.0, 0.0); (half[0] * half[1]) as usize];
    for (at, &depth) in depths.iter().enumerate().filter(|(_, depth)| **depth > 0.0) {
        let (sum, count) = &mut sums[at / width / 2 * half[0] as usize + at % width / 2];
        *sum += depth;
        *count += 1.0;
    }
    let mut coarse: Vec<f32> = sums
        .into_iter()
        .map(|(sum, count)| sum / f32::max(count, 1.0))
        .collect();
    fill_land(half, &mut coarse);
    // Midt mellom de fire nærmeste grove rutene, så det ikke blir trapper.
    let read = |x: isize, y: isize| {
        let [x, y] = [(x, half[0]), (y, half[1])].map(|(at, side)| at.clamp(0, side as isize - 1));
        coarse[y as usize * half[0] as usize + x as usize]
    };
    for y in 0..height {
        for x in 0..width {
            let depth = &mut depths[y * width + x];
            if *depth > 0.0 {
                continue;
            }
            let [cx, cy] = [x, y].map(|at| at as isize / 2);
            let [dx, dy] = [x, y].map(|at| if at % 2 == 0 { -1 } else { 1 });
            let near = 9.0 * read(cx, cy) + 3.0 * (read(cx + dx, cy) + read(cx, cy + dy));
            *depth = (near + read(cx + dx, cy + dy)) / 16.0;
        }
    }
}

/// Høydene til et utsnitt i en terrengdefinisjon, eller `None` når det ikke
/// har noen.
pub fn for_region(region: &Value) -> Result<Option<HeightMap>> {
    let Some(path) = region["heights"].as_str() else {
        return Ok(None);
    };
    let grid = Grid::open(path)?;
    let (bounds, rounding) = (grid.bounds, &grid.rounding);
    let image = |name: &str| grid.image(name);
    let (finest, mut meters) = image("image")?;
    let halvings = rounding.len() - 1;
    let size = finest.map(|side| side >> halvings);
    ensure!(
        size.map(|side| side << halvings) == finest,
        "{path}: rutene går ikke opp i {halvings} halveringer"
    );

    let mut near = vec![f32::MAX; (size[0] * size[1]) as usize];
    let mut around = vec![f32::MAX; near.len()];
    for name in region["maps"].as_array().into_iter().flatten() {
        let name = name.as_str().context("et utsnitt mangler maps")?;
        mark_units(name, bounds, size, &mut near, &mut around)?;
    }
    ensure!(near.contains(&0.0), "{path} dekker ikke kartet");
    if grid.header["fill"].is_string() {
        let (filled, fill) = image("fill")?;
        ensure!(filled == size, "{path}: fill skal ha de groveste rutene");
        let fill = Heights::new(bounds, size, fill).context("fill er tomt")?;
        fill_gaps(&mut meters, finest, &fill, &around, size);
    }
    spread(size, &mut near);
    let side = size[0].max(size[1]) as f32;
    let whole = near.iter().map(|near| {
        let left = ((GONE - near / side) / (GONE - WHOLE)).clamp(0.0, 1.0);
        left * left * (3.0 - 2.0 * left) * 1000.0
    });
    let whole = Heights::new(bounds, size, whole).context("rutenettet er tomt")?;
    for_each_cell(&mut meters, finest, bounds, |meters, place| {
        *meters *= whole.at(&Near::default(), place, 0.0) / 1000.0;
    });

    let heights = layers(bounds, finest, meters, rounding)?;
    println!(
        "  høyder           {:>5} x {} ruter, {} lag, {:>4.0} kB",
        finest[0],
        finest[1],
        heights.layers.len(),
        heights
            .layers
            .iter()
            .flat_map(|layer| &layer.tiles)
            .map(Vec::len)
            .sum::<usize>() as f64
            / 1000.0
    );
    Ok(Some(heights))
}

/// Besøker rutene som har høyde, med stedet midt i ruten.
fn for_each_cell(
    meters: &mut [f32],
    size: [u32; 2],
    bounds: [f32; 4],
    mut visit: impl FnMut(&mut f32, [f32; 2]),
) {
    let cell = (bounds[2] - bounds[0]) / size[0] as f32;
    for (y, row) in meters.chunks_exact_mut(size[0] as usize).enumerate() {
        for (x, meters) in row.iter_mut().enumerate() {
            if *meters != 0.0 {
                let place = [x, y].map(|part| (part as f32 + 0.5) * cell);
                visit(meters, [bounds[0] + place[0], bounds[1] + place[1]]);
            }
        }
    }
}

/// Setter inn høydene fra `fill` over nabolandene der modellen slutter. Der
/// er den null, og det er den også på havet, så bare rutene som er land på
/// kartet, fylles. Overgangen er gradvis, for modellene er ikke helt enige.
fn fill_gaps(meters: &mut [f32], finest: [u32; 2], fill: &Heights, land: &[f32], size: [u32; 2]) {
    let width = finest[0] as usize;
    let times = width / size[0] as usize;
    let cell = (fill.bounds[2] - fill.bounds[0]) / width as f32;
    // Avstanden til nærmeste grove rute der modellen mangler noe.
    let mut gaps = vec![f32::MAX; land.len()];
    for (index, gap) in gaps.iter_mut().enumerate() {
        let corner = index / size[0] as usize * times * width + index % size[0] as usize * times;
        let row = |y: usize| &meters[corner + y * width..][..times];
        if land[index] == 0.0 && (0..times).any(|y| row(y).contains(&0.0)) {
            *gap = 0.0;
        }
    }
    spread(size, &mut gaps);
    let gaps = gaps.into_iter().map(|gap| gap.min(BLENDED) * 100.0);
    let gaps = Heights::new(fill.bounds, size, gaps).expect("rutenettet er som i fill");
    for (at, meters) in meters.iter_mut().enumerate() {
        let (x, y) = (at % width, at / width);
        if land[y / times * size[0] as usize + x / times] > 0.0 {
            continue;
        }
        let place = [
            fill.bounds[0] + (x as f32 + 0.5) * cell,
            fill.bounds[1] + (y as f32 + 0.5) * cell,
        ];
        let read = |heights: &Heights| heights.at(&Near::default(), place, 0.0);
        // Den nærmeste ruten er helt erstattet, for den er delvis tom.
        let kept = ((read(&gaps) / 100.0 - 1.5) / (BLENDED - 1.5)).clamp(0.0, 1.0);
        if kept < 1.0 {
            let filled = read(fill);
            *meters = filled + (*meters - filled) * kept;
        }
    }
}

/// Deler høydene i lag, ett for hvert tall i `rounding`. Hvert lag får det som
/// mangler når de grovere er pakket ut igjen, så feilene ikke hoper seg opp.
fn layers(
    bounds: [f32; 4],
    finest: [u32; 2],
    meters: Vec<f32>,
    rounding: &[f32],
) -> Result<HeightMap> {
    let highest = meters.iter().copied().fold(0.0, f32::max);
    let mut grids = vec![(finest, meters)];
    while grids.len() < rounding.len() {
        let (size, meters) = &grids[grids.len() - 1];
        grids.push(halved(*size, meters));
    }
    grids.reverse();
    let mut map = HeightMap {
        bounds,
        size: grids[0].0,
        highest: highest.ceil(),
        layers: Vec::new(),
    };
    for (index, ((size, meters), &step)) in grids.iter().zip(rounding).enumerate() {
        let below = (index > 0)
            .then(|| Heights::from_map(&map).context("lagene kan ikke pakkes ut"))
            .transpose()?;
        let below = below.map(|heights| (Near::whole(&heights), heights));
        let cell = (bounds[2] - bounds[0]) / size[0] as f32;
        let tiles = size.map(|side| side.div_ceil(TILE));
        let places = (0..tiles[0] * tiles[1]).map(|index| [index % tiles[0], index / tiles[0]]);
        let tile = |place: [u32; 2]| {
            let [left, top] = place.map(|place| place * TILE);
            let mut empty = true;
            let mut values = Vec::with_capacity((TILE * TILE) as usize);
            for y in top..top + TILE {
                for x in left..left + TILE {
                    let there = x < size[0] && y < size[1];
                    let truth = if there {
                        meters[y as usize * size[0] as usize + x as usize]
                    } else {
                        0.0
                    };
                    empty &= truth == 0.0;
                    let coarse = below
                        .as_ref()
                        .filter(|_| there)
                        .map_or(0.0, |(near, below)| {
                            let place = [
                                bounds[0] + (x as f32 + 0.5) * cell,
                                bounds[1] + (y as f32 + 0.5) * cell,
                            ];
                            below.at(near, place, 1.0 - index as f32)
                        });
                    values.push(truth - coarse);
                }
            }
            if empty {
                Vec::new()
            } else {
                wavelet::pack([TILE; 2], &values, step)
            }
        };
        let tiles = places.map(tile).collect();
        map.layers.push(HeightLayer { step, tiles });
    }

    // Hvor langt det er fra kilden når alt er pakket ut igjen.
    let heights = Heights::from_map(&map).context("høydene kan ikke pakkes ut")?;
    let near = Near::whole(&heights);
    let level = 1.0 - rounding.len() as f32;
    let (size, mut meters) = grids.pop().context("mangler lag")?;
    let (mut squares, mut count) = (0.0, 0.0);
    for_each_cell(&mut meters, size, bounds, |meters, place| {
        squares += f64::from(heights.at(&near, place, level) - *meters).powi(2);
        count += 1.0;
    });
    println!(
        "  snittfeilen er {:.1}",
        (squares / f64::max(count, 1.0)).sqrt()
    );
    Ok(map)
}

/// De samme høydene i ruter som er dobbelt så brede.
fn halved(size: [u32; 2], meters: &[f32]) -> ([u32; 2], Vec<f32>) {
    let width = size[0] as usize;
    let half = size.map(|side| side / 2);
    let mut coarse = Vec::with_capacity((half[0] * half[1]) as usize);
    for rows in meters.chunks_exact(2 * width) {
        let (above, below) = rows.split_at(width);
        let pairs = above
            .as_chunks::<2>()
            .0
            .iter()
            .zip(below.as_chunks::<2>().0);
        coarse.extend(pairs.map(|(a, b)| (a[0] + a[1] + b[0] + b[1]) / 4.0));
    }
    (half, coarse)
}

/// Leser et gråtonebilde med 16 biter: størrelsen, og tallene rad for rad.
fn read(path: &Path) -> Result<([u32; 2], Vec<u16>)> {
    let name = path.display();
    let file = std::fs::File::open(path).with_context(|| name.to_string())?;
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_limits(png::Limits { bytes: usize::MAX });
    let mut reader = decoder.read_info()?;
    let mut bytes = vec![0; reader.output_buffer_size().context("for stort bilde")?];
    let info = reader.next_frame(&mut bytes)?;
    ensure!(
        info.color_type == png::ColorType::Grayscale && info.bit_depth == png::BitDepth::Sixteen,
        "{name} er ikke et gråtonebilde med 16 biter"
    );
    let steps = bytes[..info.buffer_size()].as_chunks::<2>().0;
    let steps = steps.iter().map(|&pair| u16::from_be_bytes(pair)).collect();
    Ok(([info.width, info.height], steps))
}

/// Kartet `name`, som er skrevet som datasett/kart.
fn load_map(name: &str) -> Result<LoadedMap> {
    let (dataset, map_id) = name.split_once('/').context("maps er datasett/kart")?;
    std::fs::read_dir(PACK_DIR)?
        .filter_map(|entry| Pack::decode(&std::fs::read(entry.ok()?.path()).ok()?).ok())
        .filter(|pack| pack.meta.dataset == dataset)
        .find_map(|pack| {
            let index = pack.maps.iter().position(|map| map.id == map_id)?;
            LoadedMap::from_pack(&pack, index)
        })
        .with_context(|| format!("fant ikke kartet {name} i {PACK_DIR}"))
}

/// Setter avstanden til null i rutene som ligger i en enhet på kartet, og i
/// `around` for landet rundt.
fn mark_units(
    name: &str,
    bounds: [f32; 4],
    size: [u32; 2],
    near: &mut [f32],
    around: &mut [f32],
) -> Result<()> {
    let map = load_map(name)?;
    let cell = [0, 1].map(|axis| (bounds[axis + 2] - bounds[axis]) / size[axis] as f32);
    // Kartet over havene har ingen enheter på land. Da er alt land med.
    let has_land = !name.starts_with("verden-natur/");
    for corners in map.indices.as_chunks::<3>().0 {
        let outside = has_land && map.vertex_units[corners[0] as usize] == CONTEXT;
        let marked = if outside { &mut *around } else { &mut *near };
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
                    marked[(y * size[0] + x) as usize] = 0.0;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sea_continues_under_the_land() {
        // Hav til venstre, land til høyre.
        let mut depths: Vec<f32> = (0..64 * 32)
            .map(|at| if at % 64 < 20 { 10.0 } else { 0.0 })
            .collect();
        fill_land([64, 32], &mut depths);
        let row = &depths[16 * 64..][..64];
        assert!(row.iter().all(|depth| (depth - 10.0).abs() < 1e-3));
    }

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
    fn layers_give_the_heights_back() {
        // En rygg på tvers av tre fliser, og hav på resten.
        let size = [640, 320];
        let bounds = [1000.0, -2000.0, 65_000.0, 30_000.0];
        let ridge = |x: u32, y: u32| {
            let away = (x as f32 - 320.0).abs() * 2.0 + (y as f32 - 160.0).abs() * 6.0;
            (900.0 - away + (x as f32 * 0.7).sin() * 60.0).max(0.0)
        };
        let meters: Vec<f32> = (0..size[0] * size[1])
            .map(|at| ridge(at % size[0], at / size[0]))
            .collect();
        let map = layers(bounds, size, meters.clone(), &[4.0, 4.0, 4.0]).unwrap();
        assert_eq!(map.size, [160, 80]);
        assert!(map.layers[2].tiles.iter().any(Vec::is_empty));
        let heights = Heights::from_map(&map).unwrap();
        let near = Near::whole(&heights);
        let mut worst = 0.0f32;
        for (at, &truth) in meters.iter().enumerate() {
            let [x, y] = [at as u32 % size[0], at as u32 / size[0]];
            // Lagene tones ut ytterst.
            if x.min(size[0] - x).min(y).min(size[1] - y) < TILE / 2 {
                continue;
            }
            let place = [
                bounds[0] + (x as f32 + 0.5) * 100.0,
                bounds[1] + (y as f32 + 0.5) * 100.0,
            ];
            worst = worst.max((heights.at(&near, place, -2.0) - truth).abs());
        }
        assert!(worst < 12.0, "{worst}");
    }
}
