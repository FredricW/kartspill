//! Bygger en kartpakke fra TopoJSON-en mapshaper skriver og en
//! datasettdefinisjon i `data/datasets`.

use anyhow::{Context, Result, bail, ensure};
use kart_core::pack::{
    Arc, Board, Citation, Facts, Feature, Level, LinePart, Lines, Lod, MapGeometry, Names, Pack,
    PackMeta, Plant, Precision, RoadCategory, RoadKind, RoadLink, Roads, Section, Shape, Side,
    Source, Story, Text, encode_points,
};
use kart_core::projection::Projection;
use serde_json::Value;
use std::collections::BTreeMap;

pub fn build(definition_path: &str, out_path: &str) -> Result<()> {
    let definition: Value = serde_json::from_str(&std::fs::read_to_string(definition_path)?)?;
    let text = |key: &str| -> Result<String> {
        Ok(definition[key]
            .as_str()
            .with_context(|| format!("mangler {key}"))?
            .to_string())
    };
    let dataset = text("dataset")?;
    // Ett kart per oppføring i `maps`. Uten `maps` er datasettet ett kart.
    let map_definitions: Vec<Value> = match definition["maps"].as_array() {
        Some(maps) => maps.clone(),
        None => vec![serde_json::json!({
            "id": dataset,
            "topojson": definition["topojson"],
            "projection": definition["projection"],
            "unit": definition["unit"],
        })],
    };
    let mut sources = Vec::new();
    for map in &map_definitions {
        let id = map["id"].as_str().context("kart uten id")?.to_string();
        let path = map["topojson"].as_str().context("kart uten topojson")?;
        let unit = map["unit"].as_f64().context("kart uten unit")? as f32;
        let projection = projection(&map["projection"])
            .with_context(|| format!("kartet {id} mangler projection, eller den er ukjent"))?;
        let topology: Value = serde_json::from_str(
            &std::fs::read_to_string(path).with_context(|| path.to_string())?,
        )?;
        ensure!(
            topology.get("transform").is_none(),
            "TopoJSON må skrives med no-quantization"
        );
        ensure!(
            topology["objects"]["map"]["geometries"].is_array(),
            "{path} mangler laget map"
        );
        sources.push(MapSource {
            id,
            projection,
            unit,
            topology,
        });
    }

    // Enhetene er alle som finnes på minst ett kart, sortert på kode, så
    // rekkefølgen ikke avhenger av mapshaper.
    let mut units: BTreeMap<String, &Value> = BTreeMap::new();
    for source in &sources {
        let mut seen = std::collections::BTreeSet::new();
        for geometry in source.geometries() {
            let properties = &geometry["properties"];
            if properties["kind"] != "unit" {
                continue;
            }
            let code = properties["code"].as_str().unwrap_or_default().to_string();
            ensure!(
                seen.insert(code.clone()),
                "to enheter har koden {code} på kartet {}",
                source.id
            );
            units.entry(code).or_insert(properties);
        }
    }
    let unit_index: BTreeMap<String, u32> = units
        .keys()
        .enumerate()
        .map(|(index, code)| (code.clone(), index as u32))
        .collect();
    if let Some(expected) = definition["expect_units"].as_u64() {
        ensure!(
            units.len() as u64 == expected,
            "ventet {expected} enheter, fant {}",
            units.len()
        );
    }

    let mut registry = Registry::load(&dataset)?;
    let alt = |code: &str| -> Vec<String> {
        definition["alt"][code]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(String::from))
            .collect()
    };
    let cldr = match definition["names"].as_str() {
        Some("cldr") => Some((cldr_names("nb")?, cldr_names("en")?)),
        _ => None,
    };

    // Nivå 1: grupper fra feltet `parent`.
    let parent_level = definition["parent_level"].as_object();
    // Navnet på bokmål og engelsk. Uten `parent_name_en` er de like.
    let mut parents: BTreeMap<String, [String; 2]> = BTreeMap::new();
    if parent_level.is_some() {
        for properties in units.values() {
            let name = |key: &str| properties[key].as_str().unwrap_or_default().to_string();
            let nb = name("parent_name");
            let en = match name("parent_name_en") {
                en if en.is_empty() => nb.clone(),
                en => en,
            };
            parents.insert(name("parent"), [nb, en]);
        }
        if let Some(expected) = definition["expect_parents"].as_u64() {
            ensure!(
                parents.len() as u64 == expected,
                "ventet {expected} grupper, fant {}",
                parents.len()
            );
        }
    }
    let parent_index: BTreeMap<&String, u32> = parents
        .keys()
        .enumerate()
        .map(|(index, code)| (code, index as u32))
        .collect();

    let level_id = |key: &str| {
        definition[key]["id"]
            .as_str()
            .unwrap_or("enhet")
            .to_string()
    };
    let level_names = |key: &str| names_from(&definition[key]["name"]);
    let unit_level_id = level_id("unit_level");
    // Faktafilen har tall per nivå og kode. Se tools/pipeline/fakta.py.
    let facts: Value = match definition["facts"].as_str() {
        Some(path) => {
            serde_json::from_str(&std::fs::read_to_string(path).with_context(|| path.to_string())?)?
        }
        None => Value::Null,
    };
    let mut unit_features = Vec::new();
    for (code, properties) in &units {
        let code = code.as_str();
        let source_name = properties["name"].as_str().unwrap_or_default();
        let (nb, en) = match &cldr {
            Some((nb, en)) => (
                nb.get(code)
                    .cloned()
                    .unwrap_or_else(|| source_name.to_string()),
                en.get(code)
                    .cloned()
                    .unwrap_or_else(|| source_name.to_string()),
            ),
            // Kilden har ett navn, eller et eget på engelsk i `name_en`.
            None => (
                source_name.to_string(),
                properties["name_en"]
                    .as_str()
                    .filter(|name| !name.is_empty())
                    .unwrap_or(source_name)
                    .to_string(),
            ),
        };
        // `rename` i datasettet går foran kilden.
        let renamed = |language: &str, name: String| {
            definition["rename"][code][language]
                .as_str()
                .map_or(name, String::from)
        };
        let (nb, en) = (renamed("nb", nb), renamed("en", en));
        ensure!(!nb.is_empty(), "enheten {code} mangler navn");
        unit_features.push(Feature {
            entity: registry.id(&unit_level_id, code),
            code: code.to_string(),
            names: Names {
                nb,
                en,
                // Kilden kan også ha skrivemåter, skilt med `|`.
                alt: alt(code)
                    .into_iter()
                    .chain(
                        properties["alt"]
                            .as_str()
                            .unwrap_or_default()
                            .split('|')
                            .filter(|alt| !alt.is_empty())
                            .map(String::from),
                    )
                    .collect(),
            },
            parent: parent_index
                .get(
                    &properties["parent"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string(),
                )
                .copied(),
            water: properties["water"] == true,
            facts: facts_of(&facts, &unit_level_id, code)?,
        });
    }
    let mut levels = Vec::new();
    if parent_level.is_some() {
        let id = level_id("parent_level");
        let features = parents
            .iter()
            .map(|(code, [nb, en])| Feature {
                entity: registry.id(&id, code),
                code: code.clone(),
                names: Names {
                    nb: nb.clone(),
                    en: en.clone(),
                    alt: alt(code),
                },
                parent: None,
                water: false,
                facts: group_facts(
                    unit_features
                        .iter()
                        .filter(|unit| unit.parent == Some(parent_index[code]))
                        .map(|unit| &unit.facts),
                ),
            })
            .collect::<Vec<_>>();
        levels.push(Level {
            id,
            name: level_names("parent_level"),
            features,
            backdrop: None,
            lines: false,
        });
    }
    levels.insert(
        0,
        Level {
            id: unit_level_id,
            name: level_names("unit_level"),
            features: unit_features,
            backdrop: None,
            lines: false,
        },
    );

    let unit_parents: Vec<Option<u32>> = levels[0].features.iter().map(|f| f.parent).collect();
    let group_count = parent_level.map(|_| parents.len());
    let mut maps = Vec::new();
    // Om hver forekomst finnes på kartet, per kart og nivå.
    let mut present: BTreeMap<(usize, usize), Vec<bool>> = BTreeMap::new();
    let mut totals = [0usize; 3];
    for (index, source) in sources.iter().enumerate() {
        let built = build_map(source, &unit_index, &unit_parents, group_count)?;
        totals[0] += built.vertices;
        totals[1] += built.geometry.lods[0]
            .shapes
            .iter()
            .map(|s| s.indices.len() / 3)
            .sum::<usize>();
        totals[2] += built.geometry.lods[0].arcs.len();
        present.insert((index, 0), built.present);
        maps.push(built.geometry);
    }

    // Veinett: linjer med veikategori, nummer og slag, per kart.
    let mut road_total = 0;
    for (map_id, path) in definition["roads"].as_object().into_iter().flatten() {
        let map = maps
            .iter_mut()
            .find(|map| &map.id == map_id)
            .with_context(|| format!("veinettet viser til ukjent kart {map_id}"))?;
        let path = path.as_str().context("veifil uten sti")?;
        let collection: Value = serde_json::from_str(
            &std::fs::read_to_string(path).with_context(|| path.to_string())?,
        )?;
        let mut points: Vec<[f32; 2]> = Vec::new();
        let mut links = Vec::new();
        for feature in collection["features"].as_array().into_iter().flatten() {
            let properties = &feature["properties"];
            let category = match properties["category"].as_str() {
                Some("E") => RoadCategory::European,
                Some("R") => RoadCategory::National,
                Some("F") => RoadCategory::County,
                other => bail!("ukjent veikategori {other:?}"),
            };
            let kind = match properties["kind"].as_str() {
                Some("road") => RoadKind::Road,
                Some("motorway") => RoadKind::Motorway,
                Some("ferry") => RoadKind::Ferry,
                other => bail!("ukjent veislag {other:?}"),
            };
            let number = properties["number"].as_u64().unwrap_or(0) as u16;
            for line in polylines(&feature["geometry"])? {
                links.push(RoadLink {
                    vertex_count: line.len() as u32,
                    category,
                    number,
                    kind,
                });
                points.extend(line);
            }
        }
        ensure!(!links.is_empty(), "veinettet for {map_id} er tomt");
        road_total += links.len();
        map.roads = Some(Roads {
            vertices: encode_points(&points, map.unit),
            links,
        });
    }

    // `rank` i kilden sier hvor stor eller høy en forekomst er, og `theme`
    // hva slags flate det er. Brett kan velge på begge.
    let mut ranks: BTreeMap<(usize, String), f64> = BTreeMap::new();
    for (code, properties) in &units {
        if let Some(rank) = properties["rank"].as_f64() {
            ranks.insert((0, code.clone()), rank);
        }
    }

    // Steder og hendelser kan også ha et `theme`, så et brett kan ta dem som
    // hører sammen.
    let mut themes: BTreeMap<(usize, String), String> = BTreeMap::new();

    // `parent` på et punkt er koden til gruppen det ligger i, som fylket. Da kan
    // `per_parent` dele punktene som den deler enhetene.
    let mut point_parents: BTreeMap<(usize, String), u32> = BTreeMap::new();

    // Punktnivåer: steder med navn, lagt oppå et flatenivå.
    let mut point_total = 0;
    for point_level in definition["point_levels"].as_array().into_iter().flatten() {
        let id = point_level["id"].as_str().context("punktnivå uten id")?;
        let backdrop = point_level["backdrop"].as_u64().unwrap_or(0) as u32;
        ensure!(
            (backdrop as usize) < levels.len() && levels[backdrop as usize].backdrop.is_none(),
            "punktnivået {id} har en bakgrunn som ikke er et flatenivå"
        );
        // Per kart: kode til sted. Forekomstene er alle koder, sortert.
        let mut per_map: Vec<BTreeMap<String, [f32; 2]>> = vec![BTreeMap::new(); maps.len()];
        let mut features: BTreeMap<String, Names> = BTreeMap::new();
        // Hvor kjent et mindre sted er. De andre stedene har ikke tallet.
        let mut known: BTreeMap<String, u8> = BTreeMap::new();
        for (map_id, path) in point_level["points"].as_object().into_iter().flatten() {
            let map = maps
                .iter()
                .position(|map| &map.id == map_id)
                .with_context(|| format!("punktnivået {id} viser til ukjent kart {map_id}"))?;
            let path = path.as_str().context("punktfil uten sti")?;
            let collection: Value = serde_json::from_str(
                &std::fs::read_to_string(path).with_context(|| path.to_string())?,
            )?;
            for feature in collection["features"].as_array().into_iter().flatten() {
                let properties = &feature["properties"];
                let code = properties["code"].as_str().context("punkt uten kode")?;
                let at = point(&feature["geometry"]["coordinates"])
                    .with_context(|| format!("punktet {code} mangler koordinater"))?;
                ensure!(
                    properties["name_nb"]
                        .as_str()
                        .is_some_and(|name| !name.is_empty()),
                    "punktet {code} mangler navn"
                );
                ensure!(
                    per_map[map]
                        .insert(code.to_string(), [at[0] as f32, -at[1] as f32])
                        .is_none(),
                    "to punkter har koden {code} på kartet {map_id}"
                );
                if let Some(rank) = properties["rank"].as_f64() {
                    ranks.insert((levels.len(), code.to_string()), rank);
                }
                if let Some(score) = properties["known"].as_u64() {
                    let score = u8::try_from(score)
                        .with_context(|| format!("known for {code} er over 255"))?;
                    known.insert(code.to_string(), score);
                }
                // Et punkt kan ha et `theme`, som hendelsene.
                if let Some(theme) = properties["theme"].as_str() {
                    themes.insert((levels.len(), code.to_string()), theme.to_string());
                }
                if let Some(parent) = properties["parent"].as_str() {
                    let parent = parent_index
                        .get(&parent.to_string())
                        .with_context(|| format!("{code} ligger i ukjent gruppe {parent}"))?;
                    point_parents.insert((levels.len(), code.to_string()), *parent);
                }
                // Skrivemåtene i `alt` på punktnivået kommer foran dem
                // kilden har. `alt` på datasettet gjelder enhetene, og et
                // sted kan ha samme kode som en enhet.
                let mut names = feature_names(properties);
                let own = point_level["alt"][code].as_array().into_iter().flatten();
                names
                    .alt
                    .splice(0..0, own.filter_map(|alt| alt.as_str().map(String::from)));
                features.entry(code.to_string()).or_insert(names);
            }
        }
        // Hendelser og severdigheter: steder med en fortelling, og for
        // hendelsene et spørsmål. Stedet står som lengde- og breddegrad i
        // filen, og legges på kartet her.
        let mut stories: BTreeMap<String, Story> = BTreeMap::new();
        let files = [Kind::Event, Kind::Landmark].into_iter().flat_map(|kind| {
            point_level[kind.key()]
                .as_object()
                .into_iter()
                .flatten()
                // Et kart har én fil eller en liste med filer.
                .flat_map(|(map_id, paths)| {
                    let many = paths.as_array().map(Vec::as_slice);
                    let paths = many.unwrap_or(std::slice::from_ref(paths));
                    paths.iter().map(move |path| (map_id, path))
                })
                .map(move |entry| (kind, entry))
        });
        for (kind, (map_id, path)) in files {
            let map = maps
                .iter()
                .position(|map| &map.id == map_id)
                .with_context(|| format!("punktnivået {id} viser til ukjent kart {map_id}"))?;
            let path = path.as_str().context("fil uten sti")?;
            let file: Value = serde_json::from_str(
                &std::fs::read_to_string(path).with_context(|| path.to_string())?,
            )?;
            let events = file[kind.key()]
                .as_array()
                .with_context(|| format!("{path} mangler {}", kind.key()))?;
            for event in events {
                let event = event_from(event, kind)?;
                let code = event.code;
                let at = maps[map].projection.to_map(event.at[0], event.at[1]);
                let [min_x, min_y, max_x, max_y] = maps[map].bounds;
                ensure!(
                    (min_x..=max_x).contains(&at[0]) && (min_y..=max_y).contains(&at[1]),
                    "{} {code} ligger utenfor kartet {map_id}",
                    kind.noun()
                );
                ensure!(
                    per_map[map].insert(code.clone(), at).is_none(),
                    "to punkter har koden {code} på kartet {map_id}"
                );
                themes.insert((levels.len(), code.clone()), event.theme);
                features.entry(code.clone()).or_insert(event.names);
                stories.insert(code, event.story);
            }
        }
        // En severdighet kan også stå i stedsnavnregisteret, som Grotli. Da
        // er det mindre stedet det samme, og bare severdigheten er med.
        let twins: Vec<String> = known
            .keys()
            .filter(|code| {
                stories.keys().any(|story| {
                    features[story].nb == features[*code].nb
                        && per_map.iter().any(|places| {
                            let at = places.get(story).zip(places.get(*code));
                            at.is_some_and(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]) < SAME_PLACE)
                        })
                })
            })
            .cloned()
            .collect();
        for code in twins {
            known.remove(&code);
            features.remove(&code);
            for places in &mut per_map {
                places.remove(&code);
            }
        }
        ensure!(!features.is_empty(), "punktnivået {id} er tomt");
        let level = levels.len();
        for (map, positions) in per_map.iter().enumerate() {
            maps[map].anchors.push(
                features
                    .keys()
                    .map(|code| positions.get(code).copied().unwrap_or_default())
                    .collect(),
            );
            present.insert(
                (map, level),
                features
                    .keys()
                    .map(|code| positions.contains_key(code))
                    .collect(),
            );
        }
        point_total += features.len();
        levels.push(Level {
            id: id.to_string(),
            name: names_from(&point_level["name"]),
            features: features
                .into_iter()
                .map(|(code, names)| {
                    let story = stories.remove(&code);
                    // En severdighet kan stå på flere nivåer, og er den samme
                    // på alle.
                    let landmark = story.as_ref().is_some_and(|story| !story.asks());
                    Ok(Feature {
                        entity: registry.id(if landmark { LANDMARK_LEVEL } else { id }, &code),
                        facts: Facts {
                            story,
                            known: known.remove(&code),
                            ..facts_of(&facts, id, &code)?
                        },
                        code,
                        names,
                        parent: None,
                        water: false,
                    })
                })
                .collect::<Result<_>>()?,
            backdrop: Some(backdrop),
            lines: false,
        });
    }

    // Linjenivåer: streker med navn, som jernbanelinjer, lagt oppå et
    // flatenivå. Etikettpunktet står midt på den lengste streken.
    let mut line_total = 0;
    for line_level in definition["line_levels"].as_array().into_iter().flatten() {
        let id = line_level["id"].as_str().context("linjenivå uten id")?;
        let backdrop = line_level["backdrop"].as_u64().unwrap_or(0) as u32;
        ensure!(
            (backdrop as usize) < levels.len() && levels[backdrop as usize].backdrop.is_none(),
            "linjenivået {id} har en bakgrunn som ikke er et flatenivå"
        );
        // Per kart: kode til streker. Forekomstene er alle koder, sortert.
        let mut per_map: Vec<BTreeMap<String, Vec<Vec<[f32; 2]>>>> =
            vec![BTreeMap::new(); maps.len()];
        let mut features: BTreeMap<String, Names> = BTreeMap::new();
        for (map_id, path) in line_level["lines"].as_object().into_iter().flatten() {
            let map = maps
                .iter()
                .position(|map| &map.id == map_id)
                .with_context(|| format!("linjenivået {id} viser til ukjent kart {map_id}"))?;
            let path = path.as_str().context("linjefil uten sti")?;
            let collection: Value = serde_json::from_str(
                &std::fs::read_to_string(path).with_context(|| path.to_string())?,
            )?;
            for feature in collection["features"].as_array().into_iter().flatten() {
                let properties = &feature["properties"];
                let code = properties["code"].as_str().context("strek uten kode")?;
                ensure!(
                    properties["name_nb"]
                        .as_str()
                        .is_some_and(|name| !name.is_empty()),
                    "streken {code} mangler navn"
                );
                let parts =
                    polylines(&feature["geometry"]).with_context(|| format!("streken {code}"))?;
                ensure!(!parts.is_empty(), "streken {code} mangler geometri");
                ensure!(
                    per_map[map].insert(code.to_string(), parts).is_none(),
                    "to streker har koden {code} på kartet {map_id}"
                );
                if let Some(rank) = properties["rank"].as_f64() {
                    ranks.insert((levels.len(), code.to_string()), rank);
                }
                if let Some(theme) = properties["theme"].as_str() {
                    themes.insert((levels.len(), code.to_string()), theme.to_string());
                }
                features
                    .entry(code.to_string())
                    .or_insert(feature_names(properties));
            }
        }
        ensure!(!features.is_empty(), "linjenivået {id} er tomt");
        let level = levels.len();
        for (map, lines) in per_map.iter().enumerate() {
            let mut points: Vec<[f32; 2]> = Vec::new();
            let mut parts = Vec::new();
            for (feature, code) in features.keys().enumerate() {
                for line in lines.get(code).into_iter().flatten() {
                    parts.push(LinePart {
                        feature: feature as u32,
                        vertex_count: line.len() as u32,
                    });
                    points.extend(line);
                }
            }
            line_total += parts.len();
            maps[map].anchors.push(
                features
                    .keys()
                    .map(|code| {
                        lines
                            .get(code)
                            .map(|lines| midpoint(lines))
                            .unwrap_or_default()
                    })
                    .collect(),
            );
            present.insert(
                (map, level),
                features
                    .keys()
                    .map(|code| lines.contains_key(code))
                    .collect(),
            );
            if !parts.is_empty() {
                let vertices = encode_points(&points, maps[map].unit);
                maps[map].lines.push(Lines {
                    level: level as u32,
                    vertices,
                    parts,
                });
            }
        }
        levels.push(Level {
            id: id.to_string(),
            name: names_from(&line_level["name"]),
            features: features
                .into_iter()
                .map(|(code, names)| {
                    Ok(Feature {
                        entity: registry.id(id, &code),
                        facts: facts_of(&facts, id, &code)?,
                        code,
                        names,
                        parent: None,
                        water: false,
                    })
                })
                .collect::<Result<_>>()?,
            backdrop: Some(backdrop),
            lines: true,
        });
    }

    let map_index = |board: &Value| -> Result<usize> {
        match board["map"].as_str() {
            Some(id) => maps
                .iter()
                .position(|map| map.id == id)
                .with_context(|| format!("ukjent kart {id}")),
            None => Ok(0),
        }
    };
    // Et brett peker på nivået med nummer eller med id.
    let level_index = |board: &Value| -> Result<usize> {
        match board["level"].as_str() {
            Some(id) => levels
                .iter()
                .position(|level| level.id == id)
                .with_context(|| format!("ukjent nivå {id}")),
            None => Ok(board["level"].as_u64().unwrap_or(0) as usize),
        }
    };
    let board_definitions: Vec<&Value> = definition["boards"]
        .as_array()
        .into_iter()
        .flatten()
        .collect();

    let mut boards = Vec::new();
    for board in &board_definitions {
        let level = level_index(board)?;
        // Seksjonen står på brettet eller på datasettet. Ellers følger den
        // av om nivået er steder eller flater.
        let section = match board["section"].as_str().or(definition["section"].as_str()) {
            Some("natur") => Section::Nature,
            Some(other) => bail!("ukjent seksjon {other}"),
            None if levels[level].backdrop.is_some() => Section::Places,
            None => Section::Areas,
        };
        let id = board["id"].as_str().context("brett uten id")?;
        let name = names_from(&board["name"]);
        let map = map_index(board)?;
        let on_map = present.get(&(map, level));
        let mut all: Vec<u32> = (0..levels[level].features.len() as u32)
            .filter(|&feature| on_map.is_none_or(|on_map| on_map[feature as usize]))
            .collect();
        // `theme` begrenser brettet til ett slag flater, steder eller hendelser.
        if let Some(theme) = board["theme"].as_str() {
            ensure!(
                level == 0 || levels[level].backdrop.is_some(),
                "brettet {id} har theme, men spør verken om flater, steder eller streker"
            );
            all.retain(|&feature| {
                let code = &levels[level].features[feature as usize].code;
                if level == 0 {
                    units[code]["theme"] == theme
                } else {
                    themes.get(&(level, code.clone())).map(String::as_str) == Some(theme)
                }
            });
        }
        // `min_size` tar bare dem kartet setter navnet på i minst denne
        // skriftstørrelsen.
        if let Some(min_size) = board["min_size"].as_f64() {
            ensure!(
                level == 0,
                "brettet {id} har min_size, men spør ikke om flater"
            );
            all.retain(|&feature| {
                units[&levels[0].features[feature as usize].code]["size"]
                    .as_f64()
                    .is_some_and(|size| size >= min_size)
            });
        }
        // `top` tar bare de største eller høyeste.
        if let Some(top) = board["top"].as_u64() {
            let rank = |feature: &u32| {
                let code = levels[level].features[*feature as usize].code.clone();
                ranks.get(&(level, code)).copied().unwrap_or(0.0)
            };
            all.sort_by(|a, b| rank(b).total_cmp(&rank(a)));
            all.truncate(top as usize);
            all.sort();
        }
        // `codes_from` låner kodelisten til et annet brett, for eksempel
        // hovedstedene til landene på et landbrett.
        let codes = match board["codes_from"].as_str() {
            Some(other) => {
                board_definitions
                    .iter()
                    .find(|candidate| candidate["id"] == other)
                    .with_context(|| format!("brettet {id} låner koder fra ukjent brett {other}"))?
                    ["codes"]
                    .as_array()
            }
            None => board["codes"].as_array(),
        };
        // Et brett per fylke: `per_parent` deler enhetene etter nivået over,
        // og `per_within` etter områdene faktaene sier forekomsten ligger i.
        // En fjord på en fylkesgrense er da med i begge fylkene.
        let per_parent = board["per_parent"] == true;
        let per_within = board["per_within"] == true;
        // Et brett som ikke deles opp kan også stå i en gruppe, under en
        // egen overskrift på temasiden.
        let group = board["group"]
            .is_object()
            .then(|| names_from(&board["group"]));
        if per_parent || per_within {
            let group =
                group.with_context(|| format!("brettet {id} deles opp, men har ingen group"))?;
            // Navnet på hver del på bokmål og engelsk, og forekomstene i den.
            let mut parts: Vec<(String, [String; 2], Vec<u32>)> = Vec::new();
            if per_parent {
                // Gruppen hver forekomst hører til.
                let parent_of = |feature: u32| {
                    let feature = &levels[level].features[feature as usize];
                    let point = point_parents.get(&(level, feature.code.clone()));
                    feature.parent.or(point.copied())
                };
                ensure!(
                    all.iter().all(|&feature| parent_of(feature).is_some()),
                    "brettet {id} har per_parent, men ikke alt det spør om hører til en gruppe"
                );
                for (parent_index, parent) in levels[1].features.iter().enumerate() {
                    let members = all
                        .iter()
                        .copied()
                        .filter(|&feature| parent_of(feature) == Some(parent_index as u32))
                        .collect();
                    let names = [parent.names.nb.clone(), parent.names.en.clone()];
                    parts.push((parent.code.clone(), names, members));
                }
            } else {
                let mut areas: BTreeMap<&str, Vec<u32>> = BTreeMap::new();
                for &feature in &all {
                    for area in &levels[level].features[feature as usize].facts.within {
                        areas.entry(area).or_default().push(feature);
                    }
                }
                for (area, members) in areas {
                    let names = [area.to_string(), area.to_string()];
                    parts.push((slug(area), names, members));
                }
            }
            for (code, [nb, en], members) in parts {
                if members.len() < 4 {
                    continue; // for få til en runde
                }
                boards.push(Board {
                    id: format!("{id}-{code}"),
                    name: Names {
                        nb: name.nb.replace("{}", &nb),
                        en: name.en.replace("{}", &en),
                        alt: vec![],
                    },
                    map: map as u32,
                    level: level as u32,
                    section,
                    group: Some(group.clone()),
                    features: members,
                });
            }
        } else if let Some(codes) = codes {
            let mut features = Vec::new();
            for code in codes.iter().filter_map(Value::as_str) {
                let feature = levels[level]
                    .features
                    .iter()
                    .position(|feature| feature.code == code)
                    .with_context(|| format!("brettet {id} spør om ukjent kode {code}"))?;
                features.push(feature as u32);
            }
            boards.push(Board {
                id: id.to_string(),
                name,
                map: map as u32,
                level: level as u32,
                section,
                group,
                features,
            });
        } else {
            boards.push(Board {
                id: id.to_string(),
                name,
                map: map as u32,
                level: level as u32,
                section,
                group,
                features: all,
            });
        }
    }

    for board in &boards {
        ensure!(!board.features.is_empty(), "brettet {} er tomt", board.id);
        let Some(on_map) = present.get(&(board.map as usize, board.level as usize)) else {
            continue;
        };
        for &feature in &board.features {
            ensure!(
                on_map[feature as usize],
                "brettet {} spør om {}, som ikke finnes på kartet",
                board.id,
                levels[board.level as usize].features[feature as usize].code
            );
        }
    }

    let pack = Pack {
        meta: PackMeta {
            dataset: dataset.clone(),
            valid_from: text("valid_from")?,
            label: text("label")?,
            revision: definition["revision"].as_u64().unwrap_or(1) as u32,
            sources: definition["sources"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|s| Source {
                    name: s["name"].as_str().unwrap_or_default().into(),
                    license: s["license"].as_str().unwrap_or_default().into(),
                    attribution: s["attribution"].as_str().unwrap_or_default().into(),
                    url: s["url"].as_str().unwrap_or_default().into(),
                })
                .collect(),
        },
        levels,
        maps,
        boards,
    };

    let bytes = pack.encode();
    ensure!(
        Pack::decode(&bytes).as_ref() == Ok(&pack),
        "pakken overlever ikke en tur-retur"
    );
    std::fs::write(out_path, &bytes)?;
    registry.save()?;
    println!(
        "{out_path}: {} enheter, {} grupper, {} steder, {} streker, {} kart, {} brett, {} punkter, {} trekanter, {} buer, {} veilenker, {:.0} kB",
        pack.levels[0].features.len(),
        group_count.unwrap_or(0),
        point_total,
        line_total,
        pack.maps.len(),
        pack.boards.len(),
        totals[0],
        totals[1],
        totals[2],
        road_total,
        bytes.len() as f64 / 1000.0
    );
    Ok(())
}

