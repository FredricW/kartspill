//! Terrenglag: høydelag, isbreer, skog, tettbebyggelse og innsjøer som
//! tegnes oppå flatene, så det går an å kjenne igjen fjell og daler, og
//! elver, veier, jernbane og kraftnett som tegnes som streker oppå dem igjen.
//!
//! Lagene ligger i egne filer og ikke i kartpakkene. Fjellene flytter seg
//! ikke når en kommunegrense gjør det, så alle utgaver av et kart deler dem,
//! og de tre kartene over Norge har ett sett. Filen er et hode fulgt av en
//! [`Terrain`] serialisert med postcard, som en kartpakke.

use core::ops::Range;

use serde::{Deserialize, Serialize};

use crate::pack::{Names, Source, decode_points};

pub const MAGIC: &[u8; 8] = b"KARTTERR";
pub const FORMAT_VERSION: u16 = 8;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Terrain {
    /// Hva lagene dekker, som «Norge». Brukes der lagene forklares.
    pub name: Names,
    pub sources: Vec<Source>,
    pub regions: Vec<Region>,
}

/// Lagene for ett utsnitt i én projeksjon.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Region {
    /// Kartene lagene passer til, som `datasett/kart`. De har samme
    /// projeksjon, og lagene er klippet mot landet i alle sammen.
    pub maps: Vec<String>,
    /// Kartenheter per heltallssteg i koordinatene.
    pub unit: f32,
    /// I den rekkefølgen de tegnes.
    pub layers: Vec<Layer>,
    /// Elvene, veiene, jernbanen og kraftnettet, i den rekkefølgen de tegnes:
    /// elvene først, så de minste veiene, de største, jernbanen og
    /// kraftnettet øverst.
    pub roads: Vec<RoadLayer>,
    /// Høydene under kartet, som skygger og hever det i 3D.
    pub heights: Option<HeightMap>,
    /// Dybdene i havet rundt, som farger det i 3D.
    pub depths: Option<DepthMap>,
}

/// Meter over havet i et rutenett over et utsnitt, og finere lag med det som
/// skiller dem fra de grovere. Se [`crate::heights`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HeightMap {
    /// Min x, min y, maks x og maks y i kartenheter.
    pub bounds: [f32; 4],
    /// Antall ruter hver vei i det groveste laget.
    pub size: [u32; 2],
    /// Det høyeste stedet, i meter.
    pub highest: f32,
    /// Det groveste laget først. Hvert lag har dobbelt så mange ruter hver
    /// vei som det forrige. Tomt i en katalog.
    pub layers: Vec<HeightLayer>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HeightLayer {
    /// Trinnet tallene er rundet av til, i meter.
    pub step: f32,
    /// Fliser på [`crate::heights::TILE`] ruter hver vei, rad for rad, pakket
    /// med [`crate::wavelet::pack`]. En flis uten bytes er bare nuller.
    pub tiles: Vec<Vec<u8>>,
}

/// Dybdene i et rutenett over et utsnitt, som kvadratroten av antall meter.
/// Null er land.
/// Da er det like mange trinn på grunnene langs kysten som i dyphavet. De
/// fortsetter litt inn under landet, for kysten på kartet er finere enn rutene.
/// Se [`crate::sea`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DepthMap {
    /// Min x, min y, maks x og maks y i kartenheter.
    pub bounds: [f32; 4],
    /// Antall ruter hver vei.
    pub size: [u32; 2],
    pub layer: HeightLayer,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub kind: LayerKind,
    /// x og y for alle punktene, delta-kodet.
    pub vertices: Vec<i32>,
    /// Trekanter som indekser inn i punktene, lagret som forskjellen fra
    /// forrige indeks. Nabohjørner ligger nær hverandre, så tallene er små.
    pub triangles: Vec<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayerKind {
    /// Alt land som ligger minst så mange meter over havet. Høydelagene
    /// ligger oppå hverandre, så høyere land dekkes av flere.
    Elevation(u16),
    Forest,
    Urban,
    Ice,
    /// Innsjøer. De tegnes over de andre lagene, for vannet dekker det som er
    /// under.
    Lake,
}

/// Veiene av én klasse i et utsnitt, elvene, jernbanen eller kraftnettet, som
/// streker.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoadLayer {
    pub class: RoadClass,
    /// x og y for alle veiene etter hverandre, delta-kodet.
    pub vertices: Vec<i32>,
    /// Antall punkter i hver vei.
    pub lines: Vec<u32>,
}

