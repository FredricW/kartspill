//! Fordeler noen få farger på flater slik at naboer får ulik farge.

/// Gir hver node en farge i `0..colors`. `edges` er par av naboer.
///
/// Noden med flest ulike nabofarger farges først (DSATUR). Det holder med
/// fire farger på vanlige kart. Går det ikke opp, får noden den fargen færrest
/// naboer har. Blant like gode farger velges den som er minst brukt, så alle
/// fargene kommer med.
pub fn color_graph(
    count: usize,
    edges: impl IntoIterator<Item = (u32, u32)>,
    colors: u8,
) -> Vec<u8> {
    let colors = colors.max(1) as usize;
    let mut neighbors: Vec<Vec<u32>> = vec![Vec::new(); count];
    for (a, b) in edges {
        if a != b && (a as usize) < count && (b as usize) < count {
            neighbors[a as usize].push(b);
            neighbors[b as usize].push(a);
        }
    }
    for list in &mut neighbors {
        list.sort_unstable();
        list.dedup();
    }

    let mut assigned: Vec<Option<u8>> = vec![None; count];
    let mut total = vec![0usize; colors];
    let used_by_neighbors = |assigned: &[Option<u8>], node: usize| {
        let mut used = vec![0usize; colors];
        for &neighbor in &neighbors[node] {
            if let Some(color) = assigned[neighbor as usize] {
                used[color as usize] += 1;
            }
        }
        used
    };
    for _ in 0..count {
        let next = (0..count)
            .filter(|&node| assigned[node].is_none())
            .max_by_key(|&node| {
                let saturation = used_by_neighbors(&assigned, node)
                    .iter()
                    .filter(|&&uses| uses > 0)
                    .count();
                (saturation, neighbors[node].len(), std::cmp::Reverse(node))
            });
        let Some(node) = next else { break };
        let used = used_by_neighbors(&assigned, node);
        let color = (0..colors)
            .min_by_key(|&color| (used[color], total[color]))
            .unwrap_or(0);
        total[color] += 1;
        assigned[node] = Some(color as u8);
    }
    assigned
        .into_iter()
        .map(|color| color.unwrap_or(0))
        .collect()
}

/// Parene av flater som ligger nær hverandre: rektanglene rundt dem,
/// `[min_x, min_y, max_x, max_y]`, er nærmere enn `reach`.
///
/// Øyer deler ingen grense, så et kart med bare øyer har ingen naboer. Da er
/// det disse parene som skal ha ulik farge. Et rektangel uten utstrekning er
/// en flate som ikke finnes på kartet, og den har ingen naboer.
pub fn near(bounds: &[[f32; 4]], reach: f32) -> Vec<(u32, u32)> {
    let exists = |b: &[f32; 4]| b[0] <= b[2] && b[1] <= b[3];
    let mut pairs = Vec::new();
    for (a, first) in bounds.iter().enumerate() {
        for (b, second) in bounds.iter().enumerate().skip(a + 1) {
            let apart = first[0] - second[2] > reach
                || second[0] - first[2] > reach
                || first[1] - second[3] > reach
                || second[1] - first[3] > reach;
            if exists(first) && exists(second) && !apart {
                pairs.push((a as u32, b as u32));
            }
        }
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conflicts(colors: &[u8], edges: &[(u32, u32)]) -> usize {
        edges
            .iter()
            .filter(|(a, b)| colors[*a as usize] == colors[*b as usize])
            .count()
    }

    #[test]
    fn neighbors_get_different_colors() {
        // Et hjul: ett nav med fem naboer i ring. Trenger fire farger.
        let mut edges: Vec<(u32, u32)> = (1..=5).map(|rim| (0, rim)).collect();
        edges.extend((1..=5).map(|rim| (rim, rim % 5 + 1)));
        let colors = color_graph(6, edges.iter().copied(), 4);
        assert_eq!(conflicts(&colors, &edges), 0);
        assert!(colors.iter().all(|&color| color < 4));
    }

    #[test]
    fn too_few_colors_still_gives_an_answer() {
        let edges = [(0, 1), (1, 2), (0, 2)];
        let colors = color_graph(3, edges, 2);
        assert_eq!(colors.len(), 3);
        assert_eq!(conflicts(&colors, &edges), 1);
    }

    #[test]
    fn islands_close_to_each_other_are_neighbors() {
        let missing = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        let bounds = [
            [0.0, 0.0, 10.0, 10.0],
            // To enheter bortenfor den første, og langt fra den tredje.
            [12.0, 0.0, 20.0, 10.0],
            [50.0, 50.0, 60.0, 60.0],
            missing,
        ];
        assert_eq!(near(&bounds, 3.0), vec![(0, 1)]);
        assert_eq!(near(&bounds, 1.0), vec![]);
    }

    #[test]
    fn ignores_loops_and_unknown_nodes() {
        // Uten gyldige kanter er det ingen naboer, og fargene spres.
        assert_eq!(color_graph(2, [(0, 0), (1, 9)], 4), vec![0, 1]);
    }
}
