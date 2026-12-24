//! Kartpakkeformatet: én fil med én utgave av et datasett.
//!
//! Filen er et hode (kjennemerke og formatversjon) fulgt av en `Pack`
//! serialisert med postcard. Koordinater er heltall i et rutenett per kart,
//! lagret som forskjeller fra forrige punkt, så filen blir liten uten
//! egen komprimering.

use serde::{Deserialize, Serialize};

use crate::projection::Projection;

pub const MAGIC: &[u8; 8] = b"KARTPACK";
pub const FORMAT_VERSION: u16 = 11;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pack {
    pub meta: PackMeta,
    /// Nivå 0 er minste enhet. Deretter kommer grupperinger av nivået under,
    /// og til slutt punkt- og linjenivåer, som har [`Level::backdrop`].
    pub levels: Vec<Level>,
    pub maps: Vec<MapGeometry>,
    pub boards: Vec<Board>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PackMeta {
    pub dataset: String,
    /// Datoen utgaven gjelder fra, som `ÅÅÅÅ-MM-DD`.
    pub valid_from: String,
    pub label: String,
    /// Økes når dataene for samme utgave bygges på nytt.
    pub revision: u32,
    pub sources: Vec<Source>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Source {
    pub name: String,
    pub license: String,
    pub attribution: String,
    pub url: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Names {
    pub nb: String,
    pub en: String,
    /// Andre skrivemåter som godtas som svar.
    pub alt: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Level {
    pub id: String,
    pub name: Names,
    pub features: Vec<Feature>,
    /// Satt for punkt- og linjenivåer, der forekomstene er steder eller
    /// streker og ikke flater. Verdien er flatenivået som tegnes bak dem.
    /// Stedet til hvert punkt ligger i [`MapGeometry::anchors`].
    pub backdrop: Option<u32>,
    /// Forekomstene er streker, som jernbanelinjer. Strekene ligger i
    /// [`MapGeometry::lines`], og etikettpunktet står midt på streken.
    pub lines: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Feature {
    /// Stabil på tvers av utgaver. Tildeles av registeret i `data/registry`.
    pub entity: String,
    /// Kommunenummer, fylkesnummer eller landkode i denne utgaven.
    pub code: String,
    pub names: Names,
    /// Indeks i nivået over.
    pub parent: Option<u32>,
    /// Flaten er vann, som en fjord eller en innsjø. Utenfor brettet tegnes
    /// den som hav og ikke som land.
    pub water: bool,
    pub facts: Facts,
}

/// Det spillet forteller om en forekomst når svaret er gitt. Alt er valgfritt.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Facts {
    pub population: Option<u32>,
    /// Kvadratkilometer.
    pub area: Option<f32>,
    /// Meter over havet.
    pub height: Option<u16>,
    /// Kilometer, for en strek som en jernbanelinje.
    pub length: Option<f32>,
    pub capital: Option<Names>,
    /// Områdene forekomsten ligger i, for eksempel fylker. Det den har mest
    /// av seg i, står først.
    pub within: Vec<String>,
    /// Satt når forekomsten er en hendelse eller en severdighet, som har en
    /// tekst og en kilde å vise når svaret er gitt.
    pub story: Option<Story>,
    /// Satt på et mindre sted som bare er et stopp langs en vei når det
    /// ellers er langt mellom stoppene: hvor kjent det er, der mer er bedre
    /// kjent. Se [`crate::waypoints`].
    pub known: Option<u8>,
    /// Satt når forekomsten er et kraftverk.
    pub plant: Option<Plant>,
}

/// Hvor stort et kraftverk er, og når det kom i drift.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Plant {
    /// Høyeste effekt i megawatt, eller 0 når kilden ikke har den.
    pub megawatts: f32,
    /// Hvor mange meter vannet faller, i et vannkraftverk.
    pub head: Option<u16>,
    /// Hvor mange turbiner et vindkraftverk har.
    pub turbines: Option<u16>,
    /// Året det kom i drift.
    pub since: Option<u16>,
}

/// En hendelse som skjedde et sted, eller en severdighet. Navnet til en
/// hendelse er en kort tittel, som «Brå brakk staven», og røper ikke stedet.
/// En severdighet, som Nidarosdomen, spørres etter med navnet sitt og har
/// ikke noe spørsmål.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Story {
    /// Spørsmålet spilleren får i stedet for navnet. Tomt for en severdighet.
    pub question: Text,
    /// Stedet det skjedde, som «Holmenkollen, Oslo».
    pub place: Text,
    pub year: Option<i16>,
    /// En setning eller to om hendelsen, vist når svaret er gitt.
    pub text: Text,
    pub source: Citation,
    pub precision: Precision,
}

impl Story {
    /// Om spilleren får spørsmålet i stedet for navnet, som i en hendelse.
    pub fn asks(&self) -> bool {
        !self.question.nb.is_empty()
    }
}

/// En tekst på bokmål og engelsk.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Text {
    pub nb: String,
    pub en: String,
}

/// Siden opplysningene om en hendelse eller severdighet er hentet fra.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Citation {
    pub name: String,
    pub url: String,
}