/// Hvor viktig en vei er, eller at streken er elv, jernbane eller
/// kraftledning. Spilleren velger om kartet viser hovedveiene eller alle
/// veiene, og om det viser elvene, jernbanen og kraftnettet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoadClass {
    /// Veiene som binder landsdeler og land sammen, som europaveier og
    /// riksveier.
    Main,
    /// Resten av veiene i kilden, som fylkesveier.
    Minor,
    /// Jernbanen: sporene det går tog på. Brett som spør om stasjoner viser
    /// den alltid.
    Rail,
    /// Kraftnettet: de største kraftledningene. Brett som spør om kraftverk
    /// viser det alltid.
    Power,
    /// De store elvene.
    River,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerrainError {
    NotTerrain,
    UnsupportedFormat(u16),
    Corrupt,
}

impl core::fmt::Display for TerrainError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NotTerrain => write!(f, "filen er ikke terrenglag"),
            Self::UnsupportedFormat(version) => {
                write!(
                    f,
                    "terrenglagene har formatversjon {version}, appen leser {FORMAT_VERSION}"
                )
            }
            Self::Corrupt => write!(f, "terrenglagene er skadet"),
        }
    }
}

impl Terrain {
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = MAGIC.to_vec();
        bytes.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
        bytes.extend(postcard::to_allocvec(self).expect("et Terrain kan alltid serialiseres"));
        bytes
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, TerrainError> {
        let (magic, rest) = bytes
            .split_at_checked(MAGIC.len())
            .ok_or(TerrainError::NotTerrain)?;
        if magic != MAGIC {
            return Err(TerrainError::NotTerrain);
        }
        let (version, payload) = rest.split_at_checked(2).ok_or(TerrainError::Corrupt)?;
        let version = u16::from_le_bytes([version[0], version[1]]);
        if version != FORMAT_VERSION {
            return Err(TerrainError::UnsupportedFormat(version));
        }
        postcard::from_bytes(payload).map_err(|_| TerrainError::Corrupt)
    }

    /// Lagene uten flater: hvilke lag som finnes, og for hvilke kart. Se
    /// [`crate::pack::Pack::catalog`].
    pub fn catalog(&self) -> Self {
        Self {
            name: self.name.clone(),
            sources: self.sources.clone(),
            regions: self
                .regions
                .iter()
                .map(|region| Region {
                    maps: region.maps.clone(),
                    unit: region.unit,
                    layers: region
                        .layers
                        .iter()
                        .map(|layer| Layer {
                            kind: layer.kind,
                            vertices: Vec::new(),
                            triangles: Vec::new(),
                        })
                        .collect(),
                    roads: region
                        .roads
                        .iter()
                        .map(|layer| RoadLayer {
                            class: layer.class,
                            vertices: Vec::new(),
                            lines: Vec::new(),
                        })
                        .collect(),
                    heights: region.heights.as_ref().map(|heights| HeightMap {
                        layers: Vec::new(),
                        ..heights.clone()
                    }),
                    depths: None,
                })
                .collect(),
        }
    }

    /// Høydene lagene deler landet ved, i meter over havet og i stigende
    /// rekkefølge.
    pub fn elevation_steps(&self) -> Vec<u16> {
        let mut steps: Vec<u16> = self
            .regions
            .iter()
            .flat_map(|region| &region.layers)
            .filter_map(|layer| match layer.kind {
                LayerKind::Elevation(min) => Some(min),
                _ => None,
            })
            .collect();
        steps.sort_unstable();
        steps.dedup();
        steps
    }

    /// Om minst ett utsnitt har et lag av dette slaget. Høydelag regnes som
    /// ett slag, uansett høyde.
    pub fn has(&self, kind: LayerKind) -> bool {
        self.regions
            .iter()
            .flat_map(|region| &region.layers)
            .any(|layer| core::mem::discriminant(&layer.kind) == core::mem::discriminant(&kind))
    }

    /// Om minst ett utsnitt har høyder, så kartet kan vises i 3D.
    pub fn has_heights(&self) -> bool {
        self.regions.iter().any(|region| region.heights.is_some())
    }

    /// Om minst ett utsnitt har veier.
    pub fn has_roads(&self) -> bool {
        let mut layers = self.regions.iter().flat_map(|region| &region.roads);
        layers.any(|layer| matches!(layer.class, RoadClass::Main | RoadClass::Minor))
    }

    /// Om minst ett utsnitt har jernbane.
    pub fn has_rails(&self) -> bool {
        let mut layers = self.regions.iter().flat_map(|region| &region.roads);
        layers.any(|layer| layer.class == RoadClass::Rail)
    }