/// Projeksjonen i en datasettdefinisjon: `{"utm": 33}`,
/// `{"laea": [breddegrad, lengdegrad]}` eller `{"equal_earth": lengdegrad}`.
/// Den må være den `tools/pipeline/build.sh` projiserer kartet med.
fn projection(value: &Value) -> Option<Projection> {
    if let Some(lon) = value["equal_earth"].as_f64() {
        return (-180.0..=180.0)
            .contains(&lon)
            .then_some(Projection::EqualEarth { lon });
    }
    if let Some(zone) = value["utm"].as_u64() {
        return (1..=60)
            .contains(&zone)
            .then_some(Projection::Utm { zone: zone as u8 });
    }
    let [lat, lon] = point(&value["laea"])?;
    Some(Projection::Laea { lat, lon })
}

struct MapSource {
    id: String,
    projection: Projection,
    unit: f32,
    topology: Value,
}

impl MapSource {
    fn geometries(&self) -> impl Iterator<Item = &Value> {
        self.topology["objects"]["map"]["geometries"]
            .as_array()
            .into_iter()
            .flatten()
    }
}

struct BuiltMap {
    geometry: MapGeometry,
    /// Om hver enhet har en flate på dette kartet.
    present: Vec<bool>,
    vertices: usize,
}

/// Geometrien til ett kart: hvert polygon blir én flate med trekanter.
fn build_map(
    source: &MapSource,
    unit_index: &BTreeMap<String, u32>,
    unit_parents: &[Option<u32>],
    group_count: Option<usize>,
) -> Result<BuiltMap> {
    let unit = source.unit;
    let arcs_raw: Vec<Vec<[f64; 2]>> = source.topology["arcs"]
        .as_array()
        .context("TopoJSON uten arcs")?
        .iter()
        .map(|arc| {
            arc.as_array()
                .into_iter()
                .flatten()
                .filter_map(point)
                .collect()
        })
        .collect();
    let ring_points = |ring: &Value| -> Vec<[f32; 2]> {
        let mut points: Vec<[f32; 2]> = Vec::new();
        for reference in ring
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_i64)
        {
            let (index, reversed) = if reference < 0 {
                (!reference as usize, true)
            } else {
                (reference as usize, false)
            };
            let arc = &arcs_raw[index];
            let mut arc_points: Vec<[f32; 2]> =
                arc.iter().map(|p| [p[0] as f32, -p[1] as f32]).collect();
            if reversed {
                arc_points.reverse();
            }
            // Første punkt i en bue er siste punkt i den forrige.
            let skip = usize::from(!points.is_empty());
            points.extend(arc_points.into_iter().skip(skip));
        }
        points.pop(); // siste punkt gjentar det første
        points
    };

    let mut arc_sides: Vec<Vec<Side>> = vec![Vec::new(); arcs_raw.len()];
    let mut vertices: Vec<[f32; 2]> = Vec::new();
    let mut shapes: Vec<Shape> = Vec::new();
    let mut triangles_per_unit: Vec<Vec<[[f32; 2]; 3]>> = vec![Vec::new(); unit_index.len()];

    for geometry in source.geometries() {
        let properties = &geometry["properties"];
        let feature = match properties["kind"].as_str() {
            Some("unit") => Some(unit_index[properties["code"].as_str().unwrap_or_default()]),
            _ => None,
        };
        let side = feature.map_or(Side::Context, Side::Unit);
        let polygons: Vec<&Value> = match geometry["type"].as_str() {
            Some("Polygon") => vec![&geometry["arcs"]],
            Some("MultiPolygon") => geometry["arcs"].as_array().into_iter().flatten().collect(),
            other => bail!("uventet geometritype {other:?}"),
        };
        for polygon in polygons {
            let mut flat: Vec<f64> = Vec::new();
            let mut holes = Vec::new();
            let mut points: Vec<[f32; 2]> = Vec::new();
            for (ring_index, ring) in polygon.as_array().into_iter().flatten().enumerate() {
                for reference in ring
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_i64)
                {
                    let index = if reference < 0 { !reference } else { reference } as usize;
                    if !arc_sides[index].contains(&side) {
                        arc_sides[index].push(side);
                    }
                }
                let ring = ring_points(ring);
                if ring_index > 0 {
                    holes.push(points.len());
                }
                flat.extend(ring.iter().flat_map(|p| [p[0] as f64, p[1] as f64]));
                points.extend(ring);
            }
            if points.len() < 3 {
                continue;
            }
            let mut indices = earcutr::earcut(&flat, &holes, 2)
                .map_err(|error| anyhow::anyhow!("triangulering feilet: {error:?}"))?;
            let odd = crate::mesh::refine(&points, &mut indices);
            // En slik trekant vrenges når kartet krummer, og gir en strek
            // tvers over halvgjennomsiktige flater.
            ensure!(
                odd == 0,
                "{odd} trekanter er uten flate eller ligger feil vei i {}",
                properties["code"]
            );
            let ring_area = polygon_area(&points, &holes);
            let triangle_area: f64 = indices
                .as_chunks::<3>()
                .0
                .iter()
                .map(|t| triangle_area([points[t[0]], points[t[1]], points[t[2]]]))
                .sum();
            ensure!(
                (ring_area - triangle_area).abs() <= ring_area * 0.002 + 1.0,
                "trekantene dekker ikke flaten i {}: {ring_area:.0} mot {triangle_area:.0}",
                properties["code"]
            );
            if let Some(feature) = feature {
                triangles_per_unit[feature as usize].extend(
                    indices
                        .as_chunks::<3>()
                        .0
                        .iter()
                        .map(|t| [points[t[0]], points[t[1]], points[t[2]]]),
                );
            }
            shapes.push(Shape {
                feature,
                vertex_count: points.len() as u32,
                indices: indices.iter().map(|&i| i as u32).collect(),
            });
            vertices.extend(points);
        }
    }

    let mut arc_points: Vec<[f32; 2]> = Vec::new();
    let mut arcs = Vec::new();
    for (arc, sides) in arcs_raw.iter().zip(&arc_sides) {
        let sides = match sides.as_slice() {
            [] => continue, // buen brukes ikke av noen flate
            [one] => [*one, Side::Sea],
            [one, two, ..] => [*one, *two],
        };
        arcs.push(Arc {
            vertex_count: arc.len() as u32,
            sides,
        });
        arc_points.extend(arc.iter().map(|p| [p[0] as f32, -p[1] as f32]));
    }

    let mut bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for vertex in &vertices {
        bounds = [
            bounds[0].min(vertex[0]),
            bounds[1].min(vertex[1]),
            bounds[2].max(vertex[0]),
            bounds[3].max(vertex[1]),
        ];
    }

    // Enheter som ikke er med på kartet får et etikettpunkt i origo. Det
    // brukes aldri, fordi brettene bare spør om enheter som finnes.
    let present: Vec<bool> = triangles_per_unit.iter().map(|t| !t.is_empty()).collect();
    let mut anchors = vec![
        triangles_per_unit
            .iter()
            .map(|t| anchor(t))
            .collect::<Vec<_>>(),
    ];
    if let Some(count) = group_count {
        let mut grouped: Vec<Vec<[[f32; 2]; 3]>> = vec![Vec::new(); count];
        for (parent, triangles) in unit_parents.iter().zip(&triangles_per_unit) {
            if let Some(parent) = parent {
                grouped[*parent as usize].extend(triangles.iter().copied());
            }
        }
        anchors.push(grouped.iter().map(|t| anchor(t)).collect());
    }

    Ok(BuiltMap {
        geometry: MapGeometry {
            id: source.id.clone(),
            projection: source.projection,
            unit,
            bounds,
            lods: vec![Lod {
                tolerance: 0.0,
                vertices: encode_points(&vertices, unit),
                shapes,
                arc_vertices: encode_points(&arc_points, unit),
                arcs,
            }],
            anchors,
            roads: None,
            lines: Vec::new(),
        },
        present,
        vertices: vertices.len(),
    })
}

