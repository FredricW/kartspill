//! Høydene under et kart i minnet: et rutenett med meter over havet, og de
//! samme høydene i stadig grovere ruter. Rendereren skygger og hever kartet
//! etter dem, og [`Raised`] regner det samme på prosessoren, så et trykk
//! treffer det spilleren ser.

use crate::camera::Camera;

/// Så mange deler en meter lagres i. 16 biter rekker da til 16 kilometer.
const PARTS: f32 = 4.0;
/// Rutenettet halveres til den korteste siden er så kort.
const SHORTEST: u32 = 8;

pub struct Heights {
    /// Min x, min y, maks x og maks y i kartenheter.
    pub bounds: [f32; 4],
    /// Fra de fineste rutene til de groveste. Hvert nivå har halvparten så
    /// mange ruter hver vei.
    pub levels: Vec<Level>,
    /// Den høyeste ruten, i meter.
    pub highest: f32,
}

pub struct Level {
    pub size: [u32; 2],
    /// Rad for rad fra toppen, i deler av en meter.
    parts: Vec<u16>,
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
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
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
            highest,
        })
    }

    /// Bredden på de fineste rutene, i kartenheter.
    pub fn cell(&self) -> f32 {
        (self.bounds[2] - self.bounds[0]) / self.levels[0].size[0] as f32
    }

    /// Nivået der en rute er omtrent så bred som `reach` kartenheter. Det går
    /// trinnløst mellom nivåene.
    pub fn level(&self, reach: f32) -> f32 {
        (reach / self.cell())
            .max(1.0)
            .log2()
            .min(self.levels.len() as f32 - 1.0)
    }

    /// Høyden i meter på et sted på kartet, lest fra nivået `level`.
    pub fn at(&self, map: [f32; 2], level: f32) -> f32 {
        let [min_x, min_y, max_x, max_y] = self.bounds;
        let share = [
            (map[0] - min_x) / (max_x - min_x),
            (map[1] - min_y) / (max_y - min_y),
        ];
        let level = level.clamp(0.0, self.levels.len() as f32 - 1.0);
        let fine = self.levels[level as usize].at(share);
        match self.levels.get(level as usize + 1) {
            Some(coarse) => fine + (coarse.at(share) - fine) * level.fract(),
            None => fine,
        }
    }
}

/// Kameraet over et kart der fjellene er hevet. Uten høyder, eller når kartet
/// ses rett ovenfra, er det det samme som kameraet alene.
#[derive(Clone, Copy)]
pub struct Raised<'a> {
    pub camera: &'a Camera,
    heights: Option<&'a Heights>,
}

/// Så mange ganger prøves bakken langs strålen fra et trykk før den er
/// funnet, og så mange ganger halveres steget etterpå.
const STEPS: usize = 64;
const HALVINGS: usize = 10;

impl<'a> Raised<'a> {
    pub fn new(camera: &'a Camera, heights: Option<&'a Heights>) -> Self {
        Self {
            camera,
            heights: heights.filter(|_| camera.tilt() > 0.0),
        }
    }

    /// Hvor høyt bakken er hevet på et sted, i skjermpunkter.
    fn ground(&self, heights: &Heights, map: [f32; 2]) -> f32 {
        heights.at(map, heights.level(self.camera.grid_cell())) * self.camera.lift()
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
        let top = heights.highest * self.camera.lift();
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
        assert_eq!(heights.cell(), 1.0);
        assert_eq!(heights.highest, 310.0);
        // Midt i en rute, og midt mellom to.
        assert_eq!(heights.at([4.5, 10.5], 0.0), 40.0);
        assert_eq!(heights.at([5.0, 10.5], 0.0), 45.0);
        // Utenfor gjelder kanten.
        assert_eq!(heights.at([-50.0, 10.0], 0.0), 0.0);
        assert_eq!(heights.at([90.0, 10.0], 0.0), 310.0);
        // En jevn skråning er like høy i de grovere rutene.
        assert_eq!(heights.levels.len(), 3);
        for level in [0.5, 1.0, 1.7, 2.0] {
            assert!((heights.at([16.0, 16.0], level) - 155.0).abs() < 0.3);
        }
        assert_eq!(heights.level(0.1), 0.0);
        assert_eq!(heights.level(2.0), 1.0);
        assert_eq!(heights.level(1e9), 2.0);
        assert!(Heights::new([0.0, 0.0, 1.0, 1.0], [2, 2], [0.0; 3]).is_none());
    }

    #[test]
    fn a_tap_hits_the_ground_that_is_seen_there() {
        let (heights, camera) = (ridge(), camera());
        let raised = Raised::new(&camera, Some(&heights));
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
        let heights = ridge();
        let camera = Camera {
            lean: None,
            ..camera()
        };
        let raised = Raised::new(&camera, Some(&heights));
        let map = [42_000.0, 50_000.0];
        assert_eq!(raised.map_to_screen(map), camera.map_to_screen(map));
        assert_eq!(
            raised.screen_to_map([10.0, 20.0]),
            camera.screen_to_map([10.0, 20.0])
        );
    }
}
