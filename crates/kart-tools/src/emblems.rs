//! Bygger emblemfilene fra bildene `tools/pipeline/emblemer.py` henter og en
//! definisjon i `data/emblems`.

use anyhow::{Context, Result, bail, ensure};
use kart_core::emblem::{Emblems, Image, Kind, Set};
use kart_core::pack::Source;
use serde_json::Value;
use std::collections::BTreeMap;

/// Lisenser som ikke krever at opphavet nevnes.
const FREE: [&str; 2] = ["Public domain", "CC0"];

/// Et bilde med fire kanaler per piksel, uten forhåndsmultiplisert alfa.
struct Pixels {
    width: usize,
    height: usize,
    rgba: Vec<u8>,
}

/// `sheet_path` får alle bildene i et rutenett, til å se over før filen
/// sjekkes inn.
pub fn build(definition_path: &str, out_path: &str, sheet_path: Option<&str>) -> Result<()> {
    let definition: Value = serde_json::from_str(&std::fs::read_to_string(definition_path)?)?;
    let text = |value: &Value, key: &str| -> Result<String> {
        Ok(value[key]
            .as_str()
            .with_context(|| format!("mangler {key}"))?
            .to_string())
    };
    let dataset = text(&definition, "dataset")?;
    let registry_path = text(&definition, "registry")?;
    let registry: Value = serde_json::from_str(
        &std::fs::read_to_string(&registry_path).with_context(|| registry_path.clone())?,
    )?;

    let mut sources = Vec::new();
    for source in definition["sources"].as_array().into_iter().flatten() {
        sources.push(Source {
            name: text(source, "name")?,
            license: text(source, "license")?,
            attribution: text(source, "attribution")?,
            url: text(source, "url")?,
        });
    }

    let mut sets = Vec::new();
    for set in definition["sets"].as_array().into_iter().flatten() {
        let level = text(set, "level")?;
        let kind = match text(set, "kind")?.as_str() {
            "flag" => Kind::Flag,
            "arms" => Kind::Arms,
            other => bail!("ukjent slag {other}, bruk flag eller arms"),
        };
        let folder = text(set, "images")?;
        let size = |key: &str| -> Result<usize> {
            Ok(set[key]
                .as_u64()
                .with_context(|| format!("{level} mangler {key}"))? as usize)
        };
        let (max_width, max_height) = (size("width")?, size("height")?);
        let credits_path = text(set, "credits")?;
        let credits: BTreeMap<String, Value> = serde_json::from_str(
            &std::fs::read_to_string(&credits_path).with_context(|| credits_path.clone())?,
        )?;

        let mut images = Vec::new();
        for (code, credit) in &credits {
            let key = format!("{level}:{code}");
            let entity = registry["ids"][&key]
                .as_str()
                .with_context(|| format!("{key} står ikke i {registry_path}"))?;
            let path = format!("{folder}/{code}.png");
            let bytes = std::fs::read(&path)
                .with_context(|| format!("{path} mangler. Kjør tools/pipeline/emblemer.py"))?;
            let pixels = trim(decode(&bytes).with_context(|| path.clone())?)
                .with_context(|| format!("{path} er helt gjennomsiktig"))?;
            let pixels = fit(&pixels, max_width, max_height);
            images.push(Image {
                entity: entity.to_string(),
                width: pixels.width as u16,
                height: pixels.height as u16,
                png: encode(&pixels)?,
            });
            let license = text(credit, "license")?;
            if !FREE.contains(&license.as_str()) {
                let file = text(credit, "file")?;
                sources.push(Source {
                    url: format!(
                        "https://commons.wikimedia.org/wiki/File:{}",
                        file.replace(' ', "_")
                    ),
                    name: file,
                    license,
                    attribution: text(credit, "artist")?,
                });
            }
        }
        ensure!(!images.is_empty(), "{level} har ingen bilder");
        // Registeret har også områder det ikke spørres om. De som mangler
        // bilde, skrives ut, så en som burde hatt det blir sett.
        let prefix = format!("{level}:");
        let missing: Vec<&str> = registry["ids"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(key, _)| key.strip_prefix(&prefix))
            .filter(|code| !credits.contains_key(*code))
            .collect();
        let bytes: usize = images.iter().map(|image| image.png.len()).sum();
        let largest = images
            .iter()
            .map(|image| image.png.len())
            .max()
            .unwrap_or(0);
        println!(
            "{dataset}/{level}: {} bilder, {:.0} kB, største {:.1} kB{}",
            images.len(),
            bytes as f64 / 1000.0,
            largest as f64 / 1000.0,
            if missing.is_empty() {
                String::new()
            } else {
                format!(", uten bilde: {}", missing.join(", "))
            }
        );
        sets.push(Set {
            dataset: dataset.clone(),
            level,
            kind,
            images,
        });
    }
    ensure!(!sets.is_empty(), "definisjonen har ingen sett");

    let emblems = Emblems { sources, sets };
    let bytes = emblems.encode();
    Emblems::decode(&bytes).map_err(|error| anyhow::anyhow!("{error}"))?;
    std::fs::write(out_path, &bytes).with_context(|| out_path.to_string())?;
    println!("{out_path}: {:.0} kB", bytes.len() as f64 / 1000.0);
    if let Some(path) = sheet_path {
        sheet(&emblems, path)?;
    }
    Ok(())
}

