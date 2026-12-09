//! Omrisset av en gruppe enheter: kanten rundt dem som sammenhengende ringer.
//!
//! Rendereren tegner streker som vandrer rundt ringene. Hvert punkt får vite
//! hvor langt rundt ringen det ligger, målt langs en forenklet ring. Målt
//! langs den virkelige kanten ville strekene stått tett i tett i en
//! fjordkyst og langt fra hverandre langs en rett grense.

use std::collections::HashMap;

use crate::map::LoadedArc;
use crate::pack::Side;

/// Hvor grovt ringene forenkles før avstanden rundt dem måles, som andel av
/// utstrekningen til hele omrisset.
const SMOOTH: f32 = 0.02;
/// Ringer som er kortere enn dette, målt mot den lengste, er ikke med. En
/// skjærgård har hundrevis av holmer, og streker rundt hver av dem blir
/// bare uro.
const MINOR: f32 = 0.08;
/// Hvor tett kanten ligger måles i et rutenett med så mange ruter langs den
/// lengste siden av omrisset.
const CELLS: f32 = 24.0;
/// Så mange ganger tettere enn en enslig, rett grense kan kanten ligge før
/// den tegnes tynnere.
const ROOM: f32 = 1.6;

/// Én sammenhengende kant rundt enhetene.
#[derive(Clone, Debug, PartialEq)]
pub struct Ring {
    pub points: Vec<[f32; 2]>,
    /// Hvor langt rundt ringen hvert punkt ligger, fra 0 til 1.
    pub turns: Vec<f32>,
    /// Hvor bredt kanten kan tegnes i hvert punkt: 1 der den går alene, og
    /// mot 0 der den ligger tett, som i en fjordkyst. Der ville en bred strek
    /// grodd igjen til en flekk.
    pub weight: Vec<f32>,
    /// Lengden av den forenklede ringen, i kartenheter.
    pub length: f32,
}

/// Ringene rundt enhetene `inside` velger: grensene der bare den ene siden er
/// med. Lukkede ringer går samme vei rundt, så strekene vandrer likt overalt.
/// De minste ringene er ikke med, se [`MINOR`].
pub fn rings(arcs: &[LoadedArc], inside: impl Fn(u32) -> bool) -> Vec<Ring> {
    let within = |side: Side| matches!(side, Side::Unit(unit) if inside(unit));
    let edge: Vec<&LoadedArc> = arcs
        .iter()
        .filter(|arc| arc.points.len() >= 2 && within(arc.sides[0]) != within(arc.sides[1]))
        .collect();

    // Buene møtes i endepunktene. Punktene der er like på biten, for de
    // kommer fra samme knutepunkt i topologien.
    let key = |point: [f32; 2]| [point[0].to_bits(), point[1].to_bits()];
    let mut ends: HashMap<[u32; 2], Vec<usize>> = HashMap::new();
    for (index, arc) in edge.iter().enumerate() {
        let (first, last) = (arc.points[0], arc.points[arc.points.len() - 1]);
        ends.entry(key(first)).or_default().push(index);
        if key(last) != key(first) {
            ends.entry(key(last)).or_default().push(index);
        }
    }

    let mut used = vec![false; edge.len()];
    let mut chains: Vec<Vec<[f32; 2]>> = Vec::new();
    for start in 0..edge.len() {
        if std::mem::replace(&mut used[start], true) {
            continue;
        }
        let mut points = edge[start].points.clone();
        // Først forlenges kjeden i enden, så i begynnelsen. En åpen kjede
        // kan ha begynt midt på.
        for _ in 0..2 {
            loop {
                let tail = points[points.len() - 1];
                if key(tail) == key(points[0]) {
                    break;
                }
                let next = ends
                    .get(&key(tail))
                    .and_then(|touching| touching.iter().find(|&&index| !used[index]));
                let Some(&next) = next else { break };
                used[next] = true;
                let arc = &edge[next].points;
                if key(arc[0]) == key(tail) {
                    points.extend(arc.iter().skip(1));
                } else {
                    points.extend(arc.iter().rev().skip(1));
                }
            }
            points.reverse();
        }
        chains.push(points);
    }

    let mut bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for point in chains.iter().flatten() {
        bounds = [
            bounds[0].min(point[0]),
            bounds[1].min(point[1]),
            bounds[2].max(point[0]),
            bounds[3].max(point[1]),
        ];
    }
    let tolerance = (bounds[2] - bounds[0]).max(bounds[3] - bounds[1]) * SMOOTH;

    let mut rings: Vec<Ring> = chains
        .into_iter()
        .filter_map(|mut points| {
            let closed = key(points[0]) == key(points[points.len() - 1]);
            if closed && area(&points) < 0.0 {
                points.reverse();
            }
            let (turns, length) = turns(&points, tolerance);
            (length > 0.0).then_some(Ring {
                weight: vec![1.0; points.len()],
                points,
                turns,
                length,
            })
        })
        .collect();
    let longest = rings.iter().map(|ring| ring.length).fold(0.0, f32::max);
    rings.retain(|ring| ring.length >= longest * MINOR);
    weigh(&mut rings, bounds);
    rings
}

