//! Små geometrifunksjoner som deles av kjernen og verktøyene.

/// Om `point` ligger i trekanten, kanten medregnet.
pub fn point_in_triangle(point: [f32; 2], triangle: [[f32; 2]; 3]) -> bool {
    let edge = |a: [f32; 2], b: [f32; 2]| {
        (point[0] - a[0]) * (b[1] - a[1]) - (point[1] - a[1]) * (b[0] - a[0])
    };
    let [a, b, c] = triangle;
    let (d0, d1, d2) = (edge(a, b), edge(b, c), edge(c, a));
    (d0 >= 0.0 && d1 >= 0.0 && d2 >= 0.0) || (d0 <= 0.0 && d1 <= 0.0 && d2 <= 0.0)
}

/// Avstanden fra `point` til linjestykket mellom `a` og `b`.
pub fn segment_distance(point: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let along = [b[0] - a[0], b[1] - a[1]];
    let to = [point[0] - a[0], point[1] - a[1]];
    let length = along[0] * along[0] + along[1] * along[1];
    let t = if length > 0.0 {
        ((to[0] * along[0] + to[1] * along[1]) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (to[0] - t * along[0]).hypot(to[1] - t * along[1])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_points_inside_either_winding() {
        let triangle = [[0.0, 0.0], [10.0, 0.0], [0.0, 10.0]];
        let reversed = [triangle[2], triangle[1], triangle[0]];
        assert!(point_in_triangle([2.0, 2.0], triangle));
        assert!(point_in_triangle([2.0, 2.0], reversed));
        assert!(!point_in_triangle([8.0, 8.0], triangle));
    }

    #[test]
    fn the_distance_to_a_segment_stops_at_its_ends() {
        let (a, b) = ([0.0, 0.0], [10.0, 0.0]);
        assert_eq!(segment_distance([4.0, 3.0], a, b), 3.0);
        assert_eq!(segment_distance([13.0, 4.0], a, b), 5.0);
        assert_eq!(segment_distance([-3.0, -4.0], a, b), 5.0);
        // Et stykke uten lengde er et punkt.
        assert_eq!(segment_distance([3.0, 4.0], a, a), 5.0);
    }
}