/// Tegner alle bildene i et rutenett på halvgrå bunn, så både lyse og mørke
/// kanter synes. Bildene står i samme rekkefølge som i filen.
fn sheet(emblems: &Emblems, path: &str) -> Result<()> {
    const COLUMNS: usize = 20;
    const GAP: usize = 8;
    let images: Vec<Pixels> = emblems
        .sets
        .iter()
        .flat_map(|set| &set.images)
        .map(|image| decode(&image.png))
        .collect::<Result<_>>()?;
    let cell = |side: fn(&Pixels) -> usize| images.iter().map(side).max().unwrap_or(1) + GAP;
    let (cell_width, cell_height) = (cell(|image| image.width), cell(|image| image.height));
    let width = cell_width * COLUMNS.min(images.len()) + GAP;
    let height = cell_height * images.len().div_ceil(COLUMNS) + GAP;
    let mut rgba = [128, 128, 128, 255].repeat(width * height);
    for (index, image) in images.iter().enumerate() {
        let left = GAP + cell_width * (index % COLUMNS);
        let top = GAP + cell_height * (index / COLUMNS);
        for y in 0..image.height {
            for x in 0..image.width {
                let from = (y * image.width + x) * 4;
                let to = ((top + y) * width + left + x) * 4;
                let alpha = image.rgba[from + 3] as u32;
                for channel in 0..3 {
                    let over = image.rgba[from + channel] as u32 * alpha;
                    let under = rgba[to + channel] as u32 * (255 - alpha);
                    rgba[to + channel] = ((over + under + 127) / 255) as u8;
                }
            }
        }
    }
    let file = std::fs::File::create(path).with_context(|| path.to_string())?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&rgba)?;
    writer.finish()?;
    println!("{path}: {} bilder", images.len());
    Ok(())
}

/// Pakker ut en PNG til fire kanaler på åtte biter.
fn decode(bytes: &[u8]) -> Result<Pixels> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(
        png::Transformations::EXPAND | png::Transformations::STRIP_16 | png::Transformations::ALPHA,
    );
    let mut reader = decoder.read_info()?;
    let size = reader.output_buffer_size().context("bildet er for stort")?;
    let mut data = vec![0; size];
    let info = reader.next_frame(&mut data)?;
    data.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => data,
        png::ColorType::GrayscaleAlpha => data
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|&[gray, alpha]| [gray, gray, gray, alpha])
            .collect(),
        other => bail!("uventet fargetype {other:?}"),
    };
    Ok(Pixels {
        width: info.width as usize,
        height: info.height as usize,
        rgba,
    })
}

/// Skjærer bort gjennomsiktige kanter, så alle bildene fyller rammen sin.
/// `None` når ingenting i bildet synes.
fn trim(pixels: Pixels) -> Option<Pixels> {
    let seen = |x: usize, y: usize| pixels.rgba[(y * pixels.width + x) * 4 + 3] > 8;
    let columns: Vec<usize> = (0..pixels.width)
        .filter(|&x| (0..pixels.height).any(|y| seen(x, y)))
        .collect();
    let rows: Vec<usize> = (0..pixels.height)
        .filter(|&y| (0..pixels.width).any(|x| seen(x, y)))
        .collect();
    let (left, right) = (*columns.first()?, *columns.last()?);
    let (top, bottom) = (*rows.first()?, *rows.last()?);
    let width = right - left + 1;
    let rgba = (top..=bottom)
        .flat_map(|y| {
            let start = (y * pixels.width + left) * 4;
            pixels.rgba[start..start + width * 4].iter().copied()
        })
        .collect();
    Some(Pixels {
        width,
        height: bottom - top + 1,
        rgba,
    })
}

