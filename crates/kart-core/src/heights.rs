//! Høydene under et kart i minnet: et grovt rutenett med meter over havet for
//! hele kartet, og finere lag som bare pakkes ut rundt det spilleren ser.
//! Rendereren skygger og hever kartet etter dem, og [`Raised`] regner det
//! samme på prosessoren, så et trykk treffer det spilleren ser.

use crate::camera::Camera;
use crate::terrain::{HeightLayer, HeightMap};
use crate::wavelet;
use std::sync::Arc;

/// Så mange deler en meter lagres i. 16 biter rekker da til 16 kilometer.
const PARTS: f32 = 4.0;
/// Rutenettet halveres til den korteste siden er så kort.
const SHORTEST: u32 = 8;
/// Så mange ruter har en flis hver vei.
pub const TILE: u32 = 256;
/// Så mange finere lag kan et kart ha.
pub const DETAILS: usize = 3;
/// Så bred er en rute i skyggene, i skjermpunkter.
pub const SHADED: f32 = 0.5;

/// Så mange ruter av et lag det er plass til per skjermpunkt, og så mange
/// fliser hver vei på det meste. Et lag er helt med fra to ruter per punkt.
const ROOM: f32 = 2.6;
const MOST: u32 = 16;

pub struct Heights {
    /// Min x, min y, maks x og maks y i kartenheter.
    pub bounds: [f32; 4],
    /// Hele kartet, fra de fineste rutene til de groveste. Hvert nivå har
    /// halvparten så mange ruter hver vei.
    pub levels: Vec<Level>,
    /// Lagene som er finere enn [`Heights::levels`]. Hvert har halvparten så
    /// brede ruter som det forrige.
    pub details: Vec<Detail>,
    /// Det høyeste stedet, i meter.
    pub highest: f32,
}

pub struct Level {
    pub size: [u32; 2],
    /// Rad for rad fra toppen, i deler av en meter.
    parts: Vec<u16>,
}

/// Et finere lag i pakkede fliser. Det har forskjellen fra det de grovere
/// lagene gir til sammen, så en flis som ikke er pakket ut, mangler bare
/// detaljer.
pub struct Detail {
    /// Bredden på en rute, i kartenheter.
    pub cell: f32,
    /// Antall fliser hver vei.
    pub tiles: [u32; 2],
    step: f32,
    packed: Vec<Vec<u8>>,
}

/// En flis som er pakket ut.
pub struct Tile {
    place: [u32; 2],
    /// Rad for rad fra toppen, i deler av en meter.
    parts: Vec<i16>,
}

impl Tile {
    /// Forskjellene i meter, rad for rad fra toppen.
    pub fn meters(&self) -> impl Iterator<Item = f32> + '_ {
        self.parts.iter().map(|&parts| f32::from(parts) / PARTS)
    }
}

/// Rutene på hver side av et sted, og hvor langt det er mellom dem. `at` er i
/// ruter fra hjørnet.
fn between(at: f32) -> (f32, f32) {
    let first = (at - 0.5).floor();
    (first, at - 0.5 - first)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

impl Level {
    /// Høydene i meter, rad for rad fra toppen.
    pub fn meters(&self) -> impl Iterator<Item = f32> + '_ {
        self.parts.iter().map(|&parts| f32::from(parts) / PARTS)
    }

    /// Høyden midt mellom de fire nærmeste rutene. `at` er andelen av
    /// utsnittet, fra hjørnet øverst til venstre. Utenfor gjelder kanten,
    /// slik skjermkortet leser en tekstur.
    fn at(&self, at: [f32; 2]) -> f32 {
        let place = |axis: usize| {
            let last = self.size[axis] - 1;
            let cell = (at[axis] * self.size[axis] as f32 - 0.5).clamp(0.0, last as f32);
            let first = cell.floor();
            (first as u32, (first as u32 + 1).min(last), cell - first)
        };
        let ((left, right, x), (above, below, y)) = (place(0), place(1));
        let read =
            |x: u32, y: u32| f32::from(self.parts[y as usize * self.size[0] as usize + x as usize]);
        let top = mix(read(left, above), read(right, above), x);
        let bottom = mix(read(left, below), read(right, below), x);
        mix(top, bottom, y) / PARTS
    }

    fn halved(&self) -> Self {
        let [width, height] = self.size;
        let size = [width / 2, height / 2];
        let mut parts = Vec::with_capacity((size[0] * size[1]) as usize);
        for rows in 0..size[1] as usize {
            let row = |index: usize| &self.parts[index * width as usize..][..width as usize];
            let (above, below) = (row(rows * 2), row(rows * 2 + 1));
            for x in (0..size[0] as usize).map(|x| x * 2) {
                let four = [above[x], above[x + 1], below[x], below[x + 1]];
                parts.push((four.into_iter().map(u32::from).sum::<u32>() / 4) as u16);
            }
        }
        Self { size, parts }
    }
}