/// Hvor godt punktet på kartet treffer stedet der hendelsen skjedde, eller
/// severdigheten.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Precision {
    /// Bygningen, anlegget eller minnesmerket selv.
    #[default]
    Exact,
    /// Riktig bygd, bukt eller dalside, innen et par kilometer.
    Near,
    /// Stedet er ukjent, omstridt eller et større område. Punktet står for det.
    Rough,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MapGeometry {
    pub id: String,
    /// Projeksjonen kartet er laget i. Kartenheter er meter i den.
    pub projection: Projection,
    /// Kartenheter per heltallssteg i koordinatene.
    pub unit: f32,
    /// `[min_x, min_y, max_x, max_y]` i kartenheter. y vokser nedover.
    pub bounds: [f32; 4],
    /// Fra grovest til finest.
    pub lods: Vec<Lod>,
    /// Etikettpunkt per forekomst, per nivå. For et punktnivå er det stedet.
    pub anchors: Vec<Vec<[f32; 2]>>,
    /// Veinettet, hvis kartet har ett. Se [`crate::route`].
    pub roads: Option<Roads>,
    /// Strekene til linjenivåene. Se [`Level::lines`].
    pub lines: Vec<Lines>,
}

/// Strekene på ett linjenivå. En forekomst kan ha flere, som en bane med en
/// sidelinje.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lines {
    pub level: u32,
    /// x og y for alle strekene etter hverandre, delta-kodet.
    pub vertices: Vec<i32>,
    pub parts: Vec<LinePart>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinePart {
    /// Indeks i nivået.
    pub feature: u32,
    pub vertex_count: u32,
}

