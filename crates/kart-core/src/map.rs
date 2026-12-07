//! Et kart fra en kartpakke, pakket ut til det rendereren og treffsjekken trenger.

use crate::geo::point_in_triangle;
use crate::pack::{Pack, Side, decode_points};
use crate::projection::Projection;

/// Verdien som står for omgivelser i [`LoadedMap::vertex_units`].
pub const CONTEXT: u32 = u32::MAX;

const GRID: usize = 96;

pub struct LoadedMap {
    pub projection: Projection,
    pub positions: Vec<[f32; 2]>,
    /// Minste enhet per punkt, eller [`CONTEXT`].
    pub vertex_units: Vec<u32>,
    pub indices: Vec<u32>,
    pub arcs: Vec<LoadedArc>,
    /// `[min_x, min_y, max_x, max_y]`.
    pub bounds: [f32; 4],
    /// Omsluttende rektangel per minste enhet.
    pub unit_bounds: Vec<[f32; 4]>,
    pub unit_count: u32,
    /// Trekantnumre per rute i et rutenett over kartet.
    grid: Vec<Vec<u32>>,
}

pub struct LoadedArc {
    pub points: Vec<[f32; 2]>,
    pub sides: [Side; 2],
}

impl LoadedMap {
    /// Pakker ut det fineste detaljnivået til kart nummer `map`.
    pub fn from_pack(pack: &Pack, map: usize) -> Option<Self> {
        let geometry = pack.maps.get(map)?;
        let lod = geometry.lods.last()?;
        let unit_count = pack.levels.first()?.features.len() as u32;
        let positions = decode_points(&lod.vertices, geometry.unit);
        let mut vertex_units = Vec::with_capacity(positions.len());
        let mut indices = Vec::new();
        let mut unit_bounds = vec![[f32::MAX, f32::MAX, f32::MIN, f32::MIN]; unit_count as usize];
        let mut start = 0u32;
        for shape in &lod.shapes {
            let unit = shape.feature.unwrap_or(CONTEXT);
            for offset in 0..shape.vertex_count {
                vertex_units.push(unit);
                if let Some(bounds) = unit_bounds.get_mut(unit as usize) {
                    let point = positions[(start + offset) as usize];
                    *bounds = grow(*bounds, point);
                }
            }
            indices.extend(shape.indices.iter().map(|index| start + index));
            start += shape.vertex_count;
        }
        if vertex_units.len() != positions.len() {
            return None;
        }

        let arc_points = decode_points(&lod.arc_vertices, geometry.unit);
        let mut arcs = Vec::with_capacity(lod.arcs.len());
        let mut arc_start = 0usize;
        for arc in &lod.arcs {
            let end = arc_start + arc.vertex_count as usize;
            arcs.push(LoadedArc {
                points: arc_points.get(arc_start..end)?.to_vec(),
                sides: arc.sides,
            });
            arc_start = end;
        }

        let bounds = geometry.bounds;
        let mut grid = vec![Vec::new(); GRID * GRID];
        for (triangle, corners) in indices.as_chunks::<3>().0.iter().enumerate() {
            if vertex_units[corners[0] as usize] == CONTEXT {
                continue;
            }
            let points = corners.map(|index| positions[index as usize]);
            let mut area = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
            for point in points {
                area = grow(area, point);
            }
            let (x0, y0) = cell(bounds, [area[0], area[1]]);
            let (x1, y1) = cell(bounds, [area[2], area[3]]);
            for y in y0..=y1 {
                for x in x0..=x1 {
                    grid[y * GRID + x].push(triangle as u32);
                }
            }
        }

        Some(Self {
            projection: geometry.projection,
            positions,
            vertex_units,
            indices,
            arcs,
            bounds,
            unit_bounds,
            unit_count,
            grid,
        })
    }