/// Faktaene for én forekomst, fra faktafilen. Uten oppføring er de tomme.
fn facts_of(facts: &Value, level: &str, code: &str) -> Result<Facts> {
    let entry = &facts[level][code];
    if entry.is_null() {
        return Ok(Facts::default());
    }
    for key in entry.as_object().into_iter().flatten().map(|(key, _)| key) {
        ensure!(
            [
                "population",
                "area",
                "height",
                "length",
                "capital",
                "within",
                "plant"
            ]
            .contains(&key.as_str()),
            "ukjent faktum {key} for {level} {code}"
        );
    }
    Ok(Facts {
        population: entry["population"].as_u64().map(|value| value as u32),
        area: entry["area"].as_f64().map(|value| value as f32),
        height: entry["height"].as_u64().map(|value| value as u16),
        length: entry["length"].as_f64().map(|value| value as f32),
        capital: entry["capital"]
            .is_object()
            .then(|| names_from(&entry["capital"])),
        within: entry["within"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|value| value.as_str().map(String::from))
            .collect(),
        story: None,
        known: None,
        plant: plant_of(&entry["plant"]).with_context(|| format!("{level} {code}"))?,
    })
}

/// Faktaene om et kraftverk, eller `None` når forekomsten ikke er det.
fn plant_of(value: &Value) -> Result<Option<Plant>> {
    if value.is_null() {
        return Ok(None);
    }
    let whole = |key: &str| -> Result<Option<u16>> {
        let Some(number) = value[key].as_u64() else {
            ensure!(value[key].is_null(), "{key} er ikke et helt tall");
            return Ok(None);
        };
        Ok(Some(
            u16::try_from(number).with_context(|| format!("{key} er for stort"))?,
        ))
    };
    let megawatts = value["mw"].as_f64().context("kraftverk uten mw")? as f32;
    ensure!(megawatts >= 0.0, "kraftverket har negativ effekt");
    Ok(Some(Plant {
        megawatts,
        head: whole("head")?,
        turbines: whole("turbines")?,
        since: whole("since")?,
    }))
}

