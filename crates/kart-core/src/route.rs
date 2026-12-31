//! Ruter i veinettet til et kart: korteste kjøretid mellom to steder.

use crate::geo::segment_distance;
use crate::pack::{MapGeometry, RoadCategory, RoadKind, decode_points};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

pub struct RoadNetwork {
    points: Vec<[f32; 2]>,
    links: Vec<Link>,
    nodes: Vec<[f32; 2]>,
    /// Lenkene som møtes i hvert kryss.
    adjacency: Vec<Vec<u32>>,
}

struct Link {
    /// Første punkt i [`RoadNetwork::points`] og antall punkter.
    start: usize,
    count: usize,
    ends: [u32; 2],
    meters: f32,
    /// Kjøretid i tusendels minutter, så køen kan sortere på heltall.
    cost: u32,
    road: Road,
    kind: RoadKind,
}

/// En vei slik skiltene navngir den, som E6 eller riksvei 7.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Road {
    pub category: RoadCategory,
    pub number: u16,
}

impl core::fmt::Display for Road {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let prefix = match self.category {
            RoadCategory::European => "E",
            RoadCategory::National => "Rv",
            RoadCategory::County => "Fv",
        };
        write!(f, "{prefix}{}", self.number)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    /// Veien fra start til mål, i kartenheter.
    pub points: Vec<[f32; 2]>,
    pub meters: f32,
    pub minutes: f32,
    /// Veiene ruten følger, i rekkefølge, med lengden på hver.
    pub roads: Vec<(Road, f32)>,
    pub ferries: u32,
    /// Om ruten begynner og slutter på en adresse. En adresse er ikke et sted
    /// på kartet, så den må vises med en egen nål.
    pub addressed: [bool; 2],
}

/// Fart i km/t. Tallene er grove, men de får ruten til å velge hovedveier
/// slik en bilist ville gjort.
fn speed(category: RoadCategory, kind: RoadKind) -> f32 {
    match (kind, category) {
        (RoadKind::Ferry, _) => 25.0,
        (RoadKind::Motorway, _) => 100.0,
        (RoadKind::Road, RoadCategory::European) => 80.0,
        (RoadKind::Road, RoadCategory::National) => 75.0,
        (RoadKind::Road, RoadCategory::County) => 60.0,
    }
}

/// Ventetid i minutter før en ferje går.
const FERRY_WAIT: f32 = 15.0;

impl RoadNetwork {
    pub fn from_map(geometry: &MapGeometry) -> Option<Self> {
        let roads = geometry.roads.as_ref()?;
        let points = decode_points(&roads.vertices, geometry.unit);
        let mut node_of: HashMap<[i32; 2], u32> = HashMap::new();
        let mut nodes = Vec::new();
        let mut adjacency: Vec<Vec<u32>> = Vec::new();
        let mut links = Vec::with_capacity(roads.links.len());
        let mut start = 0usize;
        for link in &roads.links {
            let count = link.vertex_count as usize;
            let line = points.get(start..start + count)?;
            if count < 2 {
                start += count;
                continue;
            }
            let mut ends = [0u32; 2];
            for (end, point) in ends.iter_mut().zip([line[0], line[count - 1]]) {
                let key = [point[0].round() as i32, point[1].round() as i32];
                *end = *node_of.entry(key).or_insert_with(|| {
                    nodes.push(point);
                    adjacency.push(Vec::new());
                    nodes.len() as u32 - 1
                });
                adjacency[*end as usize].push(links.len() as u32);
            }
            let meters: f32 = line.windows(2).map(|pair| distance(pair[0], pair[1])).sum();
            let mut minutes = meters / 1000.0 / speed(link.category, link.kind) * 60.0;
            if link.kind == RoadKind::Ferry {
                minutes += FERRY_WAIT;
            }
            links.push(Link {
                start,
                count,
                ends,
                meters,
                cost: (minutes * 1000.0) as u32,
                road: Road {
                    category: link.category,
                    number: link.number,
                },
                kind: link.kind,
            });
            start += count;
        }
        Some(Self {
            points,
            links,
            nodes,
            adjacency,
        })
    }

    fn nearest_node(&self, point: [f32; 2]) -> Option<u32> {
        (0..self.nodes.len() as u32).min_by(|&a, &b| {
            distance(self.nodes[a as usize], point)
                .total_cmp(&distance(self.nodes[b as usize], point))
        })
    }