impl HeightLayer {
    /// Tallene i alle flisene, rad for rad fra toppen. Gir `None` når flisene
    /// ikke fyller et rutenett på `size`.
    pub fn unpack(&self, size: [u32; 2]) -> Option<Vec<f32>> {
        let [width, height] = size;
        // Et rutenett uten rimelig størrelse kommer fra en ødelagt fil.
        if width == 0 || height == 0 || width > 1 << 14 || height > 1 << 14 {
            return None;
        }
        let tiles = size.map(|side| side.div_ceil(TILE));
        if self.tiles.len() as u32 != tiles[0] * tiles[1] {
            return None;
        }
        let mut all = vec![0.0; (width * height) as usize];
        for (index, packed) in self.tiles.iter().enumerate() {
            if packed.is_empty() {
                continue;
            }
            let [left, top] = [index as u32 % tiles[0], index as u32 / tiles[0]]
                .map(|place| (place * TILE) as usize);
            let values = wavelet::unpack([TILE; 2], packed, self.step);
            for (y, row) in values.as_chunks::<{ TILE as usize }>().0.iter().enumerate() {
                if top + y >= height as usize {
                    break;
                }
                let row = &row[..row.len().min(width as usize - left)];
                all[(top + y) * width as usize + left..][..row.len()].copy_from_slice(row);
            }
        }
        Some(all)
    }
}

impl Heights {
    /// `meters` er høydene rad for rad fra toppen. Gir `None` når de ikke
    /// fyller rutenettet.
    pub fn new(
        bounds: [f32; 4],
        size: [u32; 2],
        meters: impl IntoIterator<Item = f32>,
    ) -> Option<Self> {
        let parts: Vec<u16> = meters
            .into_iter()
            .map(|meters| (meters * PARTS).round() as u16)
            .collect();
        let whole = u64::from(size[0]) * u64::from(size[1]) == parts.len() as u64;
        if !whole || parts.is_empty() || bounds[0] >= bounds[2] || bounds[1] >= bounds[3] {
            return None;
        }
        let highest = f32::from(*parts.iter().max()?) / PARTS;
        let mut levels = vec![Level { size, parts }];
        while let Some(last) = levels.last()
            && last.size[0].min(last.size[1]) >= 2 * SHORTEST
        {
            let next = last.halved();
            levels.push(next);
        }
        Some(Self {
            bounds,
            levels,
            details: Vec::new(),
            highest,
        })
    }

    /// Høydene fra en terrengfil. Det grove rutenettet pakkes ut med en gang.
    /// Gir `None` når lagene ikke passer sammen.
    pub fn from_map(map: &HeightMap) -> Option<Self> {
        let (whole, finer) = map.layers.split_first()?;
        let tiles = |finer: usize| map.size.map(|side| (side << finer).div_ceil(TILE));
        if finer.len() > DETAILS {
            return None;
        }
        let meters = whole.unpack(map.size)?;
        let mut heights = Self::new(map.bounds, map.size, meters)?;
        heights.highest = map.highest;
        for (index, layer) in finer.iter().enumerate() {
            let tiles = tiles(index + 1);
            if layer.tiles.len() as u32 != tiles[0] * tiles[1] {
                return None;
            }
            heights.details.push(Detail {
                cell: heights.cell() / (2 << index) as f32,
                tiles,
                step: layer.step,
                packed: layer.tiles.clone(),
            });
        }
        Some(heights)
    }

    /// Bredden på de fineste rutene som dekker hele kartet, i kartenheter.
    pub fn cell(&self) -> f32 {
        (self.bounds[2] - self.bounds[0]) / self.levels[0].size[0] as f32
    }