/// Nivået severdighetene får id-ene sine fra i registeret.
const LANDMARK_LEVEL: &str = "landemerke";

/// Et mindre sted og en severdighet med samme navn er det samme når de ligger
/// nærmere hverandre enn dette, i meter.
const SAME_PLACE: f32 = 5000.0;

/// Om en fil har hendelser eller severdigheter.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// Se `data/events/POLICY-hendelser.md`.
    Event,
    /// Se `data/landmarks/POLICY-severdigheter.md`.
    Landmark,
}

impl Kind {
    /// Nøkkelen i datasettdefinisjonen og i filen.
    fn key(self) -> &'static str {
        match self {
            Self::Event => "events",
            Self::Landmark => "landmarks",
        }
    }

    /// Ordet i feilmeldingene.
    fn noun(self) -> &'static str {
        match self {
            Self::Event => "hendelsen",
            Self::Landmark => "severdigheten",
        }
    }
}

/// Én hendelse i en hendelsesfil, eller én severdighet.
struct Event {
    code: String,
    theme: String,
    /// Lengde- og breddegrad i grader.
    at: [f64; 2],
    /// Tittelen på hendelsen, eller navnet på severdigheten.
    names: Names,
    story: Story,
}

fn event_from(value: &Value, kind: Kind) -> Result<Event> {
    let noun = kind.noun();
    let code = value["code"]
        .as_str()
        .with_context(|| format!("{noun} uten kode"))?
        .to_string();
    // En hendelse har tittel, spørsmål og år. En severdighet har navn.
    let fields: &[&str] = match kind {
        Kind::Event => &["title", "question", "year"],
        Kind::Landmark => &["name"],
    };
    for key in value.as_object().into_iter().flatten().map(|(key, _)| key) {
        ensure!(
            [
                "code",
                "theme",
                "at",
                "place",
                "text",
                "source",
                "precision",
                "note"
            ]
            .contains(&key.as_str())
                || fields.contains(&key.as_str()),
            "ukjent felt {key} i {noun} {code}"
        );
    }
    // Tekstene må få plass i kortene på en telefon.
    let text = |key: &str, longest: usize| -> Result<Text> {
        let read = |language: &str| -> Result<String> {
            let text = value[key][language].as_str().unwrap_or_default().trim();
            ensure!(
                !text.is_empty(),
                "{noun} {code} mangler {key} på {language}"
            );
            ensure!(
                text.chars().count() <= longest,
                "{key} på {language} i {noun} {code} er lengre enn {longest} tegn"
            );
            Ok(text.to_string())
        };
        Ok(Text {
            nb: read("nb")?,
            en: read("en")?,
        })
    };
    let title = match kind {
        Kind::Event => text("title", 40)?,
        Kind::Landmark => text("name", 40)?,
    };
    let [lon, lat] = point(&value["at"]).with_context(|| format!("{noun} {code} mangler at"))?;
    ensure!(
        (-180.0..=180.0).contains(&lon) && (-90.0..=90.0).contains(&lat),
        "{noun} {code} har at utenfor kloden. Rekkefølgen er lengdegrad, breddegrad"
    );
    let source = &value["source"];
    let url = source["url"].as_str().unwrap_or_default();
    ensure!(
        url.starts_with("https://"),
        "kilden til {noun} {code} er ikke en https-adresse"
    );
    let source_name = source["name"].as_str().unwrap_or_default();
    ensure!(
        !source_name.is_empty(),
        "kilden til {noun} {code} mangler navn"
    );
    Ok(Event {
        theme: value["theme"]
            .as_str()
            .with_context(|| format!("{noun} {code} mangler theme"))?
            .to_string(),
        at: [lon, lat],
        names: Names {
            nb: title.nb,
            en: title.en,
            alt: vec![],
        },
        story: Story {
            question: match kind {
                Kind::Event => text("question", 80)?,
                Kind::Landmark => Text::default(),
            },
            place: text("place", 60)?,
            year: match &value["year"] {
                Value::Null => None,
                year => Some(
                    year.as_i64()
                        .and_then(|year| i16::try_from(year).ok())
                        .with_context(|| format!("{noun} {code} har et ugyldig år"))?,
                ),
            },
            text: text("text", 220)?,
            source: Citation {
                name: source_name.to_string(),
                url: url.to_string(),
            },
            precision: match value["precision"].as_str() {
                Some("exact") => Precision::Exact,
                Some("near") => Precision::Near,
                Some("rough") => Precision::Rough,
                other => bail!("{noun} {code} har ukjent precision {other:?}"),
            },
        },
        code,
    })
}