/// Skalerer bildet ned til det får plass i rammen. Et bilde som alt får
/// plass, forstørres ikke.
fn fit(pixels: &Pixels, max_width: usize, max_height: usize) -> Pixels {
    let scale = (max_width as f64 / pixels.width as f64)
        .min(max_height as f64 / pixels.height as f64)
        .min(1.0);
    let width = ((pixels.width as f64 * scale).round() as usize).max(1);
    let height = ((pixels.height as f64 * scale).round() as usize).max(1);
    // Hver ny piksel er snittet av flaten den dekker i det gamle bildet.
    // Fargene veies med alfa, så gjennomsiktige piksler ikke farger kanten.
    let spans = |from: usize, to: usize| -> Vec<Vec<(usize, f64)>> {
        let step = from as f64 / to as f64;
        (0..to)
            .map(|index| {
                let (start, end) = (index as f64 * step, (index + 1) as f64 * step);
                (start.floor() as usize..(end.ceil() as usize).min(from))
                    .map(|source| {
                        let covered =
                            (end.min(source as f64 + 1.0) - start.max(source as f64)).max(0.0);
                        (source, covered / step)
                    })
                    .collect()
            })
            .collect()
    };
    let (columns, rows) = (spans(pixels.width, width), spans(pixels.height, height));
    let mut rgba = Vec::with_capacity(width * height * 4);
    for row in &rows {
        for column in &columns {
            let mut sum = [0.0f64; 4];
            for &(y, weight_y) in row {
                for &(x, weight_x) in column {
                    let at = (y * pixels.width + x) * 4;
                    let alpha = pixels.rgba[at + 3] as f64 * weight_x * weight_y;
                    for channel in 0..3 {
                        sum[channel] += pixels.rgba[at + channel] as f64 * alpha;
                    }
                    sum[3] += alpha;
                }
            }
            for channel in 0..3 {
                let value = if sum[3] > 0.0 {
                    sum[channel] / sum[3]
                } else {
                    0.0
                };
                rgba.push(value.round() as u8);
            }
            rgba.push(sum[3].round() as u8);
        }
    }
    Pixels {
        width,
        height,
        rgba,
    }
}

/// Så mange farger et bilde lagres med. Flagg og våpen har få farger, og
/// resten er overgangene langs kantene.
const COLORS: usize = 64;

/// Fargene bildet lagres med, og fargen til hver piksel som nummer i dem.
struct Indexed {
    palette: Vec<[u8; 4]>,
    pixels: Vec<u8>,
}

/// Velger høyst [`COLORS`] farger til bildet. Fargene deles i bokser som
/// kløyves på midten der de spriker mest, til det er mange nok, og hver boks
/// blir til snittet av fargene sine.
fn quantize(pixels: &Pixels) -> Indexed {
    // Usynlige piksler har ingen farge å ta vare på.
    let colors: Vec<[u8; 4]> = pixels
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&color| if color[3] == 0 { [0; 4] } else { color })
        .collect();
    let mut counts: BTreeMap<[u8; 4], usize> = BTreeMap::new();
    for color in &colors {
        *counts.entry(*color).or_default() += 1;
    }
    let spread = |colors: &[([u8; 4], usize)]| -> (usize, u8) {
        (0..4)
            .map(|channel| {
                let values = colors.iter().map(|(color, _)| color[channel]);
                let (low, high) = (values.clone().min(), values.max());
                (channel, high.unwrap_or(0) - low.unwrap_or(0))
            })
            .max_by_key(|&(_, range)| range)
            .unwrap_or((0, 0))
    };
    let mut boxes: Vec<Vec<([u8; 4], usize)>> = vec![counts.into_iter().collect()];
    while boxes.len() < COLORS {
        // Boksen som spriker mest og har mest i seg, deles først.
        let widest = boxes
            .iter()
            .enumerate()
            .filter(|(_, colors)| colors.len() > 1)
            .max_by_key(|(_, colors)| {
                let weight: usize = colors.iter().map(|(_, count)| count).sum();
                spread(colors).1 as usize * weight.isqrt()
            })
            .map(|(index, _)| index);
        let Some(index) = widest else { break };
        let mut colors = boxes.swap_remove(index);
        let (channel, _) = spread(&colors);
        colors.sort_by_key(|(color, _)| color[channel]);
        let half = colors.iter().map(|(_, count)| count).sum::<usize>() / 2;
        let mut before = 0;
        let cut = colors
            .iter()
            .position(|(_, count)| {
                before += count;
                before > half
            })
            .unwrap_or(1)
            .clamp(1, colors.len() - 1);
        let rest = colors.split_off(cut);
        boxes.push(colors);
        boxes.push(rest);
    }
    let palette: Vec<[u8; 4]> = boxes
        .iter()
        .map(|colors| {
            let total: usize = colors.iter().map(|(_, count)| count).sum();
            [0, 1, 2, 3].map(|channel| {
                let sum: usize = colors
                    .iter()
                    .map(|(color, count)| color[channel] as usize * count)
                    .sum();
                ((sum + total / 2) / total) as u8
            })
        })
        .collect();
    let nearest = |color: [u8; 4]| {
        let distance = |other: &[u8; 4]| -> i32 {
            (0..4)
                .map(|channel| (color[channel] as i32 - other[channel] as i32).pow(2))
                .sum()
        };
        (0..palette.len())
            .min_by_key(|&index| distance(&palette[index]))
            .unwrap_or(0) as u8
    };
    let mut cache: BTreeMap<[u8; 4], u8> = BTreeMap::new();
    let pixels = colors
        .iter()
        .map(|&color| *cache.entry(color).or_insert_with(|| nearest(color)))
        .collect();
    Indexed { palette, pixels }
}