    /// Nivået der en rute er omtrent så bred som `reach` kartenheter. Det går
    /// trinnløst mellom nivåene. Et negativt nivå bruker lagene i
    /// [`Heights::details`].
    pub fn level(&self, reach: f32) -> f32 {
        (reach / self.cell())
            .log2()
            .clamp(-(self.details.len() as f32), self.levels.len() as f32 - 1.0)
    }

    /// Høyden i meter på et sted på kartet, lest fra nivået `level`.
    pub fn at(&self, near: &Near, map: [f32; 2], level: f32) -> f32 {
        let [min_x, min_y, max_x, max_y] = self.bounds;
        let share = [
            (map[0] - min_x) / (max_x - min_x),
            (map[1] - min_y) / (max_y - min_y),
        ];
        let whole = level.clamp(0.0, self.levels.len() as f32 - 1.0);
        let fine = self.levels[whole as usize].at(share);
        let mut height = match self.levels.get(whole as usize + 1) {
            Some(coarse) => mix(fine, coarse.at(share), whole.fract()),
            None => fine,
        };
        let place = [map[0] - min_x, map[1] - min_y];
        for (index, layer) in near.layers.iter().enumerate() {
            let share = share_of(level, index);
            if share > 0.0 {
                height += share * layer.at(place);
            }
        }
        height
    }
}

/// Hvor mye av det finere laget `index` som er med på et nivå, fra 0 til 1.
fn share_of(level: f32, index: usize) -> f32 {
    (-level - index as f32).clamp(0.0, 1.0)
}

/// Flisene som er pakket ut rundt det spilleren ser.
#[derive(Clone, Default)]
pub struct Near {
    /// Ett for hvert lag i [`Heights::details`].
    pub layers: Vec<NearLayer>,
}

/// Et vindu av fliser i ett lag. En flis har samme plass så lenge den er med,
/// også når vinduet flytter seg. Plassene går i ring, så en tekstur som
/// gjentas, kan leses på tvers av kanten.
#[derive(Clone)]
pub struct NearLayer {
    /// Antall plasser hver vei.
    pub slots: [u32; 2],
    /// Bredden på en flis, i kartenheter.
    pub side: f32,
    /// Antall fliser i hele laget.
    all: [u32; 2],
    /// Den første flisen i vinduet.
    first: [u32; 2],
    tiles: Vec<Option<Arc<Tile>>>,
}

impl Near {
    /// Alle flisene i alle lagene, for verktøyene. Spillet har ikke plass.
    pub fn whole(heights: &Heights) -> Self {
        let layer = |detail: &Detail| NearLayer {
            slots: detail.tiles,
            side: detail.cell * TILE as f32,
            all: detail.tiles,
            first: [0; 2],
            tiles: (0..detail.tiles[1])
                .flat_map(|y| (0..detail.tiles[0]).map(move |x| [x, y]))
                .map(|place| (!detail.is_empty(place)).then(|| Arc::new(detail.unpack(place))))
                .collect(),
        };
        Self {
            layers: heights.details.iter().map(layer).collect(),
        }
    }