/// Faktaene for en gruppe: summen av folketall og areal i enhetene, hvis
/// alle har dem.
fn group_facts<'a>(members: impl Iterator<Item = &'a Facts>) -> Facts {
    let members: Vec<&Facts> = members.collect();
    Facts {
        population: members.iter().map(|facts| facts.population).sum(),
        area: members.iter().map(|facts| facts.area).sum(),
        ..Facts::default()
    }
}

/// Strekene i en GeoJSON-geometri, i kartets koordinater med y nedover.
/// Streker med færre enn to punkter er ikke med.
fn polylines(geometry: &Value) -> Result<Vec<Vec<[f32; 2]>>> {
    let lines: Vec<&Value> = match geometry["type"].as_str() {
        Some("LineString") => vec![&geometry["coordinates"]],
        Some("MultiLineString") => geometry["coordinates"]
            .as_array()
            .into_iter()
            .flatten()
            .collect(),
        other => bail!("uventet geometri {other:?}, ventet streker"),
    };
    Ok(lines
        .into_iter()
        .map(|line| {
            line.as_array()
                .into_iter()
                .flatten()
                .filter_map(point)
                .map(|at| [at[0] as f32, -at[1] as f32])
                .collect::<Vec<_>>()
        })
        .filter(|line| line.len() >= 2)
        .collect())
}