    /// Om minst ett utsnitt har elver.
    pub fn has_rivers(&self) -> bool {
        let mut layers = self.regions.iter().flat_map(|region| &region.roads);
        layers.any(|layer| layer.class == RoadClass::River)
    }

    /// Om minst ett utsnitt har kraftnett.
    pub fn has_power(&self) -> bool {
        let mut layers = self.regions.iter().flat_map(|region| &region.roads);
        layers.any(|layer| layer.class == RoadClass::Power)
    }

    /// Lagene som passer til kartet `map` i datasettet `dataset`.
    pub fn region_for(&self, dataset: &str, map: &str) -> Option<&Region> {
        self.regions.iter().find(|region| {
            region.maps.iter().any(|name| {
                name.split_once('/')
                    .is_some_and(|(dataset_name, map_name)| {
                        dataset_name == dataset && map_name == map
                    })
            })
        })
    }
}

/// Gjør trekantindekser om til forskjellen fra forrige indeks.
pub fn encode_triangles(indices: &[u32]) -> Vec<i32> {
    let mut previous = 0i64;
    indices
        .iter()
        .map(|&index| {
            let delta = index as i64 - previous;
            previous = index as i64;
            delta as i32
        })
        .collect()
}

/// Lagene i et utsnitt, pakket ut til det rendereren trenger.
pub struct LoadedTerrain {
    pub positions: Vec<[f32; 2]>,
    /// Laget hvert punkt hører til, som indeks i [`LoadedTerrain::layers`].
    pub vertex_layers: Vec<u32>,
    pub indices: Vec<u32>,
    /// Hva hvert lag er, og hvilke indekser som tegner det.
    pub layers: Vec<(LayerKind, Range<u32>)>,
    /// Elvene, veiene og jernbanen som linjestykker: x og y der hvert stykke begynner
    /// og slutter.
    pub road_segments: Vec<[f32; 4]>,
    /// Klassen til hvert lag med streker, og hvilke linjestykker som tegner det.
    pub roads: Vec<(RoadClass, Range<u32>)>,
}

