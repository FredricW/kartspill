//! Kamera for et flatt kart. Kartenheter er de samme som i geometrien,
//! skjermenheter er punkter med origo øverst til venstre i kartvisningen.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// Kartpunktet som ligger midt i visningen.
    pub center: [f32; 2],
    /// Skjermpunkter per kartenhet.
    pub scale: f32,
    /// Størrelsen på visningen i skjermpunkter.
    pub viewport: [f32; 2],
}

impl Camera {
    /// Et kamera som viser hele `bounds` (min, max) med litt luft rundt.
    pub fn fit(min: [f32; 2], max: [f32; 2], viewport: [f32; 2]) -> Self {
        let size = [
            (max[0] - min[0]).max(f32::EPSILON),
            (max[1] - min[1]).max(f32::EPSILON),
        ];
        let scale = (viewport[0] / size[0]).min(viewport[1] / size[1]) * 0.95;
        Self {
            center: [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0],
            scale,
            viewport,
        }
    }

    pub fn map_to_screen(&self, map: [f32; 2]) -> [f32; 2] {
        [
            (map[0] - self.center[0]) * self.scale + self.viewport[0] / 2.0,
            (map[1] - self.center[1]) * self.scale + self.viewport[1] / 2.0,
        ]
    }

    pub fn screen_to_map(&self, screen: [f32; 2]) -> [f32; 2] {
        [
            (screen[0] - self.viewport[0] / 2.0) / self.scale + self.center[0],
            (screen[1] - self.viewport[1] / 2.0) / self.scale + self.center[1],
        ]
    }

    /// Flytter kartet `delta` skjermpunkter, slik en finger drar det.
    pub fn pan(&mut self, delta: [f32; 2]) {
        self.center[0] -= delta[0] / self.scale;
        self.center[1] -= delta[1] / self.scale;
    }

    /// Zoomer med `factor` slik at kartpunktet under `anchor` blir liggende.
    pub fn zoom_about(&mut self, anchor: [f32; 2], factor: f32, min_scale: f32, max_scale: f32) {
        let before = self.screen_to_map(anchor);
        self.scale = (self.scale * factor).clamp(min_scale, max_scale);
        let after = self.screen_to_map(anchor);
        self.center[0] += before[0] - after[0];
        self.center[1] += before[1] - after[1];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f32; 2], b: [f32; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-2 && (a[1] - b[1]).abs() < 1e-2
    }

    #[test]
    fn screen_and_map_are_inverse() {
        let camera = Camera {
            center: [120.0, -40.0],
            scale: 0.37,
            viewport: [390.0, 844.0],
        };
        let map = [1234.5, -987.0];
        assert!(close(camera.screen_to_map(camera.map_to_screen(map)), map));
    }

    #[test]
    fn zoom_keeps_anchor_in_place() {
        let mut camera = Camera {
            center: [0.0, 0.0],
            scale: 1.0,
            viewport: [800.0, 600.0],
        };
        let anchor = [650.0, 120.0];
        let under = camera.screen_to_map(anchor);
        camera.zoom_about(anchor, 3.0, 0.01, 100.0);
        assert!(close(camera.map_to_screen(under), anchor));
    }

    #[test]
    fn pan_moves_content_with_the_finger() {
        let mut camera = Camera {
            center: [0.0, 0.0],
            scale: 2.0,
            viewport: [800.0, 600.0],
        };
        let before = camera.map_to_screen([10.0, 10.0]);
        camera.pan([30.0, -12.0]);
        let after = camera.map_to_screen([10.0, 10.0]);
        assert!(close(
            [after[0] - before[0], after[1] - before[1]],
            [30.0, -12.0]
        ));
    }

    #[test]
    fn fit_shows_the_whole_bounds() {
        let camera = Camera::fit([-100.0, -300.0], [100.0, 300.0], [400.0, 400.0]);
        let top_left = camera.map_to_screen([-100.0, -300.0]);
        let bottom_right = camera.map_to_screen([100.0, 300.0]);
        assert!(top_left[0] >= 0.0 && top_left[1] >= 0.0);
        assert!(bottom_right[0] <= 400.0 && bottom_right[1] <= 400.0);
    }
}
