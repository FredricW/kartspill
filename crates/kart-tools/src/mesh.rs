//! Rydder i trekantene earcut gir.
//!
//! Earcut lager gjerne lange, smale trekanter, og trekanter uten flate der
//! tre punkter ligger på linje. På et flatt kart synes de ikke. Kartet tegnes
//! på en klode, og der bøyes en lang trekant til den vrenges og legger seg
//! over naboene. Halvgjennomsiktige flater blir da malt to ganger, og det
//! synes som rette streker tvers over kartet.
//!
//! Her byttes diagonalen i to nabotrekanter til ingen trekant er uten flate
//! og vinklene er så store de kan bli (Delaunay). Punktene og omrisset
//! røres ikke.

use std::collections::HashMap;

/// Så mye må de to vinklene mot en diagonal overstige en halv omdreining før
/// den byttes. Marginen hindrer at avrunding bytter samme diagonal fram og
/// tilbake.
const MARGIN: f64 = 1e-9;

/// Bytter diagonaler i `triangles`, tre indekser i `points` per trekant, til
/// ingen diagonal kan byttes til en bedre. Svaret er hvor mange trekanter som
/// fortsatt er uten flate eller ligger feil vei. De står der flaten berører
/// eller krysser seg selv, og der er det ingen diagonal å bytte.
pub fn refine(points: &[[f32; 2]], triangles: &mut [usize]) -> usize {
    let at = |index: usize| [points[index][0] as f64, points[index][1] as f64];
    // Dobbelt flate med fortegn. Punktene ligger på et rutenett, så
    // forskjellene er små heltall ganger ruten, og fortegnet blir riktig.
    let area = |a: usize, b: usize, c: usize| {
        let (a, b, c) = (at(a), at(b), at(c));
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    // Vinkelen i hjørnet `c` mellom kantene til `a` og `b`.
    let angle = |a: usize, b: usize, c: usize| {
        let (a, b, c) = (at(a), at(b), at(c));
        let (u, v) = ([a[0] - c[0], a[1] - c[1]], [b[0] - c[0], b[1] - c[1]]);
        (u[0] * v[1] - u[1] * v[0])
            .abs()
            .atan2(u[0] * v[0] + u[1] * v[1])
    };

    let (corners, _) = triangles.as_chunks_mut::<3>();
    // Earcut gir alle trekantene samme omløpsretning.
    let total: f64 = corners.iter().map(|t| area(t[0], t[1], t[2])).sum();
    let sign = if total < 0.0 { -1.0 } else { 1.0 };

    // Hver kant med retning, og trekanten og hjørnet den begynner i. En kant
    // som står to ganger hører til en flate som berører seg selv. Den får
    // stå.
    const SHARED: usize = usize::MAX;
    let mut edges: HashMap<(usize, usize), (usize, usize)> = HashMap::new();
    for (triangle, t) in corners.iter().enumerate() {
        for corner in 0..3 {
            let edge = (t[corner], t[(corner + 1) % 3]);
            if edges.insert(edge, (triangle, corner)).is_some() {
                edges.insert(edge, (SHARED, 0));
            }
        }
    }

    let mut queue: Vec<(usize, usize)> = edges.keys().copied().collect();
    // Rekkefølgen i en HashMap skifter fra kjøring til kjøring. Filene skal
    // bli like hver gang.
    queue.sort_unstable();
    // Delaunay stopper av seg selv. Taket er der i tilfelle avrunding lurer
    // den.
    let mut left = corners.len() * 64 + 1024;
    while let Some((u, v)) = queue.pop() {
        if left == 0 {
            break;
        }
        let (Some(&(first, corner)), Some(&(second, other))) =
            (edges.get(&(u, v)), edges.get(&(v, u)))
        else {
            continue;
        };
        if first == SHARED || second == SHARED || first == second {
            continue;
        }
        // Trekantene er (u, v, r) og (v, u, s). Den nye diagonalen går
        // mellom r og s.
        let r = corners[first][(corner + 2) % 3];
        let s = corners[second][(other + 2) % 3];
        if r == s || edges.contains_key(&(r, s)) || edges.contains_key(&(s, r)) {
            continue;
        }
        // De nye trekantene må ha flate og ligge rett vei. Da er firkanten
        // konveks, og de dekker det samme som de gamle.
        if area(u, s, r) * sign <= 0.0 || area(s, v, r) * sign <= 0.0 {
            continue;
        }
        let (one, two) = (area(u, v, r) * sign, area(v, u, s) * sign);
        // En trekant som ligger feil vei kommer av en flate som krysser seg
        // selv. Den dekker ikke det samme som et bytte ville gitt, og får
        // stå.
        if one < 0.0 || two < 0.0 {
            continue;
        }
        let flat = one == 0.0 || two == 0.0;
        if !flat && angle(u, v, r) + angle(u, v, s) <= std::f64::consts::PI + MARGIN {
            continue;
        }
        left -= 1;
        corners[first] = [u, s, r];
        corners[second] = [s, v, r];
        edges.remove(&(u, v));
        edges.remove(&(v, u));
        for (triangle, t) in [(first, corners[first]), (second, corners[second])] {
            for corner in 0..3 {
                let edge = (t[corner], t[(corner + 1) % 3]);
                if edges.get(&edge).is_none_or(|&(owner, _)| owner != SHARED) {
                    edges.insert(edge, (triangle, corner));
                }
            }
        }
        queue.extend([(u, s), (s, v), (v, r), (r, u)]);
    }
    corners
        .iter()
        .filter(|t| area(t[0], t[1], t[2]) * sign <= 0.0)
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn areas(points: &[[f32; 2]], triangles: &[usize]) -> Vec<f32> {
        triangles
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|index| points[index]);
                ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])) / 2.0
            })
            .collect()
    }

    #[test]
    fn a_triangle_without_area_is_flipped_away() {
        // Punkt 1 ligger midt på kanten mellom 0 og 2.
        let points = [
            [0.0, 0.0],
            [10.0, 0.0],
            [20.0, 0.0],
            [10.0, 8.0],
            [10.0, -8.0],
        ];
        let mut triangles = vec![0, 2, 3, 0, 1, 2, 0, 4, 1, 1, 4, 2];
        let before: f32 = areas(&points, &triangles).iter().sum();
        refine(&points, &mut triangles);
        let after = areas(&points, &triangles);
        assert!(after.iter().all(|&area| area > 0.0), "{after:?}");
        assert_eq!(after.iter().sum::<f32>(), before);
    }

    #[test]
    fn a_long_diagonal_is_swapped_for_the_short_one() {
        let points = [[0.0, 0.0], [100.0, 1.0], [200.0, 0.0], [100.0, -1.0]];
        let mut triangles = vec![0, 2, 1, 0, 3, 2];
        refine(&points, &mut triangles);
        let (corners, _) = triangles.as_chunks::<3>();
        assert!(corners.iter().all(|t| t.contains(&1) && t.contains(&3)));
        assert!(areas(&points, &triangles).iter().all(|&area| area > 0.0));
    }

    #[test]
    fn a_reversed_triangle_is_left_alone() {
        // Den andre trekanten ligger feil vei, inni den første.
        let points = [[0.0, 0.0], [20.0, 0.0], [10.0, 20.0], [10.0, 5.0]];
        let mut triangles = vec![0, 1, 2, 1, 0, 3];
        assert_eq!(refine(&points, &mut triangles), 1);
        assert_eq!(triangles, [0, 1, 2, 1, 0, 3]);
    }

    #[test]
    fn a_dent_keeps_its_diagonal() {
        // Firkanten er ikke konveks, så den andre diagonalen ligger utenfor.
        let points = [[0.0, 0.0], [10.0, 4.0], [20.0, 0.0], [10.0, 20.0]];
        let mut triangles = vec![0, 1, 3, 1, 2, 3];
        refine(&points, &mut triangles);
        assert_eq!(triangles, [0, 1, 3, 1, 2, 3]);
    }
}