    /// Raskeste vei mellom kryssene nærmest `from` og `to`.
    pub fn route(&self, from: [f32; 2], to: [f32; 2]) -> Option<Route> {
        let (source, target) = (self.nearest_node(from)?, self.nearest_node(to)?);
        let mut best = vec![u32::MAX; self.nodes.len()];
        // Lenken vi kom til hvert kryss med.
        let mut came_by = vec![u32::MAX; self.nodes.len()];
        let mut queue = BinaryHeap::new();
        best[source as usize] = 0;
        queue.push(Reverse((0u32, source)));
        while let Some(Reverse((cost, node))) = queue.pop() {
            if node == target {
                break;
            }
            if cost > best[node as usize] {
                continue;
            }
            for &index in &self.adjacency[node as usize] {
                let link = &self.links[index as usize];
                let next = if link.ends[0] == node {
                    link.ends[1]
                } else {
                    link.ends[0]
                };
                let total = cost.saturating_add(link.cost);
                if total < best[next as usize] {
                    best[next as usize] = total;
                    came_by[next as usize] = index;
                    queue.push(Reverse((total, next)));
                }
            }
        }
        if best[target as usize] == u32::MAX {
            return None;
        }

        // Gå bakover fra målet og snu til slutt.
        let mut steps = Vec::new();
        let mut node = target;
        while node != source {
            let index = came_by[node as usize];
            let link = &self.links[index as usize];
            let forward = link.ends[1] == node;
            steps.push((index, forward));
            node = if forward { link.ends[0] } else { link.ends[1] };
        }
        steps.reverse();

        let mut route = Route {
            points: vec![self.nodes[source as usize]],
            meters: 0.0,
            minutes: best[target as usize] as f32 / 1000.0,
            roads: Vec::new(),
            ferries: 0,
            addressed: [false; 2],
        };
        let mut on_ferry = false;
        for (index, forward) in steps {
            let link = &self.links[index as usize];
            let line = &self.points[link.start..link.start + link.count];
            if forward {
                route.points.extend(line.iter().skip(1));
            } else {
                route.points.extend(line.iter().rev().skip(1));
            }
            route.meters += link.meters;
            match route.roads.last_mut() {
                Some((road, meters)) if *road == link.road => *meters += link.meters,
                _ => route.roads.push((link.road, link.meters)),
            }
            let ferry = link.kind == RoadKind::Ferry;
            if ferry && !on_ferry {
                route.ferries += 1;
            }
            on_ferry = ferry;
        }
        Some(route)
    }
}

impl Route {
    /// Veiene ruten følger i minst `min_meters`, uten gjentakelser på rad.
    pub fn main_roads(&self, min_meters: f32) -> Vec<Road> {
        let mut roads: Vec<Road> = Vec::new();
        for &(road, meters) in &self.roads {
            if meters >= min_meters && roads.last() != Some(&road) {
                roads.push(road);
            }
        }
        roads
    }

    /// Punkter langs ruten med omtrent `step` kartenheter mellom.
    pub fn samples(&self, step: f32) -> Vec<[f32; 2]> {
        let mut samples = Vec::new();
        let mut until_next = 0.0f32;
        for pair in self.points.windows(2) {
            let length = distance(pair[0], pair[1]);
            let mut at = until_next;
            while at < length {
                let t = at / length;
                samples.push([
                    pair[0][0] + (pair[1][0] - pair[0][0]) * t,
                    pair[0][1] + (pair[1][1] - pair[0][1]) * t,
                ]);
                at += step;
            }
            until_next = at - length;
        }
        samples.extend(self.points.last());
        samples
    }

    /// Avstanden fra `point` til ruten, og hvor langt ut i ruten det nærmeste
    /// punktet ligger.
    pub fn nearest(&self, point: [f32; 2]) -> (f32, f32) {
        let mut best = (f32::MAX, 0.0);
        let mut along = 0.0f32;
        for pair in self.points.windows(2) {
            let [a, b] = [pair[0], pair[1]];
            let length = distance(a, b);
            let t = if length > 0.0 {
                (((point[0] - a[0]) * (b[0] - a[0]) + (point[1] - a[1]) * (b[1] - a[1]))
                    / (length * length))
                    .clamp(0.0, 1.0)
            } else {
                0.0
            };
            let closest = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            let away = distance(point, closest);
            if away < best.0 {
                best = (away, along + length * t);
            }
            along += length;
        }
        best
    }
}