/// Punktet midt på den lengste av strekene, målt langs den.
fn midpoint(lines: &[Vec<[f32; 2]>]) -> [f32; 2] {
    let length = |line: &[[f32; 2]]| -> f32 {
        line.windows(2)
            .map(|pair| (pair[1][0] - pair[0][0]).hypot(pair[1][1] - pair[0][1]))
            .sum()
    };
    let Some(longest) = lines.iter().max_by(|a, b| length(a).total_cmp(&length(b))) else {
        return [0.0; 2];
    };
    let mut left = length(longest) / 2.0;
    for pair in longest.windows(2) {
        let step = (pair[1][0] - pair[0][0]).hypot(pair[1][1] - pair[0][1]);
        if step >= left && step > 0.0 {
            let t = left / step;
            return [
                pair[0][0] + (pair[1][0] - pair[0][0]) * t,
                pair[0][1] + (pair[1][1] - pair[0][1]) * t,
            ];
        }
        left -= step;
    }
    longest[longest.len() - 1]
}

/// Navnene til et sted eller en strek i en GeoJSON-fil: `name_nb`, `name_en`
/// og `alt`, der flere skrivemåter er skilt med `|`.
fn feature_names(properties: &Value) -> Names {
    let name = |key: &str| properties[key].as_str().unwrap_or_default().to_string();
    Names {
        nb: name("name_nb"),
        en: match name("name_en") {
            en if en.is_empty() => name("name_nb"),
            en => en,
        },
        alt: name("alt")
            .split('|')
            .filter(|alt| !alt.is_empty())
            .map(String::from)
            .collect(),
    }
}