/// Setter hvor bredt kanten kan tegnes i hvert punkt, etter hvor mye kant
/// som ligger rundt det. `bounds` rommer alle ringene.
fn weigh(rings: &mut [Ring], bounds: [f32; 4]) {
    let side = (bounds[2] - bounds[0]).max(bounds[3] - bounds[1]) / CELLS;
    if rings.is_empty() || side <= 0.0 {
        return;
    }
    let columns = ((bounds[2] - bounds[0]) / side) as usize + 1;
    let rows = ((bounds[3] - bounds[1]) / side) as usize + 1;
    let cell = |point: [f32; 2]| {
        let column = (((point[0] - bounds[0]) / side) as usize).min(columns - 1);
        let row = (((point[1] - bounds[1]) / side) as usize).min(rows - 1);
        row * columns + column
    };
    // Lengden av kanten i hver rute. Et langt linjestykke legges ut bit for
    // bit, så det ikke havner i én rute.
    let mut ink = vec![0.0f32; columns * rows];
    for ring in rings.iter() {
        for pair in ring.points.windows(2) {
            let length = distance(pair[0], pair[1]);
            let pieces = (length / (side / 2.0)).ceil().max(1.0);
            for piece in 0..pieces as usize {
                let t = (piece as f32 + 0.5) / pieces;
                let at = [
                    pair[0][0] + (pair[1][0] - pair[0][0]) * t,
                    pair[0][1] + (pair[1][1] - pair[0][1]) * t,
                ];
                ink[cell(at)] += length / pieces;
            }
        }
    }
    // Tettheten rundt hver rute, der 1 er en enslig, rett grense: den går
    // gjennom tre av de ni rutene rundt.
    let crowd: Vec<f32> = (0..columns * rows)
        .map(|index| {
            let (row, column) = (index / columns, index % columns);
            let mut around = 0.0;
            for near_row in row.saturating_sub(1)..=(row + 1).min(rows - 1) {
                for near_column in column.saturating_sub(1)..=(column + 1).min(columns - 1) {
                    around += ink[near_row * columns + near_column];
                }
            }
            around / (3.0 * side)
        })
        .collect();
    // Tettheten i et punkt glir mellom rutene rundt, så bredden ikke hopper.
    let crowd_at = |point: [f32; 2]| {
        let x = ((point[0] - bounds[0]) / side - 0.5).clamp(0.0, (columns - 1) as f32);
        let y = ((point[1] - bounds[1]) / side - 0.5).clamp(0.0, (rows - 1) as f32);
        let (column, row) = (x as usize, y as usize);
        let (right, below) = ((column + 1).min(columns - 1), (row + 1).min(rows - 1));
        let (tx, ty) = (x - column as f32, y - row as f32);
        let top = crowd[row * columns + column] * (1.0 - tx) + crowd[row * columns + right] * tx;
        let bottom =
            crowd[below * columns + column] * (1.0 - tx) + crowd[below * columns + right] * tx;
        top * (1.0 - ty) + bottom * ty
    };
    for ring in rings {
        for (weight, &point) in ring.weight.iter_mut().zip(&ring.points) {
            *weight = (ROOM / crowd_at(point).max(f32::MIN_POSITIVE)).min(1.0);
        }
    }
}