    /// Minste enhet som inneholder `point`.
    pub fn unit_at(&self, point: [f32; 2]) -> Option<u32> {
        let [min_x, min_y, max_x, max_y] = self.bounds;
        if point[0] < min_x || point[0] > max_x || point[1] < min_y || point[1] > max_y {
            return None;
        }
        let (x, y) = cell(self.bounds, point);
        self.grid[y * GRID + x].iter().find_map(|&triangle| {
            let corners = &self.indices[triangle as usize * 3..triangle as usize * 3 + 3];
            let points = [0, 1, 2].map(|i| self.positions[corners[i] as usize]);
            point_in_triangle(point, points).then(|| self.vertex_units[corners[0] as usize])
        })
    }
}

fn grow(bounds: [f32; 4], point: [f32; 2]) -> [f32; 4] {
    [
        bounds[0].min(point[0]),
        bounds[1].min(point[1]),
        bounds[2].max(point[0]),
        bounds[3].max(point[1]),
    ]
}

fn cell(bounds: [f32; 4], point: [f32; 2]) -> (usize, usize) {
    let axis = |value: f32, min: f32, max: f32| {
        let t = (value - min) / (max - min).max(f32::EPSILON);
        ((t * GRID as f32) as isize).clamp(0, GRID as isize - 1) as usize
    };
    (
        axis(point[0], bounds[0], bounds[2]),
        axis(point[1], bounds[1], bounds[3]),
    )
}

impl Pack {
    /// Flatenivået som tegnes for et brett på `level`: nivået selv, eller
    /// bakgrunnen til et punktnivå.
    pub fn area_level(&self, level: u32) -> u32 {
        self.levels
            .get(level as usize)
            .and_then(|level| level.backdrop)
            .unwrap_or(level)
    }

    /// Forekomsten på `level` som minste enhet `unit` hører til.
    pub fn feature_of(&self, level: u32, unit: u32) -> Option<u32> {
        let mut feature = unit;
        for current in 0..level {
            feature = self
                .levels
                .get(current as usize)?
                .features
                .get(feature as usize)?
                .parent?;
        }
        Some(feature)
    }

    /// Omsluttende rektangel for en forekomst på `level`.
    pub fn feature_bounds(&self, map: &LoadedMap, level: u32, feature: u32) -> Option<[f32; 4]> {
        let mut bounds: Option<[f32; 4]> = None;
        for unit in 0..map.unit_count {
            if self.feature_of(level, unit) == Some(feature) {
                let unit_bounds = map.unit_bounds[unit as usize];
                bounds = Some(match bounds {
                    Some(b) => grow(
                        grow(b, [unit_bounds[0], unit_bounds[1]]),
                        [unit_bounds[2], unit_bounds[3]],
                    ),
                    None => unit_bounds,
                });
            }
        }
        bounds
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::tests::tiny_pack;

    #[test]
    fn finds_the_unit_under_a_point() {
        let pack = tiny_pack();
        let map = LoadedMap::from_pack(&pack, 0).unwrap();
        assert_eq!(map.unit_at([3.0, 4.0]), Some(0));
        assert_eq!(map.unit_at([17.0, 9.0]), Some(1));
        assert_eq!(map.unit_at([25.0, 5.0]), None);
        assert_eq!(map.unit_bounds[1], [10.0, 0.0, 20.0, 10.0]);
    }

    #[test]
    fn grid_lookup_agrees_with_trying_every_triangle() {
        let pack = tiny_pack();
        let map = LoadedMap::from_pack(&pack, 0).unwrap();
        for step in 0..400 {
            let point = [
                (step % 20) as f32 * 1.07 - 0.3,
                (step / 20) as f32 * 0.53 - 0.2,
            ];
            let slow = map.indices.as_chunks::<3>().0.iter().find_map(|corners| {
                let points = corners.map(|index| map.positions[index as usize]);
                point_in_triangle(point, points).then(|| map.vertex_units[corners[0] as usize])
            });
            assert_eq!(map.unit_at(point), slow, "punkt {point:?}");
        }
    }
}