pub(crate) fn point(value: &Value) -> Option<[f64; 2]> {
    Some([value.get(0)?.as_f64()?, value.get(1)?.as_f64()?])
}

/// Navnet med små bokstaver og bindestreker, til bruk i en brett-id.
fn slug(name: &str) -> String {
    name.to_lowercase()
        .chars()
        .map(|c| match c {
            'æ' => 'e',
            'ø' => 'o',
            'å' => 'a',
            c if c.is_alphanumeric() => c,
            _ => '-',
        })
        .collect()
}

fn names_from(value: &Value) -> Names {
    Names {
        nb: value["nb"].as_str().unwrap_or_default().into(),
        en: value["en"].as_str().unwrap_or_default().into(),
        alt: vec![],
    }
}

fn cldr_names(locale: &str) -> Result<BTreeMap<String, String>> {
    let path = format!(".cache/sources/cldr_{locale}.json");
    let root: Value =
        serde_json::from_str(&std::fs::read_to_string(&path).with_context(|| path.clone())?)?;
    let territories = root["main"][locale]["localeDisplayNames"]["territories"]
        .as_object()
        .context("uventet CLDR-format")?;
    Ok(territories
        .iter()
        .filter(|(code, _)| code.len() == 2)
        .filter_map(|(code, name)| Some((code.clone(), name.as_str()?.to_string())))
        .collect())
}

pub(crate) fn triangle_area(t: [[f32; 2]; 3]) -> f64 {
    let [a, b, c] = t.map(|p| [p[0] as f64, p[1] as f64]);
    ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs() / 2.0
}

/// Arealet av et polygon med hull. `holes` er startindeksen til hvert hull.
pub(crate) fn polygon_area(points: &[[f32; 2]], holes: &[usize]) -> f64 {
    let mut starts = vec![0];
    starts.extend_from_slice(holes);
    starts.push(points.len());
    let ring_area = |ring: &[[f32; 2]]| -> f64 {
        let mut sum = 0.0;
        for i in 0..ring.len() {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            sum += a[0] as f64 * b[1] as f64 - b[0] as f64 * a[1] as f64;
        }
        sum.abs() / 2.0
    };
    let mut total = ring_area(&points[starts[0]..starts[1]]);
    for pair in starts[1..].windows(2) {
        total -= ring_area(&points[pair[0]..pair[1]]);
    }
    total
}