impl LoadedTerrain {
    /// Gir `None` hvis en trekant peker utenfor punktene i laget sitt, eller
    /// veiene ikke går opp med punktene sine.
    pub fn from_region(region: &Region) -> Option<Self> {
        let mut positions = Vec::new();
        let mut vertex_layers = Vec::new();
        let mut indices = Vec::new();
        let mut layers = Vec::with_capacity(region.layers.len());
        for (number, layer) in region.layers.iter().enumerate() {
            let start = positions.len() as i64;
            positions.extend(decode_points(&layer.vertices, region.unit));
            let count = positions.len() as i64 - start;
            vertex_layers.resize(positions.len(), number as u32);
            if layer.triangles.len() % 3 != 0 {
                return None;
            }
            let first = indices.len() as u32;
            let mut index = 0i64;
            for &delta in &layer.triangles {
                index += delta as i64;
                if index < 0 || index >= count {
                    return None;
                }
                indices.push((start + index) as u32);
            }
            layers.push((layer.kind, first..indices.len() as u32));
        }
        let mut road_segments = Vec::new();
        let mut roads = Vec::with_capacity(region.roads.len());
        for layer in &region.roads {
            let points = decode_points(&layer.vertices, region.unit);
            let first = road_segments.len() as u32;
            let mut rest = points.as_slice();
            for &count in &layer.lines {
                // En vei med ett punkt er ingen strek.
                if count < 2 {
                    return None;
                }
                let (line, after) = rest.split_at_checked(count as usize)?;
                road_segments.extend(
                    line.windows(2)
                        .map(|pair| [pair[0][0], pair[0][1], pair[1][0], pair[1][1]]),
                );
                rest = after;
            }
            if !rest.is_empty() {
                return None;
            }
            roads.push((layer.class, first..road_segments.len() as u32));
        }
        Some(Self {
            positions,
            vertex_layers,
            indices,
            layers,
            road_segments,
            roads,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::encode_points;

    fn tiny_terrain() -> Terrain {
        let square =
            |x: f32, side: f32| vec![[x, 0.0], [x + side, 0.0], [x + side, side], [x, side]];
        let layer = |kind, points: Vec<[f32; 2]>| Layer {
            kind,
            vertices: encode_points(&points, 0.5),
            triangles: encode_triangles(&[0, 1, 2, 0, 2, 3]),
        };
        Terrain {
            name: Names {
                nb: "Prøve".into(),
                en: "Test".into(),
                alt: vec![],
            },
            sources: vec![],
            regions: vec![Region {
                maps: vec!["test/test".into(), "annet/kart".into()],
                unit: 0.5,
                layers: vec![
                    layer(LayerKind::Elevation(600), square(0.0, 10.0)),
                    layer(LayerKind::Elevation(1200), square(2.0, 4.0)),
                    layer(LayerKind::Forest, square(10.0, 6.0)),
                ],
                roads: vec![
                    road(RoadClass::Minor, &[&[[0.0, 0.0], [4.0, 0.0]]]),
                    road(
                        RoadClass::Main,
                        &[
                            &[[0.0, 1.0], [2.0, 1.0], [2.0, 3.0]],
                            &[[8.0, 8.0], [9.0, 8.5]],
                        ],
                    ),
                ],
                heights: Some(HeightMap {
                    bounds: [0.0, 0.0, 10.0, 10.0],
                    size: [10, 10],
                    highest: 700.0,
                    layers: vec![HeightLayer {
                        step: 5.0,
                        tiles: vec![vec![1, 2, 3]],
                    }],
                }),
                depths: Some(DepthMap {
                    bounds: [0.0, 0.0, 10.0, 10.0],
                    size: [10, 10],
                    layer: HeightLayer {
                        step: 0.5,
                        tiles: vec![vec![4, 5]],
                    },
                }),
            }],
        }
    }

    fn road(class: RoadClass, lines: &[&[[f32; 2]]]) -> RoadLayer {
        RoadLayer {
            class,
            vertices: encode_points(&lines.concat(), 0.5),
            lines: lines.iter().map(|line| line.len() as u32).collect(),
        }
    }

    #[test]
    fn terrain_survives_a_round_trip() {
        let terrain = tiny_terrain();
        assert_eq!(Terrain::decode(&terrain.encode()), Ok(terrain));
    }

    #[test]
    fn foreign_and_newer_files_are_rejected() {
        assert_eq!(
            Terrain::decode(b"ikke terreng"),
            Err(TerrainError::NotTerrain)
        );
        // En kartpakke er heller ikke terrenglag.
        let pack = crate::pack::tests::tiny_pack().encode();
        assert_eq!(Terrain::decode(&pack), Err(TerrainError::NotTerrain));
        let mut bytes = tiny_terrain().encode();
        bytes[8] = 99;
        assert_eq!(
            Terrain::decode(&bytes),
            Err(TerrainError::UnsupportedFormat(99))
        );
    }

    #[test]
    fn regions_are_found_by_dataset_and_map() {
        let terrain = tiny_terrain();
        assert!(terrain.region_for("test", "test").is_some());
        assert!(terrain.region_for("annet", "kart").is_some());
        assert!(terrain.region_for("test", "kart").is_none());
        assert!(terrain.region_for("test/test", "").is_none());
    }

    #[test]
    fn steps_and_kinds_are_read_from_the_layers() {
        let mut terrain = tiny_terrain();
        assert_eq!(terrain.elevation_steps(), [600, 1200]);
        assert!(terrain.has(LayerKind::Elevation(0)));
        assert!(terrain.has(LayerKind::Forest));
        assert!(!terrain.has(LayerKind::Urban));
        // Et utsnitt kan mangle et trinn et annet har.
        let mut other = terrain.regions[0].clone();
        other.layers.remove(0);
        other.layers[0].kind = LayerKind::Elevation(300);
        terrain.regions.push(other);
        assert_eq!(terrain.elevation_steps(), [300, 600, 1200]);
    }

    #[test]
    fn layers_unpack_to_one_set_of_buffers() {
        let terrain = tiny_terrain();
        let loaded = LoadedTerrain::from_region(&terrain.regions[0]).unwrap();
        assert_eq!(loaded.positions.len(), 12);
        assert_eq!(loaded.vertex_layers[..4], [0; 4]);
        assert_eq!(loaded.vertex_layers[8..], [2; 4]);
        // Indeksene til hvert lag peker inn i lagets egne punkter.
        assert_eq!(loaded.indices[6..12], [4, 5, 6, 4, 6, 7]);
        assert_eq!(loaded.layers[1], (LayerKind::Elevation(1200), 6..12));
        assert_eq!(loaded.layers[2], (LayerKind::Forest, 12..18));
        assert_eq!(loaded.positions[10], [16.0, 6.0]);
    }

    #[test]
    fn triangles_outside_the_layer_are_rejected() {
        let mut terrain = tiny_terrain();
        // Det andre laget har fire punkter. Indeks 4 er det første i neste lag.
        terrain.regions[0].layers[1].triangles = encode_triangles(&[0, 1, 4]);
        assert!(LoadedTerrain::from_region(&terrain.regions[0]).is_none());
        terrain.regions[0].layers[1].triangles = encode_triangles(&[0, 1]);
        assert!(LoadedTerrain::from_region(&terrain.regions[0]).is_none());
    }

    #[test]
    fn a_catalog_keeps_the_road_classes_and_drops_the_lines() {
        let terrain = tiny_terrain();
        let catalog = terrain.catalog();
        assert!(catalog.has_roads());
        let classes = |terrain: &Terrain| -> Vec<RoadClass> {
            let roads = terrain.regions.iter().flat_map(|region| &region.roads);
            roads.map(|layer| layer.class).collect()
        };
        assert_eq!(classes(&catalog), classes(&terrain));
        let mut roads = catalog.regions.iter().flat_map(|region| &region.roads);
        assert!(roads.all(|layer| layer.vertices.is_empty() && layer.lines.is_empty()));
        assert!(catalog.encode().len() < terrain.encode().len());
    }

    #[test]
    fn roads_unpack_to_segments_that_stay_within_their_line() {
        let terrain = tiny_terrain();
        assert!(terrain.has_roads());
        let loaded = LoadedTerrain::from_region(&terrain.regions[0]).unwrap();
        assert_eq!(
            loaded.roads,
            [(RoadClass::Minor, 0..1), (RoadClass::Main, 1..4)]
        );
        // Slutten av én vei henger ikke sammen med begynnelsen av den neste.
        assert_eq!(
            loaded.road_segments,
            [
                [0.0, 0.0, 4.0, 0.0],
                [0.0, 1.0, 2.0, 1.0],
                [2.0, 1.0, 2.0, 3.0],
                [8.0, 8.0, 9.0, 8.5],
            ]
        );
    }

    #[test]
    fn rails_are_told_apart_from_roads() {
        let mut terrain = tiny_terrain();
        assert!(terrain.has_roads() && !terrain.has_rails());
        let rail = road(RoadClass::Rail, &[&[[0.0, 5.0], [6.0, 5.0], [9.0, 2.0]]]);
        terrain.regions[0].roads.push(rail);
        assert!(terrain.has_rails());
        assert!(terrain.catalog().has_rails());
        assert_eq!(Terrain::decode(&terrain.encode()), Ok(terrain.clone()));
        let loaded = LoadedTerrain::from_region(&terrain.regions[0]).unwrap();
        assert_eq!(loaded.roads[2], (RoadClass::Rail, 4..6));
        let line = road(RoadClass::Power, &[&[[0.0, 7.0], [6.0, 7.0]]]);
        assert!(!terrain.has_power());
        terrain.regions[0].roads.push(line);
        assert!(terrain.has_power() && terrain.catalog().has_power());
        assert_eq!(Terrain::decode(&terrain.encode()), Ok(terrain.clone()));
        let river = road(RoadClass::River, &[&[[0.0, 9.0], [6.0, 9.0]]]);
        assert!(!terrain.has_rivers());
        terrain.regions[0].roads.push(river);
        assert!(terrain.has_rivers() && terrain.catalog().has_rivers());
        assert_eq!(Terrain::decode(&terrain.encode()), Ok(terrain.clone()));
        // Et utsnitt med bare jernbane, kraftnett og elver har ingen veier.
        terrain.regions[0].roads.drain(..2);
        assert!(!terrain.has_roads() && terrain.has_rails());
    }

    #[test]
    fn roads_that_do_not_add_up_are_rejected() {
        let mut terrain = tiny_terrain();
        // Hovedveiene har fem punkter: for mange, for få, og en vei med ett.
        for lines in [vec![3, 3], vec![3], vec![4, 1]] {
            terrain.regions[0].roads[1].lines = lines;
            assert!(LoadedTerrain::from_region(&terrain.regions[0]).is_none());
        }
    }

    #[test]
    fn triangle_indices_survive_delta_coding() {
        let indices = [0, 1, 2, 0, 2, 3, 70_000, 5, 69_999];
        let region = Region {
            maps: vec![],
            unit: 1.0,
            layers: vec![Layer {
                kind: LayerKind::Urban,
                vertices: encode_points(&vec![[0.0, 0.0]; 70_001], 1.0),
                triangles: encode_triangles(&indices),
            }],
            roads: vec![],
            heights: None,
            depths: None,
        };
        let loaded = LoadedTerrain::from_region(&region).unwrap();
        assert_eq!(loaded.indices, indices);
    }
}