    /// Flytter vinduene dit kameraet ser, og pakker ut inntil `most` fliser,
    /// de nærmeste først. Gir `true` når noen gjenstår.
    pub fn follow(&mut self, heights: &Heights, camera: &Camera, most: usize) -> bool {
        let slots = |detail: &Detail| {
            [0, 1].map(|axis| {
                let cells = camera.viewport[axis] * ROOM;
                ((cells / TILE as f32).ceil() as u32 + 2)
                    .min(MOST)
                    .min(detail.tiles[axis])
            })
        };
        let fits = self.layers.len() == heights.details.len()
            && (self.layers.iter().zip(&heights.details))
                .all(|(layer, detail)| layer.slots == slots(detail));
        if !fits {
            let layer = |detail: &Detail| {
                let slots = slots(detail);
                NearLayer {
                    slots,
                    side: detail.cell * TILE as f32,
                    all: detail.tiles,
                    first: [0; 2],
                    tiles: vec![None; (slots[0] * slots[1]) as usize],
                }
            };
            self.layers = heights.details.iter().map(layer).collect();
        }
        let level = heights.level(SHADED / camera.scale);
        let seen = seen(camera);
        let origin = [heights.bounds[0], heights.bounds[1]];
        let mut left = most;
        let mut waiting = false;
        for (index, (layer, detail)) in self.layers.iter_mut().zip(&heights.details).enumerate() {
            if share_of(level, index) <= 0.0 {
                break;
            }
            let center = [0, 1].map(|axis| (camera.center[axis] - origin[axis]) / layer.side);
            for axis in 0..2 {
                let last = detail.tiles[axis] - 1;
                let [from, to] = [seen[axis], seen[axis + 2]].map(|edge| {
                    ((edge - origin[axis]) / layer.side).clamp(0.0, last as f32) as u32
                });
                layer.first[axis] = layer.placed(axis, [from, to], center[axis], last);
            }
            let mut missing = Vec::new();
            for y in layer.first[1]..layer.first[1] + layer.slots[1] {
                for x in layer.first[0]..layer.first[0] + layer.slots[0] {
                    let slot = layer.slot([x, y]);
                    let there = layer.tiles[slot].as_ref();
                    if there.is_some_and(|tile| tile.place == [x, y]) {
                        continue;
                    }
                    layer.tiles[slot] = None;
                    if !detail.is_empty([x, y]) {
                        let away = [x as f32 + 0.5 - center[0], y as f32 + 0.5 - center[1]];
                        missing.push((away[0].hypot(away[1]), [x, y]));
                    }
                }
            }
            missing.sort_by(|a, b| a.0.total_cmp(&b.0));
            waiting |= missing.len() > left;
            for (_, place) in missing.into_iter().take(left) {
                left -= 1;
                let slot = layer.slot(place);
                layer.tiles[slot] = Some(Arc::new(detail.unpack(place)));
            }
        }
        waiting
    }
}

/// Min x, min y, maks x og maks y for det kameraet ser. Et fjell heves
/// oppover, så det rett nedenfor visningen er med.
fn seen(camera: &Camera) -> [f32; 4] {
    let [width, height] = camera.viewport;
    let mut seen = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for y in [-0.02, 0.5, 1.2] {
        for x in [-0.04, 0.5, 1.04] {
            let map = camera.screen_to_map([x * width, y * height]);
            for axis in 0..2 {
                seen[axis] = seen[axis].min(map[axis]);
                seen[axis + 2] = seen[axis + 2].max(map[axis]);
            }
        }
    }
    seen
}

impl Detail {
    fn is_empty(&self, [x, y]: [u32; 2]) -> bool {
        self.packed[(y * self.tiles[0] + x) as usize].is_empty()
    }

    fn unpack(&self, place: [u32; 2]) -> Tile {
        let packed = &self.packed[(place[1] * self.tiles[0] + place[0]) as usize];
        let meters = wavelet::unpack([TILE; 2], packed, self.step);
        Tile {
            place,
            parts: meters
                .into_iter()
                .map(|meters| (meters * PARTS).round() as i16)
                .collect(),
        }
    }
}

impl NearLayer {
    /// Flisen på hver plass, rad for rad, eller `None` der ingenting er
    /// pakket ut.
    pub fn tiles(&self) -> &[Option<Arc<Tile>>] {
        &self.tiles
    }

    /// Det vinduet dekker, i kartenheter fra hjørnet av kartet: min x, min y,
    /// maks x og maks y. Der laget selv slutter, er det en flis til, for der
    /// skal det ikke tones ut.
    pub fn window(&self) -> [f32; 4] {
        let low = |axis: usize| match self.first[axis] {
            0 => -self.side,
            first => first as f32 * self.side,
        };
        let high = |axis: usize| match self.first[axis] + self.slots[axis] {
            end if end == self.all[axis] => (end + 1) as f32 * self.side,
            end => end as f32 * self.side,
        };
        [low(0), low(1), high(0), high(1)]
    }

    fn slot(&self, [x, y]: [u32; 2]) -> usize {
        ((y % self.slots[1]) * self.slots[0] + x % self.slots[0]) as usize
    }