/// Et punkt inne i flaten som passer til etikett og merke: tyngdepunktet hvis
/// det ligger inne i flaten, ellers midten av den største trekanten.
fn anchor(triangles: &[[[f32; 2]; 3]]) -> [f32; 2] {
    let mut total = 0.0;
    let mut sum = [0.0f64; 2];
    let mut largest = (0.0, [0.0f32; 2]);
    for triangle in triangles {
        let area = triangle_area(*triangle);
        let center = [
            (triangle[0][0] + triangle[1][0] + triangle[2][0]) / 3.0,
            (triangle[0][1] + triangle[1][1] + triangle[2][1]) / 3.0,
        ];
        total += area;
        sum[0] += center[0] as f64 * area;
        sum[1] += center[1] as f64 * area;
        if area > largest.0 {
            largest = (area, center);
        }
    }
    if total == 0.0 {
        return largest.1;
    }
    let centroid = [(sum[0] / total) as f32, (sum[1] / total) as f32];
    let inside = triangles
        .iter()
        .any(|t| kart_core::geo::point_in_triangle(centroid, *t));
    if inside { centroid } else { largest.1 }
}

/// Stabile ID-er for enheter. Tildeles én gang og brukes aldri om igjen.
struct Registry {
    path: String,
    prefix: String,
    next: u64,
    ids: BTreeMap<String, String>,
}

impl Registry {
    fn load(dataset: &str) -> Result<Self> {
        let path = format!("data/registry/{dataset}.json");
        let (next, ids) = match std::fs::read_to_string(&path) {
            Ok(text) => {
                let root: Value = serde_json::from_str(&text)?;
                let ids = root["ids"]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .filter_map(|(key, id)| Some((key.clone(), id.as_str()?.to_string())))
                    .collect();
                (root["next"].as_u64().unwrap_or(1), ids)
            }
            Err(_) => (1, BTreeMap::new()),
        };
        Ok(Self {
            path,
            prefix: dataset.to_string(),
            next,
            ids,
        })
    }

    fn id(&mut self, level: &str, code: &str) -> String {
        let key = format!("{level}:{code}");
        if let Some(id) = self.ids.get(&key) {
            return id.clone();
        }
        let id = format!("{}-{:05}", self.prefix, self.next);
        self.next += 1;
        self.ids.insert(key, id.clone());
        id
    }

    fn save(&self) -> Result<()> {
        let root = serde_json::json!({ "next": self.next, "ids": self.ids });
        std::fs::write(&self.path, serde_json::to_string_pretty(&root)? + "\n")?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn event() -> Value {
        json!({
            "code": "braa-staven",
            "theme": "popkultur",
            "at": [10.666, 59.9636],
            "title": {"nb": "Brå brakk staven", "en": "Brå broke his ski pole"},
            "question": {"nb": "Hvor brakk Oddvar Brå staven?", "en": "Where did Oddvar Brå break his pole?"},
            "place": {"nb": "Holmenkollen, Oslo", "en": "Holmenkollen, Oslo"},
            "year": 1982,
            "text": {"nb": "Norge og Sovjetunionen delte gullet.", "en": "Norway and the Soviet Union shared the gold."},
            "source": {"name": "Store norske leksikon", "url": "https://snl.no/Oddvar_Br%C3%A5"},
            "precision": "near",
            "note": "Punktet er skistadion."
        })
    }

    #[test]
    fn an_event_becomes_a_title_and_a_story() {
        let event = event_from(&event(), Kind::Event).unwrap();
        assert_eq!(event.code, "braa-staven");
        assert_eq!(event.theme, "popkultur");
        assert_eq!(event.at, [10.666, 59.9636]);
        assert_eq!(event.names.nb, "Brå brakk staven");
        assert_eq!(
            event.story.question.en,
            "Where did Oddvar Brå break his pole?"
        );
        assert_eq!(event.story.year, Some(1982));
        assert_eq!(event.story.precision, Precision::Near);
        assert_eq!(event.story.source.name, "Store norske leksikon");
    }

    #[test]
    fn a_definition_names_its_projection() {
        assert_eq!(
            projection(&json!({"utm": 33})),
            Some(Projection::Utm { zone: 33 })
        );
        assert_eq!(
            projection(&json!({"laea": [53, 14]})),
            Some(Projection::Laea {
                lat: 53.0,
                lon: 14.0
            })
        );
        assert_eq!(
            projection(&json!({"equal_earth": 11})),
            Some(Projection::EqualEarth { lon: 11.0 })
        );
        assert_eq!(projection(&json!({"equal_earth": 190})), None);
        assert_eq!(projection(&json!({"mercator": 0})), None);
    }

    #[test]
    fn a_landmark_is_asked_for_by_its_name() {
        let value = json!({
            "code": "nidarosdomen",
            "theme": "bygg",
            "at": [10.3969, 63.4269],
            "name": {"nb": "Nidarosdomen", "en": "Nidaros Cathedral"},
            "place": {"nb": "Trondheim", "en": "Trondheim"},
            "text": {"nb": "Bygd over graven til Olav den hellige.", "en": "Built over the grave of St Olav."},
            "source": {"name": "Store norske leksikon", "url": "https://snl.no/Nidarosdomen"},
            "precision": "exact",
            "note": "Punktet er kirken."
        });
        let landmark = event_from(&value, Kind::Landmark).unwrap();
        assert_eq!(landmark.names.en, "Nidaros Cathedral");
        assert!(!landmark.story.asks());
        assert_eq!(landmark.story.place.nb, "Trondheim");
        // En severdighet har verken spørsmål eller år, og en hendelse har
        // ikke navn.
        let mut with_question = value.clone();
        with_question["question"] = json!({"nb": "Hvor?", "en": "Where?"});
        assert!(event_from(&with_question, Kind::Landmark).is_err());
        assert!(event_from(&value, Kind::Event).is_err());
        assert!(event_from(&event(), Kind::Event).unwrap().story.asks());
    }

    #[test]
    fn a_line_is_read_with_y_down_and_labelled_at_its_middle() {
        let geometry = json!({
            "type": "MultiLineString",
            "coordinates": [
                [[0.0, 0.0], [10.0, 0.0]],
                [[0.0, 5.0], [30.0, 5.0], [30.0, 15.0]],
                [[7.0, 7.0]]
            ]
        });
        let lines = polylines(&geometry).unwrap();
        // Streken med ett punkt er ikke med.
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1], [[0.0, -5.0], [30.0, -5.0], [30.0, -15.0]]);
        // Den lengste er 40 lang, så midten er 20 inn på den.
        assert_eq!(midpoint(&lines), [20.0, -5.0]);
        assert!(polylines(&json!({"type": "Point", "coordinates": [1.0, 2.0]})).is_err());
    }

    #[test]
    fn an_event_without_a_year_is_fine() {
        let mut value = event();
        value["year"] = Value::Null;
        assert_eq!(event_from(&value, Kind::Event).unwrap().story.year, None);
    }

    #[test]
    fn a_faulty_event_is_refused() {
        let broken: [fn(&mut Value); 6] = [
            |event| event["text"]["en"] = json!(""),
            |event| event["text"]["nb"] = json!("x".repeat(221)),
            |event| event["source"]["url"] = json!("snl.no/Oddvar"),
            |event| event["precision"] = json!("about"),
            |event| event["at"] = json!([59.9636, 110.666]),
            |event| event["trivia"] = json!("ukjent felt"),
        ];
        for (index, damage) in broken.into_iter().enumerate() {
            let mut value = event();
            damage(&mut value);
            assert!(
                event_from(&value, Kind::Event).is_err(),
                "feil nummer {index} slapp gjennom"
            );
        }
    }
}