/// Streken uten punktene den klarer seg uten: ingen av dem ligger lenger enn
/// `tolerance` fra den nye (Douglas og Peucker). Endene blir alltid med.
pub fn simplify(points: &[[f32; 2]], tolerance: f32) -> Vec<[f32; 2]> {
    let mut kept = vec![false; points.len()];
    let mut spans = vec![(0, points.len().saturating_sub(1))];
    while let Some((from, to)) = spans.pop() {
        for end in [from, to] {
            if let Some(kept) = kept.get_mut(end) {
                *kept = true;
            }
        }
        let farthest = (from + 1..to)
            .map(|index| {
                let away = segment_distance(points[index], points[from], points[to]);
                (away, index)
            })
            .max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((away, index)) = farthest
            && away > tolerance
        {
            spans.extend([(from, index), (index, to)]);
        }
    }
    let points = points.iter().zip(kept);
    points
        .filter(|(_, kept)| *kept)
        .map(|(at, _)| *at)
        .collect()
}

fn distance(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::{RoadLink, Roads, encode_points};

    /// Et kvadrat med sider på 10 km. Tre sider er europavei, og den fjerde,
    /// den rette veien fra A til D, er fylkesvei eller ferje.
    ///
    /// ```text
    /// B ─── C
    /// │     │
    /// A ─x─ D
    /// ```
    fn network(shortcut: RoadKind) -> RoadNetwork {
        let (a, b, c, d) = (
            [0.0, 0.0],
            [0.0, 10_000.0],
            [10_000.0, 10_000.0],
            [10_000.0, 0.0],
        );
        let lines = [[a, b], [b, c], [c, d], [a, d]];
        let link = |category, number, kind| RoadLink {
            vertex_count: 2,
            category,
            number,
            kind,
        };
        let geometry = MapGeometry {
            id: "test".into(),
            projection: crate::projection::Projection::Utm { zone: 33 },
            unit: 1.0,
            bounds: [0.0, 0.0, 10_000.0, 10_000.0],
            lods: vec![],
            anchors: vec![],
            roads: Some(Roads {
                vertices: encode_points(&lines.concat(), 1.0),
                links: vec![
                    link(RoadCategory::European, 6, RoadKind::Road),
                    link(RoadCategory::European, 6, RoadKind::Road),
                    link(RoadCategory::European, 18, RoadKind::Road),
                    link(RoadCategory::County, 40, shortcut),
                ],
            }),
            lines: vec![],
        };
        RoadNetwork::from_map(&geometry).unwrap()
    }

    #[test]
    fn the_direct_road_wins_when_it_is_fastest() {
        let route = network(RoadKind::Road)
            .route([100.0, -50.0], [9_900.0, 80.0])
            .unwrap();
        assert_eq!(route.points, vec![[0.0, 0.0], [10_000.0, 0.0]]);
        assert_eq!(route.meters, 10_000.0);
        assert_eq!(route.main_roads(1000.0).len(), 1);
        assert_eq!(route.main_roads(1000.0)[0].to_string(), "Fv40");
        assert_eq!(route.ferries, 0);
    }

    #[test]
    fn a_slow_ferry_sends_the_route_around() {
        // Ferjen bruker 24 minutter og et kvarters venting. Veien rundt er
        // 30 km i 80 km/t, altså 22,5 minutter.
        let route = network(RoadKind::Ferry)
            .route([0.0, 0.0], [10_000.0, 0.0])
            .unwrap();
        assert_eq!(route.meters, 30_000.0);
        assert_eq!(route.points.len(), 4);
        let roads: Vec<String> = route
            .main_roads(1000.0)
            .iter()
            .map(Road::to_string)
            .collect();
        assert_eq!(roads, ["E6", "E18"]);
    }

    #[test]
    fn samples_and_nearest_follow_the_line() {
        let route = network(RoadKind::Road)
            .route([0.0, 0.0], [10_000.0, 0.0])
            .unwrap();
        let samples = route.samples(2_500.0);
        assert_eq!(samples.len(), 5);
        assert_eq!(samples[1], [2_500.0, 0.0]);
        let (away, along) = route.nearest([4_000.0, 300.0]);
        assert_eq!((away, along), (300.0, 4_000.0));
    }

    #[test]
    fn a_simplified_line_keeps_its_ends_and_its_bends() {
        let line = [
            [0.0, 0.0],
            [50.0, 3.0],
            [100.0, 0.0],
            [100.0, 80.0],
            [101.0, 100.0],
        ];
        assert_eq!(
            simplify(&line, 10.0),
            [[0.0, 0.0], [100.0, 0.0], [101.0, 100.0]]
        );
        // En runde som ender der den begynte, blir ikke borte.
        let round = [[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 0.0]];
        assert_eq!(simplify(&round, 10.0), round);
        assert!(simplify(&[], 10.0).is_empty());
        assert_eq!(simplify(&line[..1], 10.0), line[..1]);
    }
}