    /// Den første flisen langs en akse når `from` til `to` skal være med.
    /// Vinduet blir liggende så lenge det dekker dem. Er det ikke plass til
    /// alle, går de nærmest midten foran.
    fn placed(&self, axis: usize, [from, to]: [u32; 2], center: f32, last: u32) -> u32 {
        let slots = self.slots[axis];
        let first = self.first[axis];
        if first <= from && to < first + slots {
            return first;
        }
        let wide = to + 1 - from;
        let first = if wide <= slots {
            from.saturating_sub((slots - wide) / 2)
        } else {
            let middle = (center - slots as f32 / 2.0).round().max(0.0) as u32;
            middle.clamp(from, to + 1 - slots)
        };
        first.min(last + 1 - slots)
    }

    /// Forskjellen i meter på et sted, i kartenheter fra hjørnet av kartet.
    fn at(&self, place: [f32; 2]) -> f32 {
        let cells = place.map(|part| part / self.side * TILE as f32);
        let ((left, x), (above, y)) = (between(cells[0]), between(cells[1]));
        let read = |x: f32, y: f32| {
            if x < 0.0 || y < 0.0 {
                return 0.0;
            }
            let [x, y] = [x as u32, y as u32];
            let place = [x / TILE, y / TILE];
            match &self.tiles[self.slot(place)] {
                Some(tile) if tile.place == place => {
                    f32::from(tile.parts[(y % TILE * TILE + x % TILE) as usize])
                }
                _ => 0.0,
            }
        };
        let top = mix(read(left, above), read(left + 1.0, above), x);
        let bottom = mix(read(left, above + 1.0), read(left + 1.0, above + 1.0), x);
        mix(top, bottom, y) / PARTS * self.edge(place)
    }

    /// Laget tones ut langs kanten av vinduet, for der det ikke er plass til
    /// alt spilleren ser, skal ingen kant synes. 1 inne i vinduet.
    fn edge(&self, place: [f32; 2]) -> f32 {
        let [min_x, min_y, max_x, max_y] = self.window();
        let [x, y] = place;
        let inside = (x - min_x).min(max_x - x).min(y - min_y).min(max_y - y);
        (inside * EDGE / self.side).clamp(0.0, 1.0)
    }
}

/// Overgangen langs kanten av et vindu er en flis delt på dette.
pub const EDGE: f32 = 2.0;

/// Kameraet over et kart der fjellene er hevet. Uten høyder, eller når kartet
/// ses rett ovenfra, er det det samme som kameraet alene.
#[derive(Clone, Copy)]
pub struct Raised<'a> {
    pub camera: &'a Camera,
    heights: Option<(&'a Heights, &'a Near)>,
}

/// Så mange ganger prøves bakken langs strålen fra et trykk før den er
/// funnet, og så mange ganger halveres steget etterpå.
const STEPS: usize = 64;
const HALVINGS: usize = 10;

impl<'a> Raised<'a> {
    pub fn new(camera: &'a Camera, heights: Option<(&'a Heights, &'a Near)>) -> Self {
        Self {
            camera,
            heights: heights.filter(|_| camera.tilt() > 0.0),
        }
    }

    /// Hvor høyt bakken er hevet på et sted, i skjermpunkter.
    fn ground(&self, (heights, near): (&Heights, &Near), map: [f32; 2]) -> f32 {
        heights.at(near, map, heights.level(self.camera.grid_cell())) * self.camera.lift()
    }

    pub fn map_to_screen(&self, map: [f32; 2]) -> [f32; 2] {
        match self.heights {
            Some(heights) => self.camera.lifted(map, self.ground(heights, map)),
            None => self.camera.map_to_screen(map),
        }
    }