/// Arealet av en lukket ring, med fortegn etter hvilken vei den går.
fn area(points: &[[f32; 2]]) -> f64 {
    points
        .windows(2)
        .map(|pair| {
            let (a, b) = (pair[0].map(f64::from), pair[1].map(f64::from));
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        / 2.0
}

fn distance(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Hvor langt rundt hvert punkt ligger, fra 0 til 1, og lengden av den
/// forenklede ringen. Mellom to punkter som overlever forenklingen fordeles
/// avstanden etter hvor langt den virkelige kanten har gått.
fn turns(points: &[[f32; 2]], tolerance: f32) -> (Vec<f32>, f32) {
    let last = points.len() - 1;
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[last] = true;
    // En lukket ring deles først i punktet lengst fra begynnelsen.
    let far = (0..=last)
        .max_by(|&a, &b| distance(points[a], points[0]).total_cmp(&distance(points[b], points[0])))
        .unwrap_or(0);
    keep[far] = true;
    let mut spans = vec![(0, far), (far, last)];
    while let Some((from, to)) = spans.pop() {
        if to <= from + 1 {
            continue;
        }
        let (a, b) = (points[from], points[to]);
        let (along, chord) = ([b[0] - a[0], b[1] - a[1]], distance(a, b));
        // Avstanden fra et punkt til linjestykket mellom endene.
        let off = |point: [f32; 2]| {
            let from_a = [point[0] - a[0], point[1] - a[1]];
            if chord <= f32::EPSILON {
                return from_a[0].hypot(from_a[1]);
            }
            let t =
                ((from_a[0] * along[0] + from_a[1] * along[1]) / (chord * chord)).clamp(0.0, 1.0);
            (from_a[0] - along[0] * t).hypot(from_a[1] - along[1] * t)
        };
        let worst = (from + 1..to)
            .map(|index| (index, off(points[index])))
            .max_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((index, distance)) = worst
            && distance > tolerance
        {
            keep[index] = true;
            spans.push((from, index));
            spans.push((index, to));
        }
    }

    let mut turns = vec![0.0f32; points.len()];
    let mut total = 0.0f32;
    let mut from = 0;
    for to in 1..=last {
        if !keep[to] {
            continue;
        }
        let chord = distance(points[from], points[to]);
        let path: f32 = points[from..=to]
            .windows(2)
            .map(|pair| distance(pair[0], pair[1]))
            .sum();
        let mut walked = 0.0;
        for index in from + 1..=to {
            walked += distance(points[index - 1], points[index]);
            turns[index] = total + chord * walked / path.max(f32::MIN_POSITIVE);
        }
        total += chord;
        from = to;
    }
    if total > 0.0 {
        turns.iter_mut().for_each(|turn| *turn /= total);
    }
    (turns, total)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arc(points: &[[f32; 2]], sides: [Side; 2]) -> LoadedArc {
        LoadedArc {
            points: points.to_vec(),
            sides,
        }
    }

    /// To kvadrater side om side, A til venstre og B til høyre, med kanten
    /// rundt hvert av dem delt i buer slik en kartpakke har dem.
    fn squares() -> Vec<LoadedArc> {
        vec![
            arc(
                &[[10.0, 0.0], [0.0, 0.0], [0.0, 10.0], [10.0, 10.0]],
                [Side::Unit(0), Side::Sea],
            ),
            arc(&[[10.0, 0.0], [10.0, 10.0]], [Side::Unit(0), Side::Unit(1)]),
            arc(
                &[[10.0, 10.0], [20.0, 10.0], [20.0, 0.0], [10.0, 0.0]],
                [Side::Context, Side::Unit(1)],
            ),
        ]
    }

    #[test]
    fn the_arcs_around_a_unit_are_joined_into_one_ring() {
        let rings = rings(&squares(), |unit| unit == 0);
        assert_eq!(rings.len(), 1);
        let ring = &rings[0];
        assert_eq!(ring.points.len(), 5);
        assert_eq!(ring.points[0], ring.points[4]);
        assert_eq!(ring.length, 40.0);
        assert_eq!(ring.turns, [0.0, 0.25, 0.5, 0.75, 1.0]);
        assert_eq!(ring.weight, [1.0; 5]);
    }

    #[test]
    fn a_border_between_two_chosen_units_is_not_part_of_the_outline() {
        let rings = rings(&squares(), |_| true);
        assert_eq!(rings.len(), 1);
        assert_eq!(rings[0].length, 60.0);
        assert!(!rings[0].points.contains(&[10.0, 5.0]));
        assert!(super::rings(&squares(), |_| false).is_empty());
    }

    #[test]
    fn every_ring_runs_the_same_way_around() {
        let left = &rings(&squares(), |unit| unit == 0)[0];
        let right = &rings(&squares(), |unit| unit == 1)[0];
        assert!(area(&left.points) > 0.0);
        assert!(area(&right.points) > 0.0);
    }

    #[test]
    fn a_winding_stretch_is_measured_along_the_simplified_ring() {
        // Et kvadrat på 100 med små hakk langs den ene siden. Hakkene er for
        // små til å overleve forenklingen.
        let mut points = vec![[0.0, 0.0]];
        for step in 1..100 {
            points.push([step as f32, if step % 2 == 1 { 0.5 } else { 0.0 }]);
        }
        points.extend([[100.0, 0.0], [100.0, 100.0], [0.0, 100.0], [0.0, 0.0]]);
        let rings = rings(&[arc(&points, [Side::Unit(0), Side::Sea])], |_| true);
        let ring = &rings[0];
        assert!((ring.length - 400.0).abs() < 0.01);
        // Halvveis langs den hakkete siden er en åttedel av veien rundt,
        // uansett hvilken vei ringen går.
        let middle = ring
            .points
            .iter()
            .position(|&point| point == [50.0, 0.0])
            .unwrap();
        let turn = ring.turns[middle];
        assert!((turn - 0.125).abs() < 0.001 || (turn - 0.875).abs() < 0.001);
        assert!(ring.turns.windows(2).all(|pair| pair[0] <= pair[1]));
    }

    #[test]
    fn a_crowded_stretch_is_drawn_thinner() {
        // Et kvadrat på 100 der den ene siden er en fjordkyst: dype, trange
        // kiler tett i tett.
        let mut points = vec![[0.0, 0.0]];
        for step in 1..50 {
            points.push([step as f32 * 2.0, if step % 2 == 1 { 12.0 } else { 0.0 }]);
        }
        points.extend([[100.0, 0.0], [100.0, 100.0], [0.0, 100.0], [0.0, 0.0]]);
        let rings = rings(&[arc(&points, [Side::Unit(0), Side::Sea])], |_| true);
        let ring = &rings[0];
        let weight =
            |point: [f32; 2]| ring.weight[ring.points.iter().position(|&at| at == point).unwrap()];
        assert!(weight([48.0, 0.0]) < 0.5);
        assert_eq!(weight([100.0, 100.0]), 1.0);
        assert_eq!(weight([0.0, 100.0]), 1.0);
    }

    #[test]
    fn the_smallest_rings_are_left_out() {
        let square = |x: f32, side: f32| {
            arc(
                &[
                    [x, 0.0],
                    [x + side, 0.0],
                    [x + side, side],
                    [x, side],
                    [x, 0.0],
                ],
                [Side::Unit(0), Side::Sea],
            )
        };
        // Et fastland, en stor øy og en holme.
        let arcs = [square(0.0, 100.0), square(200.0, 30.0), square(300.0, 1.0)];
        let rings = rings(&arcs, |_| true);
        let lengths: Vec<f32> = rings.iter().map(|ring| ring.length).collect();
        assert_eq!(lengths, [400.0, 120.0]);
    }

    #[test]
    fn a_border_that_does_not_close_is_kept_as_it_is() {
        let arcs = [arc(
            &[[10.0, 0.0], [10.0, 10.0]],
            [Side::Unit(0), Side::Unit(1)],
        )];
        let rings = rings(&arcs, |unit| unit == 0);
        assert_eq!(rings.len(), 1);
        assert_eq!(rings[0].turns, [0.0, 1.0]);
        assert_eq!(rings[0].length, 10.0);
    }
}
