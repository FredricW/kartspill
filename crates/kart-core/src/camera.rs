//! Kamera for kartet. Kartenheter er de samme som i geometrien,
//! skjermenheter er punkter med origo øverst til venstre i kartvisningen.
//!
//! Kartet kan krumme svakt bort fra midten av visningen, som om det lå på
//! en klode sett rett ovenfra: avstanden `r` fra midten blir `R·sin(r/R)`.
//! Skyggeren i `kart-render` regner det samme for hvert hjørne.

/// Den minste radien kloden kan ha på skjermen, målt i halve diagonaler av
/// visningen. Slik ligger hele visningen alltid på forsiden av kloden.
const TIGHTEST: f32 = 1.25;
/// Vinkelen fra midten, i radianer, der krumningen slutter og kartet
/// fortsetter rett ut. Uten den ville det som ligger bak kloden, brettet seg
/// inn i visningen igjen. Skyggeren har det samme tallet.
pub const LIMIT: f32 = 1.2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// Kartpunktet som ligger midt i visningen.
    pub center: [f32; 2],
    /// Skjermpunkter per kartenhet.
    pub scale: f32,
    /// Størrelsen på visningen i skjermpunkter.
    pub viewport: [f32; 2],
    /// Krumningen til kloden kartet ligger på: én delt på radien i
    /// kartenheter. 0 gir et flatt kart.
    pub curve: f32,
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
            curve: 0.0,
        }
    }

    /// Legger kartet på en klode med radius `radius` skjermpunkter ved denne
    /// målestokken. Kloden følger kartet når det zoomes, så krumningen blir
    /// borte innover og tydeligere utover.
    pub fn on_globe(mut self, radius: f32) -> Self {
        self.curve = self.scale / radius.max(f32::EPSILON);
        self
    }

    /// Krumningen som brukes, i kartenheter. Den er aldri krappere enn at
    /// hele visningen får plass på forsiden av kloden.
    pub fn curvature(&self) -> f32 {
        let reach = (self.viewport[0] / 2.0).hypot(self.viewport[1] / 2.0);
        self.curve.max(0.0).min(self.scale / (TIGHTEST * reach))
    }

    pub fn map_to_screen(&self, map: [f32; 2]) -> [f32; 2] {
        let offset = [map[0] - self.center[0], map[1] - self.center[1]];
        let scale = self.scale * bulge(offset[0].hypot(offset[1]) * self.curvature());
        [
            offset[0] * scale + self.viewport[0] / 2.0,
            offset[1] * scale + self.viewport[1] / 2.0,
        ]
    }

    pub fn screen_to_map(&self, screen: [f32; 2]) -> [f32; 2] {
        let offset = [
            (screen[0] - self.viewport[0] / 2.0) / self.scale,
            (screen[1] - self.viewport[1] / 2.0) / self.scale,
        ];
        let flat = flatten(offset[0].hypot(offset[1]) * self.curvature());
        [
            offset[0] * flat + self.center[0],
            offset[1] * flat + self.center[1],
        ]
    }

    /// Flytter kartet `delta` skjermpunkter, slik en finger drar det. Med
    /// krumning stemmer det midt i visningen, og kartet går litt saktere
    /// ute ved kanten.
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

/// Hvor mye et sted trekkes inn mot midten når det ligger `angle` radianer
/// unna på kloden.
fn bulge(angle: f32) -> f32 {
    if angle < 1e-3 {
        1.0
    } else if angle <= LIMIT {
        angle.sin() / angle
    } else {
        (LIMIT.sin() + (angle - LIMIT) * LIMIT.cos()) / angle
    }
}

/// Det motsatte av [`bulge`]: `sine` er avstanden på skjermen delt på
/// radien, og svaret er hvor mye lenger unna stedet ligger på kartet.
fn flatten(sine: f32) -> f32 {
    if sine < 1e-3 {
        1.0
    } else if sine <= LIMIT.sin() {
        sine.asin() / sine
    } else {
        (LIMIT + (sine - LIMIT.sin()) / LIMIT.cos()) / sine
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
            curve: 0.0,
        };
        let map = [1234.5, -987.0];
        assert!(close(camera.screen_to_map(camera.map_to_screen(map)), map));
    }

    #[test]
    fn a_curved_camera_is_still_inverse_and_pulls_the_edges_in() {
        let flat = Camera {
            center: [120.0, -40.0],
            scale: 0.37,
            viewport: [390.0, 844.0],
            curve: 0.0,
        };
        let curved = flat.on_globe(800.0);
        // Midten ligger stille, og resten kommer nærmere den.
        assert!(close(curved.map_to_screen(flat.center), [195.0, 422.0]));
        for map in [[1234.5, -987.0], [-300.0, 900.0], [120.0, 1000.0]] {
            let (bent, straight) = (curved.map_to_screen(map), flat.map_to_screen(map));
            let from_middle = |at: [f32; 2]| (at[0] - 195.0).hypot(at[1] - 422.0);
            assert!(from_middle(bent) < from_middle(straight));
            assert!(close(curved.screen_to_map(bent), map));
        }
        // Alle hjørnene i visningen har et sted på kartet, også med en
        // klode som er mindre enn visningen.
        let tight = flat.on_globe(100.0);
        for corner in [[0.0, 0.0], [390.0, 844.0]] {
            assert!(close(
                tight.map_to_screen(tight.screen_to_map(corner)),
                corner
            ));
        }
    }

    #[test]
    fn nothing_behind_the_globe_folds_back_into_view() {
        let camera = Camera {
            center: [0.0, 0.0],
            scale: 1.0,
            viewport: [400.0, 400.0],
            curve: 0.0,
        }
        .on_globe(400.0);
        let mut last = 200.0;
        for step in 1..200 {
            let map = [step as f32 * 50.0, 0.0];
            let at = camera.map_to_screen(map)[0];
            assert!(at > last, "{step}");
            assert!((camera.screen_to_map([at, 200.0])[0] - map[0]).abs() < 0.5);
            last = at;
        }
    }

    #[test]
    fn zoom_keeps_anchor_in_place() {
        let mut camera = Camera {
            center: [0.0, 0.0],
            scale: 1.0,
            viewport: [800.0, 600.0],
            curve: 0.0,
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
            curve: 0.0,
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