    /// Stedet på bakken spilleren ser i et skjermpunkt. Det er det første
    /// strålen fra øyet treffer, så en fjellside skjuler det som er bak.
    pub fn screen_to_map(&self, screen: [f32; 2]) -> [f32; 2] {
        let Some(heights) = self.heights else {
            return self.camera.screen_to_map(screen);
        };
        // Strålen følges nedover fra høyden til det høyeste fjellet.
        let top = heights.0.highest * self.camera.lift();
        let above = |share: f32| {
            let altitude = top * (1.0 - share);
            let map = self.camera.at_altitude(screen, altitude);
            (altitude > self.ground(heights, map), map)
        };
        let (mut high, mut low) = (0.0, 1.0);
        for step in 1..STEPS {
            let share = step as f32 / STEPS as f32;
            if above(share).0 {
                high = share;
            } else {
                low = share;
                break;
            }
        }
        for _ in 0..HALVINGS {
            let middle = (high + low) / 2.0;
            if above(middle).0 {
                high = middle;
            } else {
                low = middle;
            }
        }
        above(low).1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::Lean;
    use crate::terrain::HeightLayer;

    /// Et kart på 100 x 100 kilometer med en rygg på tvers midt på.
    fn ridge() -> Heights {
        let meters = (0..200).flat_map(|y: i32| {
            let height = (2000.0 - (y - 100).abs() as f32 * 500.0).max(0.0);
            std::iter::repeat_n(height, 200)
        });
        Heights::new([0.0, 0.0, 100_000.0, 100_000.0], [200, 200], meters).unwrap()
    }

    fn camera() -> Camera {
        Camera {
            center: [50_000.0, 50_000.0],
            scale: 0.005,
            viewport: [390.0, 844.0],
            curve: 0.0,
            lean: Some(Lean {
                start: 0.0001,
                full: 0.001,
                raised: 1.0,
            }),
        }
        .on_globe(20_000.0)
    }

    #[test]
    fn heights_are_read_between_the_cells_and_get_coarser() {
        let heights = Heights::new(
            [0.0, 0.0, 32.0, 32.0],
            [32, 32],
            (0..32 * 32).map(|index| (index % 32) as f32 * 10.0),
        )
        .unwrap();
        let near = Near::default();
        assert_eq!(heights.cell(), 1.0);
        assert_eq!(heights.highest, 310.0);
        // Midt i en rute, og midt mellom to.
        assert_eq!(heights.at(&near, [4.5, 10.5], 0.0), 40.0);
        assert_eq!(heights.at(&near, [5.0, 10.5], 0.0), 45.0);
        // Utenfor gjelder kanten.
        assert_eq!(heights.at(&near, [-50.0, 10.0], 0.0), 0.0);
        assert_eq!(heights.at(&near, [90.0, 10.0], 0.0), 310.0);
        // En jevn skråning er like høy i de grovere rutene.
        assert_eq!(heights.levels.len(), 3);
        for level in [0.5, 1.0, 1.7, 2.0] {
            assert!((heights.at(&near, [16.0, 16.0], level) - 155.0).abs() < 0.3);
        }
        assert_eq!(heights.level(0.1), 0.0);
        assert_eq!(heights.level(2.0), 1.0);
        assert_eq!(heights.level(1e9), 2.0);
        assert!(Heights::new([0.0, 0.0, 1.0, 1.0], [2, 2], [0.0; 3]).is_none());
    }

    #[test]
    fn a_tap_hits_the_ground_that_is_seen_there() {
        let (heights, camera, near) = (ridge(), camera(), Near::default());
        let raised = Raised::new(&camera, Some((&heights, &near)));
        // Ryggen er hevet, så den ses høyere på skjermen enn havet der.
        // Midten av den høyeste ruten er en halv rute nedenfor midten av kartet.
        let top = [50_000.0, 50_300.0];
        assert!(raised.map_to_screen(top)[1] < camera.map_to_screen(top)[1] - 10.0);
        for map in [
            top,
            // Lia mot spilleren, og sletta foran og langt bak ryggen.
            [30_000.0, 51_000.0],
            [70_000.0, 80_000.0],
            [40_000.0, 10_000.0],
        ] {
            let screen = raised.map_to_screen(map);
            let back = raised.screen_to_map(screen);
            let off = (back[0] - map[0]).hypot(back[1] - map[1]) * camera.scale;
            assert!(off < 1.0, "{map:?} ble {back:?}");
        }
        // Rett bak ryggen er bakken skjult. Trykket treffer ryggen foran.
        let hidden = [50_000.0, 47_000.0];
        let seen = raised.screen_to_map(raised.map_to_screen(hidden));
        assert!(seen[1] > hidden[1] + 1000.0, "{seen:?}");
    }

    #[test]
    fn a_map_seen_from_above_is_not_raised() {
        let (heights, near) = (ridge(), Near::default());
        let camera = Camera {
            lean: None,
            ..camera()
        };
        let raised = Raised::new(&camera, Some((&heights, &near)));
        let map = [42_000.0, 50_000.0];
        assert_eq!(raised.map_to_screen(map), camera.map_to_screen(map));
        assert_eq!(
            raised.screen_to_map([10.0, 20.0]),
            camera.screen_to_map([10.0, 20.0])
        );
    }

    /// Et kart på 512 x 512 kilometer med ett finere lag, der alle flisene er
    /// 100 meter høyere enn det grove rutenettet.
    fn raised_plain() -> Heights {
        let layer = |tiles: usize, meters: f32| HeightLayer {
            step: 1.0,
            tiles: vec![wavelet::pack([TILE; 2], &[meters; (TILE * TILE) as usize], 1.0); tiles],
        };
        Heights::from_map(&HeightMap {
            bounds: [0.0, 0.0, 512_000.0, 512_000.0],
            size: [1024, 1024],
            highest: 700.0,
            layers: vec![layer(16, 500.0), layer(64, 100.0)],
        })
        .unwrap()
    }

    #[test]
    fn details_are_unpacked_around_the_view() {
        let heights = raised_plain();
        assert_eq!((heights.cell(), heights.details[0].cell), (500.0, 250.0));
        let mut camera = Camera {
            center: [100_000.0, 400_000.0],
            scale: 0.004,
            viewport: [390.0, 844.0],
            curve: 0.0,
            lean: None,
        };
        let mut near = Near::default();
        let close = heights.level(SHADED / camera.scale);
        assert_eq!(close, -1.0);
        // Før noe er pakket ut, er bakken som i det grove rutenettet.
        let rough = heights.at(&near, camera.center, close);
        assert!((rough - 500.0).abs() < 1.0);
        // De nærmeste kommer først.
        assert!(near.follow(&heights, &camera, 1));
        assert!((heights.at(&near, camera.center, close) - 600.0).abs() < 1.5);
        while near.follow(&heights, &camera, 5) {}
        for screen in [[0.0, 0.0], [390.0, 0.0], [390.0, 844.0], [0.0, 844.0]] {
            let map = camera.screen_to_map(screen);
            assert!((heights.at(&near, map, close) - 600.0).abs() < 1.5);
            // Halvveis mellom nivåene er halvparten av laget med.
            assert!((heights.at(&near, map, -0.5) - 550.0).abs() < 1.5);
        }
        // En liten bevegelse pakker ikke ut noe nytt, og flisene som fortsatt
        // er med, beholdes når vinduet flytter seg.
        let kept = |a: &Near, b: &Near| {
            let tiles = a.layers[0].tiles.iter().zip(&b.layers[0].tiles);
            let same = |(a, b): &(&Option<Arc<Tile>>, &Option<Arc<Tile>>)| match (a, b) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                _ => false,
            };
            tiles.filter(same).count()
        };
        let before = near.clone();
        let all = before.layers[0].tiles.len();
        camera.center[0] += 10.0;
        near.follow(&heights, &camera, usize::MAX);
        assert_eq!(kept(&near, &before), all);
        camera.center = [440_000.0, 330_000.0];
        near.follow(&heights, &camera, usize::MAX);
        assert!((1..all).contains(&kept(&near, &before)));
        assert!((heights.at(&near, camera.center, close) - 600.0).abs() < 1.5);
        // Langt unna er ikke laget med, og da pakkes ingenting ut.
        camera.scale = 0.0005;
        camera.center = [400_000.0, 100_000.0];
        let before = near.clone();
        assert!(!near.follow(&heights, &camera, 5));
        assert_eq!(kept(&near, &before), all);
    }

    #[test]
    fn broken_layers_are_rejected() {
        let map = HeightMap {
            bounds: [0.0, 0.0, 10.0, 10.0],
            size: [300, 300],
            highest: 1.0,
            layers: vec![HeightLayer {
                step: 1.0,
                tiles: vec![Vec::new(); 4],
            }],
        };
        assert!(Heights::from_map(&map).is_some());
        for broken in [
            HeightMap {
                layers: Vec::new(),
                ..map.clone()
            },
            HeightMap {
                size: [600, 300],
                ..map.clone()
            },
            HeightMap {
                size: [0, 300],
                ..map.clone()
            },
        ] {
            assert!(Heights::from_map(&broken).is_none());
        }
    }
}