/// Et veinett som lenker mellom kryss. To lenker møtes der de har samme
/// endepunkt.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Roads {
    /// x og y for alle lenkene etter hverandre, delta-kodet.
    pub vertices: Vec<i32>,
    pub links: Vec<RoadLink>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoadLink {
    pub vertex_count: u32,
    pub category: RoadCategory,
    pub number: u16,
    pub kind: RoadKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoadCategory {
    European,
    National,
    County,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoadKind {
    Road,
    Motorway,
    Ferry,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lod {
    /// Største forenklingsfeil i kartenheter.
    pub tolerance: f32,
    /// x og y for alle flatene etter hverandre, delta-kodet.
    pub vertices: Vec<i32>,
    pub shapes: Vec<Shape>,
    /// x og y for alle buene etter hverandre, delta-kodet.
    pub arc_vertices: Vec<i32>,
    pub arcs: Vec<Arc>,
}

/// Ett polygon, med hull, delt i trekanter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shape {
    /// Indeks i nivå 0, eller `None` for omgivelser det ikke kan spørres om.
    pub feature: Option<u32>,
    pub vertex_count: u32,
    /// Trekanter som indekser inn i flatens egne punkter.
    pub indices: Vec<u32>,
}

/// En grense som deles av to flater, eller mellom en flate og havet.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Arc {
    pub vertex_count: u32,
    pub sides: [Side; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Side {
    Sea,
    Context,
    /// Indeks i nivå 0.
    Unit(u32),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Board {
    pub id: String,
    pub name: Names,
    pub map: u32,
    pub level: u32,
    /// Hvor på startskjermen brettet hører hjemme.
    pub section: Section,
    /// Satt når brettet er ett av flere like, som kommunene i hvert fylke.
    /// Startskjermen samler dem under dette navnet.
    pub group: Option<Names>,
    /// Forekomstene det spørres om, som indekser i nivået.
    pub features: Vec<u32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Section {
    /// Land, fylker og kommuner.
    #[default]
    Areas,
    /// Byer og andre steder.
    Places,
    /// Fjorder, innsjøer, øyer, isbreer og fjell.
    Nature,
    /// Lages i appen for en rute mellom to steder. Står ikke i pakkefilen.
    Route,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PackError {
    NotAPack,
    UnsupportedFormat(u16),
    Corrupt,
}

impl core::fmt::Display for PackError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NotAPack => write!(f, "filen er ikke en kartpakke"),
            Self::UnsupportedFormat(version) => {
                write!(
                    f,
                    "kartpakken har formatversjon {version}, appen leser {FORMAT_VERSION}"
                )
            }
            Self::Corrupt => write!(f, "kartpakken er skadet"),
        }
    }
}

impl Pack {
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = MAGIC.to_vec();
        bytes.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
        bytes.extend(postcard::to_allocvec(self).expect("en Pack kan alltid serialiseres"));
        bytes
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, PackError> {
        let (magic, rest) = bytes
            .split_at_checked(MAGIC.len())
            .ok_or(PackError::NotAPack)?;
        if magic != MAGIC {
            return Err(PackError::NotAPack);
        }
        let (version, payload) = rest.split_at_checked(2).ok_or(PackError::Corrupt)?;
        let version = u16::from_le_bytes([version[0], version[1]]);
        if version != FORMAT_VERSION {
            return Err(PackError::UnsupportedFormat(version));
        }
        postcard::from_bytes(payload).map_err(|_| PackError::Corrupt)
    }

    /// Pakken uten geometri: navn, nivåer og brett, men ingen flater, grenser,
    /// etikettpunkt, veier eller streker. Det er nok til å vise menyene. På web ligger
    /// katalogen i appen, og hele pakken hentes etterpå.
    pub fn catalog(&self) -> Self {
        Self {
            meta: self.meta.clone(),
            levels: self.levels.clone(),
            maps: self
                .maps
                .iter()
                .map(|map| MapGeometry {
                    id: map.id.clone(),
                    projection: map.projection,
                    unit: map.unit,
                    bounds: map.bounds,
                    lods: Vec::new(),
                    anchors: Vec::new(),
                    // Et tomt veinett sier fortsatt at kartet har veier.
                    roads: map.roads.as_ref().map(|_| Roads {
                        vertices: Vec::new(),
                        links: Vec::new(),
                    }),
                    lines: Vec::new(),
                })
                .collect(),
            boards: self.boards.clone(),
        }
    }
}

/// Et fingeravtrykk av en fil (FNV-1a, 64 bit). Appen på web bruker det til
/// å se at en fil den har hentet, er den katalogen ble laget av.
pub fn fingerprint(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// Gjør kartkoordinater om til delta-kodede heltall.
pub fn encode_points(points: &[[f32; 2]], unit: f32) -> Vec<i32> {
    let mut previous = [0i32; 2];
    let mut out = Vec::with_capacity(points.len() * 2);
    for point in points {
        for axis in 0..2 {
            let value = (point[axis] / unit).round() as i32;
            out.push(value - previous[axis]);
            previous[axis] = value;
        }
    }
    out
}

/// Det motsatte av [`encode_points`].
pub fn decode_points(deltas: &[i32], unit: f32) -> Vec<[f32; 2]> {
    let mut current = [0i32; 2];
    deltas
        .as_chunks::<2>()
        .0
        .iter()
        .map(|delta| {
            current[0] += delta[0];
            current[1] += delta[1];
            [current[0] as f32 * unit, current[1] as f32 * unit]
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn tiny_pack() -> Pack {
        let names = |nb: &str| Names {
            nb: nb.into(),
            en: nb.into(),
            alt: vec![],
        };
        // To kvadrater side om side: A til venstre, B til høyre.
        let square = |x: f32| vec![[x, 0.0], [x + 10.0, 0.0], [x + 10.0, 10.0], [x, 10.0]];
        let mut vertices = square(0.0);
        vertices.extend(square(10.0));
        let shape = |feature| Shape {
            feature: Some(feature),
            vertex_count: 4,
            indices: vec![0, 1, 2, 0, 2, 3],
        };
        Pack {
            meta: PackMeta {
                dataset: "test".into(),
                valid_from: "2026-01-01".into(),
                label: "2026".into(),
                revision: 1,
                sources: vec![],
            },
            levels: vec![Level {
                id: "rute".into(),
                name: names("Ruter"),
                features: vec![
                    Feature {
                        entity: "t1".into(),
                        code: "A".into(),
                        names: names("Alfa"),
                        parent: None,
                        water: false,
                        facts: Facts::default(),
                    },
                    Feature {
                        entity: "t2".into(),
                        code: "B".into(),
                        names: names("Beta"),
                        parent: None,
                        water: false,
                        facts: Facts::default(),
                    },
                ],
                backdrop: None,
                lines: false,
            }],
            maps: vec![MapGeometry {
                id: "test".into(),
                projection: Projection::Utm { zone: 33 },
                unit: 0.5,
                bounds: [0.0, 0.0, 20.0, 10.0],
                lods: vec![Lod {
                    tolerance: 0.0,
                    vertices: encode_points(&vertices, 0.5),
                    shapes: vec![shape(0), shape(1)],
                    arc_vertices: encode_points(&[[10.0, 0.0], [10.0, 10.0]], 0.5),
                    arcs: vec![Arc {
                        vertex_count: 2,
                        sides: [Side::Unit(0), Side::Unit(1)],
                    }],
                }],
                anchors: vec![vec![[5.0, 5.0], [15.0, 5.0]]],
                roads: None,
                lines: Vec::new(),
            }],
            boards: vec![Board {
                id: "alle".into(),
                name: names("Alle"),
                map: 0,
                level: 0,
                section: Section::Areas,
                group: None,
                features: vec![0, 1],
            }],
        }
    }

    #[test]
    fn pack_survives_a_round_trip() {
        let pack = tiny_pack();
        assert_eq!(Pack::decode(&pack.encode()), Ok(pack));
    }

    #[test]
    fn foreign_and_newer_files_are_rejected() {
        assert_eq!(Pack::decode(b"ikke en pakke"), Err(PackError::NotAPack));
        let mut bytes = tiny_pack().encode();
        bytes[8] = 99;
        assert_eq!(Pack::decode(&bytes), Err(PackError::UnsupportedFormat(99)));
    }

    #[test]
    fn a_catalog_keeps_the_menus_and_drops_the_geometry() {
        let pack = tiny_pack();
        let catalog = pack.catalog();
        assert_eq!(catalog.levels, pack.levels);
        assert_eq!(catalog.boards, pack.boards);
        assert_eq!(catalog.maps.len(), pack.maps.len());
        assert!(catalog.maps.iter().all(|map| map.lods.is_empty()));
        assert!(catalog.encode().len() < pack.encode().len());
    }

    #[test]
    fn a_fingerprint_follows_the_bytes() {
        assert_eq!(fingerprint(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fingerprint(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_ne!(fingerprint(b"ab"), fingerprint(b"ba"));
    }

    #[test]
    fn points_survive_delta_coding() {
        let points = [[-1234.5, 99.0], [0.0, 0.5], [7_000_000.0, -3.5]];
        assert_eq!(decode_points(&encode_points(&points, 0.5), 0.5), points);
    }
}
