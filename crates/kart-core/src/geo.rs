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
}
