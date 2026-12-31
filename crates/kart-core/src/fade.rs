//! Hvor tydelig kartet tegnes rundt et brett. Brettet har full styrke, og
//! omgivelsene svinner hen med avstanden, så kartet ikke slutter i en kant.

use crate::map::{CONTEXT, LoadedMap};

/// Rutene langs den lengste siden av kartet.
const CELLS: usize = 256;
/// Hvor langt fra brettet omgivelsene synes, som andel av brettets største
/// utstrekning.
const REACH: f32 = 0.22;
/// Avstanden fra brettet, i ruter, der styrken begynner å avta. Brettet selv
/// ligger alltid innenfor, også når rendereren jevner ut mellom rutene.
const START: f32 = 1.5;
/// Står for «ingen rute i nærheten» i avstandsregningen.
const FAR: f32 = 1e9;

/// Styrken i et rutenett over kartet.
pub struct Fade {
    /// Flaten rutene dekker, som `[min_x, min_y, max_x, max_y]`.
    pub bounds: [f32; 4],
    /// Antall ruter bortover og nedover.
    pub size: [u32; 2],
    /// Én verdi per rute, rad for rad fra `min_y`. 255 er full styrke.
    pub values: Vec<u8>,
    /// Hvor tydelig havet tegnes. Landet på kartet slutter i en kant, men
    /// havet fortsetter utenfor den og svinner hen med avstanden fra brettet.
    pub sea: SeaFade,
}

/// Styrken til havet, i like store ruter som [`Fade`] og et stykke utenfor.
pub struct SeaFade {
    pub bounds: [f32; 4],
    pub size: [u32; 2],
    pub values: Vec<u8>,
}

impl Fade {
    /// Styrken rundt enhetene `in_board` velger. Styrken er full ut til
    /// `clear` fra dem, som andel av brettets største utstrekning, og avtar
    /// derfra. Uten slike enheter har hele kartet full styrke.
    pub fn around(map: &LoadedMap, in_board: impl Fn(u32) -> bool, clear: f32) -> Self {
        let [min_x, min_y, max_x, max_y] = map.bounds;
        let cell = ((max_x - min_x).max(max_y - min_y) / CELLS as f32).max(f32::MIN_POSITIVE);
        let count = |length: f32| ((length / cell).ceil() as usize).clamp(1, CELLS);
        let (nx, ny) = (count(max_x - min_x), count(max_y - min_y));
        let to_cells = |point: [f32; 2]| [(point[0] - min_x) / cell, (point[1] - min_y) / cell];

        // Havet når så langt utenfor kartet.
        let around = (nx.max(ny) as f32 * (REACH + clear.max(0.0)) + START).ceil() as usize + 1;
        let (wide, high) = (nx + 2 * around, ny + 2 * around);

        // Rutene brettet berører, og utstrekningen til brettet i ruter.
        let mut distance = vec![FAR; wide * high];
        let mut extent = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for corners in map.indices.as_chunks::<3>().0 {
            let unit = map.vertex_units[corners[0] as usize];
            if unit == CONTEXT || !in_board(unit) {
                continue;
            }
            let triangle = corners.map(|index| to_cells(map.positions[index as usize]));
            let mut area = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
            for [x, y] in triangle {
                area = [
                    area[0].min(x),
                    area[1].min(y),
                    area[2].max(x),
                    area[3].max(y),
                ];
            }
            extent = [
                extent[0].min(area[0]),
                extent[1].min(area[1]),
                extent[2].max(area[2]),
                extent[3].max(area[3]),
            ];
            let index = |value: f32, count: usize| (value.max(0.0) as usize).min(count - 1);
            let (x0, x1) = (index(area[0], nx), index(area[2], nx));
            let (y0, y1) = (index(area[1], ny), index(area[3], ny));
            for y in y0..=y1 {
                for x in x0..=x1 {
                    if (x0 == x1 && y0 == y1) || touches(triangle, x as f32, y as f32) {
                        distance[(y + around) * wide + x + around] = 0.0;
                    }
                }
            }
        }
        let bounds = [
            min_x,
            min_y,
            min_x + nx as f32 * cell,
            min_y + ny as f32 * cell,
        ];
        let size = [nx as u32, ny as u32];
        let past = around as f32 * cell;
        let sea = |strength: &dyn Fn(usize) -> f32| SeaFade {
            bounds: [
                bounds[0] - past,
                bounds[1] - past,
                bounds[2] + past,
                bounds[3] + past,
            ],
            size: [wide as u32, high as u32],
            values: (0..wide * high)
                .map(|index| (strength(index) * 255.0).round() as u8)
                .collect(),
        };
        if extent[0] > extent[2] {
            return Self {
                bounds,
                size,
                values: vec![255; nx * ny],
                sea: sea(&|index| {
                    let outside = |at: usize, count: usize| {
                        around
                            .saturating_sub(at)
                            .max((at + 1).saturating_sub(around + count))
                    };
                    let away = [outside(index % wide, nx), outside(index / wide, ny)];
                    let away = (away[0] as f32).hypot(away[1] as f32);
                    1.0 - smoothstep(0.0, around as f32, away)
                }),
            };
        }

        // Kvadrert avstand til brettet, først nedover og så bortover.
        let longest = wide.max(high);
        let mut line = vec![0.0; longest];
        let mut result = vec![0.0; longest];
        let mut scratch = Scratch::new(longest);
        for x in 0..wide {
            for y in 0..high {
                line[y] = distance[y * wide + x];
            }
            scratch.distances(&line[..high], &mut result[..high]);
            for y in 0..high {
                distance[y * wide + x] = result[y];
            }
        }
        for row in distance.chunks_mut(wide) {
            scratch.distances(row, &mut result[..wide]);
            row.copy_from_slice(&result[..wide]);
        }

        let longest = (extent[2] - extent[0]).max(extent[3] - extent[1]);
        let start = START + longest * clear.max(0.0);
        let reach = (longest * REACH).max(4.0);
        // Kartet slutter ved kanten av rutenettet, så omgivelsene svinner hen
        // mot den også. Nær brettet teller ikke kanten.
        let margin = reach * 0.5;
        let values = (0..nx * ny)
            .map(|index| {
                let (x, y) = (index % nx, index / nx);
                let from_board = distance[(y + around) * wide + x + around].sqrt();
                let (x, y) = (x as f32, y as f32);
                let from_edge = x.min(y).min(nx as f32 - 1.0 - x).min(ny as f32 - 1.0 - y);
                let near_edge = 1.0 - smoothstep(0.0, margin, from_edge);
                let outside = smoothstep(START, START + margin, from_board);
                let strength = (1.0 - smoothstep(start, start + reach, from_board))
                    * (1.0 - outside * near_edge);
                (strength * 255.0).round() as u8
            })
            .collect();
        Self {
            bounds,
            size,
            values,
            sea: sea(&|index| 1.0 - smoothstep(start, start + reach, distance[index].sqrt())),
        }
    }