/// Pakker bildet som PNG med fargetabell.
fn encode(pixels: &Pixels) -> Result<Vec<u8>> {
    let indexed = quantize(pixels);
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, pixels.width as u32, pixels.height as u32);
    encoder.set_color(png::ColorType::Indexed);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::High);
    // Radfiltrene er laget for fargeverdier og gjør numre i en tabell større.
    encoder.set_filter(png::Filter::NoFilter);
    let colors = indexed.palette.iter();
    encoder.set_palette(
        colors
            .clone()
            .flat_map(|c| [c[0], c[1], c[2]])
            .collect::<Vec<u8>>(),
    );
    encoder.set_trns(colors.map(|color| color[3]).collect::<Vec<u8>>());
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&indexed.pixels)?;
    writer.finish()?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(width: usize, height: usize, color: [u8; 4]) -> Pixels {
        Pixels {
            width,
            height,
            rgba: color.repeat(width * height),
        }
    }

    #[test]
    fn a_png_survives_a_round_trip() {
        let mut pixels = solid(5, 3, [10, 20, 30, 255]);
        pixels.rgba[4..8].copy_from_slice(&[0, 0, 0, 0]);
        let decoded = decode(&encode(&pixels).unwrap()).unwrap();
        assert_eq!((decoded.width, decoded.height), (5, 3));
        assert_eq!(decoded.rgba, pixels.rgba);
    }

    #[test]
    fn many_colors_are_cut_down_to_a_table() {
        // En jevn overgang har flere farger enn tabellen har plass til.
        let mut pixels = solid(200, 1, [0, 0, 0, 255]);
        for (x, pixel) in pixels.rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            pixel[0] = x as u8;
        }
        let indexed = quantize(&pixels);
        assert_eq!(indexed.palette.len(), COLORS);
        // Ingen piksel havner langt fra fargen sin.
        for (x, &index) in indexed.pixels.iter().enumerate() {
            let red = indexed.palette[index as usize][0] as i32;
            assert!((red - x as i32).abs() <= 3, "piksel {x} ble {red}");
        }
    }

    #[test]
    fn clear_edges_are_trimmed_away() {
        let mut pixels = solid(6, 5, [0, 0, 0, 0]);
        for (x, y) in [(2, 1), (3, 1), (2, 2), (3, 2), (2, 3), (3, 3)] {
            pixels.rgba[(y * 6 + x) * 4 + 3] = 255;
        }
        let trimmed = trim(pixels).unwrap();
        assert_eq!((trimmed.width, trimmed.height), (2, 3));
        assert!(trim(solid(4, 4, [9, 9, 9, 0])).is_none());
    }

    #[test]
    fn a_picture_is_scaled_to_fit_the_frame() {
        let fitted = fit(&solid(300, 200, [200, 100, 50, 255]), 120, 120);
        assert_eq!((fitted.width, fitted.height), (120, 80));
        assert!(
            fitted
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| *pixel == [200, 100, 50, 255])
        );
        // Et lite bilde blir stående som det er.
        let small = fit(&solid(30, 20, [1, 2, 3, 255]), 120, 120);
        assert_eq!((small.width, small.height), (30, 20));
    }

    #[test]
    fn clear_pixels_do_not_tint_the_edge() {
        // Venstre halvdel er rød og dekkende, høyre er gjennomsiktig grønn.
        let mut pixels = solid(4, 2, [255, 0, 0, 255]);
        for y in 0..2 {
            for x in 2..4 {
                let at = (y * 4 + x) * 4;
                pixels.rgba[at..at + 4].copy_from_slice(&[0, 255, 0, 0]);
            }
        }
        let fitted = fit(&pixels, 1, 1);
        assert_eq!(fitted.rgba, [255, 0, 0, 128]);
    }
}
