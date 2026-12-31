//! Verktøy for kartdata: bygger kartpakker og tegner forhåndsvisninger.

mod emblems;
mod heights;
mod mesh;
mod offscreen;
mod pack;
mod route;
mod screen;
mod terrain;

use anyhow::{Context, Result, bail, ensure};

/// Der terrengfilene ligger, sett fra roten av repoet.
const TERRAIN_DIR: &str = "assets/terrain";

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("pack") => {
            let definition = args.get(2).context("mangler sti til datasettdefinisjon")?;
            let output = args.get(3).context("mangler sti til kartpakke")?;
            pack::build(definition, output)
        }
        Some("terrain") => {
            let definition = args.get(2).context("mangler sti til terrengdefinisjon")?;
            let output = args.get(3).context("mangler sti til terrengfil")?;
            terrain::build(definition, output)
        }
        Some("heights") => {
            let definition = args.get(2).context("mangler sti til terrengdefinisjon")?;
            let terrain = args.get(3).context("mangler sti til terrengfil")?;
            heights::replace(definition, terrain)
        }
        Some("emblems") => {
            let definition = args.get(2).context("mangler sti til emblemdefinisjon")?;
            let output = args.get(3).context("mangler sti til emblemfil")?;
            emblems::build(definition, output, args.get(4).map(String::as_str))
        }
        Some("route") => {
            let pack = args.get(2).context("mangler sti til kartpakke")?;
            route::list(pack, &args[3..])
        }
        Some("icons") => screen::icons(args.get(2).context("mangler mappen ikonene skal til")?),
        Some("preview") => {
            // Valgene står etter de faste argumentene, som `--navn verdi`.
            let Arguments { fixed, flags } = split_flags(&args[2..])?;
            let pack = fixed.first().context("mangler sti til kartpakke")?;
            let board = fixed.get(1).context("mangler brett")?;
            let output = fixed.get(2).context("mangler sti til png")?;
            let size = |i: usize, default: u32| {
                fixed.get(i).and_then(|s| s.parse().ok()).unwrap_or(default)
            };
            let mut options = offscreen::Options {
                width: size(3, 1400),
                height: size(4, 1400),
                palette: None,
                terrain: Vec::new(),
                layers: kart_ui::Layers {
                    elevation: true,
                    ice: true,
                    forest: true,
                    urban: true,
                    lakes: true,
                    rivers: true,
                    roads: kart_ui::Roads::Main,
                    rails: false,
                    power: false,
                },
                zoom: 1.0,
                at: [0.5, 0.5],
                globe: false,
                raised: false,
            };
            let mut picked_layers = false;
            for (name, value) in flags {
                match name {
                    "theme" => {
                        options.palette = Some(match value {
                            "light" => &kart_ui::theme::LIGHT,
                            "dark" => &kart_ui::theme::DARK,
                            other => bail!("ukjent utseende {other}, bruk light eller dark"),
                        })
                    }
                    "terrain" => options.terrain.push(value.to_string()),
                    "layers" => {
                        const LAYERS: [&str; 10] = [
                            "elevation",
                            "ice",
                            "forest",
                            "urban",
                            "lakes",
                            "rivers",
                            "roads",
                            "all-roads",
                            "rails",
                            "power",
                        ];
                        for layer in value.split(',') {
                            ensure!(
                                LAYERS.contains(&layer),
                                "ukjent lag {layer}, bruk {}",
                                LAYERS.join(", ")
                            );
                        }
                        let has = |layer: &str| value.split(',').any(|part| part == layer);
                        options.layers = kart_ui::Layers {
                            elevation: has("elevation"),
                            ice: has("ice"),
                            forest: has("forest"),
                            urban: has("urban"),
                            lakes: has("lakes"),
                            rivers: has("rivers"),
                            roads: if has("all-roads") {
                                kart_ui::Roads::All
                            } else if has("roads") {
                                kart_ui::Roads::Main
                            } else {
                                kart_ui::Roads::Off
                            },
                            rails: has("rails"),
                            power: has("power"),
                        };
                        picked_layers = true;
                    }
                    "zoom" => options.zoom = value.parse().context("zoom skal være et tall")?,
                    "at" => {
                        let (x, y) = value.split_once(',').context("at skrives som x,y")?;
                        options.at = [x.parse()?, y.parse()?];
                    }
                    "view" => {
                        options.raised = match value {
                            "2d" => false,
                            "3d" => true,
                            other => bail!("ukjent visning {other}, bruk 2d eller 3d"),
                        }
                    }
                    "globe" => {
                        options.globe = match value {
                            "on" => true,
                            "off" => false,
                            other => bail!("ukjent verdi {other} for --globe, bruk on eller off"),
                        }
                    }
                    other => bail!("ukjent valg --{other}"),
                }
            }
            // Den som ber om lag uten å si hvor de ligger, får dem som er
            // sjekket inn.
            if (picked_layers || options.raised) && options.terrain.is_empty() {
                for entry in std::fs::read_dir(TERRAIN_DIR).context(TERRAIN_DIR)? {
                    let path = entry?.path();
                    if path.extension().is_some_and(|kind| kind == "kartterreng") {
                        options.terrain.push(path.to_string_lossy().into_owned());
                    }
                }
                options.terrain.sort();
            }
            offscreen::preview(pack, board, output, &options)
        }
        Some("screen") => {
            let Arguments { fixed, flags } = split_flags(&args[2..])?;
            let output = fixed.first().context("mangler sti til png")?;
            let size = |i: usize, default: u32| {
                fixed.get(i).and_then(|s| s.parse().ok()).unwrap_or(default)
            };
            let mut options = screen::Options {
                width: size(1, 390),
                height: size(2, 844),
                scale: 2.0,
                dark: true,
                english: false,
                flat: false,
                online: false,
                steps: Vec::new(),
                film: None,
            };
            for (name, value) in flags {
                match name {
                    "theme" => {
                        options.dark = match value {
                            "light" => false,
                            "dark" => true,
                            other => bail!("ukjent utseende {other}, bruk light eller dark"),
                        }
                    }
                    "lang" => {
                        options.english = match value {
                            "nb" => false,
                            "en" => true,
                            other => bail!("ukjent språk {other}, bruk nb eller en"),
                        }
                    }
                    "view" => {
                        options.flat = match value {
                            "2d" => true,
                            "3d" => false,
                            other => bail!("ukjent visning {other}, bruk 2d eller 3d"),
                        }
                    }
                    "scale" => options.scale = value.parse().context("scale skal være et tall")?,
                    "tap" => {
                        let (x, y) = value.split_once(',').context("tap skrives som x,y")?;
                        let pos = egui::pos2(x.parse()?, y.parse()?);
                        options.steps.push(screen::Step::Tap(pos));
                    }
                    "drag" => {
                        let at: Vec<f32> = value
                            .split(',')
                            .map(str::parse)
                            .collect::<Result<_, _>>()
                            .context("drag skrives som x1,y1,x2,y2")?;
                        let [x1, y1, x2, y2] = at[..] else {
                            bail!("drag skrives som x1,y1,x2,y2");
                        };
                        let (from, to) = (egui::pos2(x1, y1), egui::pos2(x2, y2));
                        options.steps.push(screen::Step::Drag(from, to));
                    }
                    "type" => options.steps.push(screen::Step::Type(value.to_string())),
                    "online" => {
                        options.online = match value {
                            "on" => true,
                            "off" => false,
                            other => bail!("ukjent valg {other}, bruk on eller off"),
                        }
                    }
                    "scroll" => {
                        let down = value.parse().context("scroll skal være et tall")?;
                        options.steps.push(screen::Step::Scroll(down));
                    }
                    "zoom" => {
                        let factor = value.parse().context("zoom skal være et tall")?;
                        options.steps.push(screen::Step::Zoom(factor));
                    }
                    "wait" => {
                        let seconds = value.parse().context("wait skal være et tall")?;
                        options.steps.push(screen::Step::Wait(seconds));
                    }
                    "days" => {
                        let days = value.parse().context("days skal være et helt tall")?;
                        options.steps.push(screen::Step::Days(days));
                    }
                    "settle" => {
                        let seconds = value.parse().context("settle skal være et tall")?;
                        options.steps.push(screen::Step::Settle(seconds));
                    }
                    "position" => {
                        let at: Vec<f64> = value
                            .split(',')
                            .map(str::parse)
                            .collect::<Result<_, _>>()
                            .context("position skrives som lengdegrad,breddegrad")?;
                        let [lon, lat] = at[..] else {
                            bail!("position skrives som lengdegrad,breddegrad");
                        };
                        options.steps.push(screen::Step::Position([lon, lat]));
                    }
                    "travel" => {
                        let at: Vec<f64> = value
                            .split(',')
                            .map(str::parse)
                            .collect::<Result<_, _>>()
                            .context("travel skrives som lengdegrad,breddegrad,sekunder")?;
                        let [lon, lat, seconds] = at[..] else {
                            bail!("travel skrives som lengdegrad,breddegrad,sekunder");
                        };
                        options
                            .steps
                            .push(screen::Step::Travel([lon, lat], seconds as f32));
                    }
                    "film" => options.film = Some(value.parse().context("film skal være et tall")?),
                    other => bail!("ukjent valg --{other}"),
                }
            }
            screen::screen(output, &options)
        }
        _ => bail!(
            "bruk: kart-tools pack <data/datasets/x.json> <ut.kartpack>\n      \
             kart-tools terrain <data/terrain/x.json> <ut.kartterreng>\n      \
             kart-tools heights <data/terrain/x.json> <fil.kartterreng>\n      \
             kart-tools emblems <data/emblems/x.json> <ut.kartemblem> [ark.png]\n      \
             kart-tools icons <mappe>\n      \
             kart-tools preview <kartpakke> <brett> <ut.png> [bredde høyde]\n          \
             [--theme light|dark] [--layers elevation,ice,forest,urban,lakes,rivers,roads|all-roads,rails,power] [--terrain <terrengfil>]\n          \
             [--zoom <tall>] [--at <x,y>] [--globe on|off]\n          \
             [--view 2d|3d]\n      \
             kart-tools screen <ut.png> [bredde høyde] [--theme light|dark] [--lang nb|en] [--view 2d|3d]\n          \
             [--scale <tall>] [--tap <x,y>] [--drag <x1,y1,x2,y2>] [--scroll <punkter>] [--zoom <ganger>]\n          \
             [--wait <sekunder>] [--settle <sekunder>] [--days <dager>] [--film <sekunder>]"
        ),
    }
}

struct Arguments<'a> {
    fixed: Vec<&'a str>,
    /// Navn og verdi for hvert valg.
    flags: Vec<(&'a str, &'a str)>,
}

/// Deler argumentene i de faste og valgene, der et valg er `--navn verdi`.
fn split_flags(args: &[String]) -> Result<Arguments<'_>> {
    let mut fixed = Vec::new();
    let mut flags = Vec::new();
    let mut rest = args.iter().map(String::as_str);
    while let Some(arg) = rest.next() {
        match arg.strip_prefix("--") {
            Some(name) => {
                let value = rest
                    .next()
                    .with_context(|| format!("--{name} mangler verdi"))?;
                flags.push((name, value));
            }
            None => fixed.push(arg),
        }
    }
    Ok(Arguments { fixed, flags })
}