    /// Styrken i ruten `point` ligger i, av 255. Utenfor rutenettet er det
    /// ikke noe kart, og styrken er 0.
    pub fn at(&self, point: [f32; 2]) -> u8 {
        let [min_x, min_y, max_x, max_y] = self.bounds;
        let x = (point[0] - min_x) / (max_x - min_x) * self.size[0] as f32;
        let y = (point[1] - min_y) / (max_y - min_y) * self.size[1] as f32;
        if !(0.0..self.size[0] as f32).contains(&x) || !(0.0..self.size[1] as f32).contains(&y) {
            return 0;
        }
        self.values[y as usize * self.size[0] as usize + x as usize]
    }
}

fn smoothstep(from: f32, to: f32, value: f32) -> f32 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Om trekanten berører ruten med hjørnet `(x, y)` og side 1. Kalleren har
/// alt sjekket at ruten ligger i rektangelet rundt trekanten, så det gjenstår
/// å se om en av kantene skiller dem.
fn touches(triangle: [[f32; 2]; 3], x: f32, y: f32) -> bool {
    let cross = |a: [f32; 2], b: [f32; 2], p: [f32; 2]| {
        (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
    };
    let corners = [[x, y], [x + 1.0, y], [x, y + 1.0], [x + 1.0, y + 1.0]];
    (0..3).all(|edge| {
        let (a, b, c) = (
            triangle[edge],
            triangle[(edge + 1) % 3],
            triangle[(edge + 2) % 3],
        );
        let inside = cross(a, b, c);
        // En trekant uten areal har ingen innside å skille med.
        inside == 0.0 || corners.iter().any(|&p| cross(a, b, p) * inside >= 0.0)
    })
}

/// Arbeidsminnet til avstandsregningen langs én linje.
struct Scratch {
    /// Rutene som har en parabel i den nedre omhyllingen.
    sites: Vec<usize>,
    /// Hvor parabelen til hver slik rute tar over for den forrige.
    starts: Vec<f32>,
}

impl Scratch {
    fn new(longest: usize) -> Self {
        Self {
            sites: vec![0; longest],
            starts: vec![0.0; longest + 1],
        }
    }

    /// Kvadrert avstand langs én linje, etter Felzenszwalb og Huttenlocher:
    /// `to[q]` blir den minste av `from[p] + (q - p)²`.
    fn distances(&mut self, from: &[f32], to: &mut [f32]) {
        let height = |p: usize| from[p] + (p * p) as f32;
        let mut last = 0;
        self.sites[0] = 0;
        self.starts[0] = f32::NEG_INFINITY;
        self.starts[1] = f32::INFINITY;
        for q in 1..from.len() {
            loop {
                let p = self.sites[last];
                let crossing = (height(q) - height(p)) / (2.0 * (q - p) as f32);
                if crossing <= self.starts[last] && last > 0 {
                    last -= 1;
                    continue;
                }
                last += 1;
                self.sites[last] = q;
                self.starts[last] = crossing;
                self.starts[last + 1] = f32::INFINITY;
                break;
            }
        }
        let mut current = 0;
        for (q, value) in to.iter_mut().enumerate() {
            while self.starts[current + 1] < q as f32 {
                current += 1;
            }
            let p = self.sites[current];
            *value = from[p] + (q as f32 - p as f32).powi(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::tests::tiny_pack;

    fn at(fade: &Fade, point: [f32; 2]) -> u8 {
        fade.at(point)
    }

    #[test]
    fn the_board_is_full_strength_and_the_rest_fades_with_distance() {
        let map = LoadedMap::from_pack(&tiny_pack(), 0).unwrap();
        // Brettet er kvadratet til venstre, fra 0 til 10.
        let fade = Fade::around(&map, |unit| unit == 0, 0.0);
        assert_eq!(fade.values.len(), (fade.size[0] * fade.size[1]) as usize);
        for point in [[0.1, 0.1], [5.0, 5.0], [9.9, 9.9], [10.05, 5.0]] {
            assert_eq!(at(&fade, point), 255, "punkt {point:?}");
        }
        let strengths = [10.5, 11.0, 11.5, 12.0, 15.0].map(|x| at(&fade, [x, 5.0]));
        assert!(strengths.is_sorted_by(|a, b| a >= b), "{strengths:?}");
        assert!(strengths[0] > strengths[3]);
        assert!(strengths[1] > 0 && strengths[1] < 255);
        assert_eq!(strengths[4], 0);

        // Havet fortsetter utenfor kartet, og er borte ytterst.
        let sea = &fade.sea;
        let [width, height] = sea.size.map(|side| side as usize);
        assert_eq!(sea.values.len(), width * height);
        assert!(sea.bounds[0] < fade.bounds[0] && sea.bounds[3] > fade.bounds[3]);
        let row = &sea.values[height / 2 * width..][..width];
        assert_eq!((row[0], row[width - 1]), (0, 0));
        assert!(row.contains(&255));

        // Med klaring holder styrken seg et stykke ut fra brettet.
        let clear = Fade::around(&map, |unit| unit == 0, 0.1);
        assert_eq!(at(&clear, [10.9, 5.0]), 255);
        assert!(at(&clear, [12.0, 5.0]) < 255);
    }

    #[test]
    fn a_map_without_a_board_keeps_full_strength() {
        let map = LoadedMap::from_pack(&tiny_pack(), 0).unwrap();
        let fade = Fade::around(&map, |_| false, 0.0);
        assert!(fade.values.iter().all(|&value| value == 255));
    }

    #[test]
    fn distances_along_a_line_are_exact() {
        let from = [FAR, FAR, 0.0, FAR, FAR, FAR, 0.0, FAR];
        let mut to = [0.0; 8];
        Scratch::new(8).distances(&from, &mut to);
        assert_eq!(to, [4.0, 1.0, 0.0, 1.0, 4.0, 1.0, 0.0, 1.0]);
    }

    #[test]
    fn a_thin_triangle_only_touches_the_cells_it_crosses() {
        let diagonal = [[0.0, 0.0], [4.0, 4.0], [4.0, 3.9]];
        assert!(touches(diagonal, 2.0, 2.0));
        assert!(!touches(diagonal, 0.0, 3.0));
        assert!(!touches(diagonal, 3.0, 0.0));
    }
}
