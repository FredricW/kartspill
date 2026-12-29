//! Kamera for kartet. Kartenheter er de samme som i geometrien,
//! skjermenheter er punkter med origo øverst til venstre i kartvisningen.
//!
//! Kartet kan krumme svakt bort fra midten av visningen, som om det lå på
//! en klode sett rett ovenfra: avstanden `r` fra midten blir `R·sin(r/R)`.
//! Skyggeren i `kart-render` regner det samme for hvert hjørne.
//!
//! I 3D lener kartet seg bakover jo nærmere spilleren går, se [`Lean`]. Da
//! ses kloden på skrå fra et øye et stykke over den, og skyggeren regner det
//! samme her også. Stedene i dette kameraet ligger ved havflaten.
//! [`crate::heights::Raised`] legger til høyden bakken har.

/// Den minste radien kloden kan ha på skjermen, målt i halve diagonaler av
/// visningen. Slik ligger hele visningen alltid på forsiden av kloden.
const TIGHTEST: f32 = 1.25;
/// Vinkelen fra midten, i radianer, der krumningen slutter og kartet
/// fortsetter rett ut. Uten den ville det som ligger bak kloden, brettet seg
/// inn i visningen igjen. Skyggeren har det samme tallet.
pub const LIMIT: f32 = 1.2;

/// Hvor langt kartet lener seg bakover på det meste, i radianer.
pub const STEEPEST: f32 = 0.78;
/// Avstanden fra øyet til midten av kartet når det har lent seg helt, i høyder
/// av visningen.
const EYE: f32 = 2.0;
/// Det som ligger nærmere øyet enn dette, tegnes ikke. 1 er avstanden til
/// midten av kartet. Skyggeren har det samme tallet.
const NEAR: f32 = 0.05;
/// Så mange ganger høyere enn i virkeligheten er fjellene når visningen er
/// [`LIFT_SPAN`] kartenheter på den korteste siden. Et større utsnitt trenger
/// høyere fjell for at de skal synes, og et mindre trenger lavere.
const LIFT: f32 = 3.0;
const LIFT_SPAN: f32 = 120_000.0;
const LIFT_GROWTH: f32 = 0.75;
/// Størrelsen på rutene i det hevede kartet, i skjermpunkter.
pub const GRID_CELL: f32 = 2.5;

/// Hvordan kartet lener seg bakover når spilleren går nærmere. Langt unna ses
/// det rett ovenfra, for et helt land på skrå er vanskelig å lese.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lean {
    /// Målestokken der kartet begynner å lene seg, og der det har lent seg
    /// helt.
    pub start: f32,
    pub full: f32,
    /// Hvor mye av dette som gjelder, fra 0 til 1. Slik går kartet mykt
    /// mellom 2D og 3D.
    pub raised: f32,
}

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
    /// Satt når kartet ses i 3D.
    pub lean: Option<Lean>,
}

/// Den myke overgangen fra 0 til 1.
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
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
            lean: None,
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
        let curve = self.curve.max(0.0).min(self.scale / (TIGHTEST * reach));
        // Kloden rettes ut mens kartet lener seg. Ellers ville horisonten
        // kommet inn i visningen, med alt som er bak den skjult.
        curve * (1.0 - self.leaning())
    }

    /// Hvor mye av [`Lean`] som gjelder ved denne målestokken, fra 0 til 1.
    fn leaning(&self) -> f32 {
        self.lean.map_or(0.0, |lean| {
            let zoomed = (self.scale / lean.start).ln() / (lean.full / lean.start).ln();
            smooth(zoomed) * lean.raised.clamp(0.0, 1.0)
        })
    }

    /// Vinkelen kartet lener seg bakover, i radianer. 0 er rett ovenfra.
    pub fn tilt(&self) -> f32 {
        STEEPEST * self.leaning()
    }

    /// Avstanden fra øyet til midten av kartet, i skjermpunkter. Rett ovenfra
    /// er øyet uendelig langt unna, så det kommer nærmere mens kartet lener
    /// seg. Ellers ville kanten av kartet hoppet når det begynte.
    pub fn eye(&self) -> f32 {
        EYE * self.viewport[1] / self.leaning().sqrt().max(1e-3)
    }

    /// Hvor mange skjermpunkter en meter over havet heves.
    pub fn lift(&self) -> f32 {
        let span = self.viewport[0].min(self.viewport[1]) / self.scale;
        LIFT * (span / LIFT_SPAN).powf(LIFT_GROWTH) * self.scale * self.leaning()
    }

    /// Størrelsen på rutene i det hevede kartet, i kartenheter.
    pub fn grid_cell(&self) -> f32 {
        GRID_CELL / self.scale
    }

    /// Radien til kloden i skjermpunkter. En flat klode er veldig stor.
    fn radius(&self) -> f32 {
        self.scale / self.curvature().max(self.scale * 1e-7)
    }

    /// Hvor et sted ses på skjermen når det er hevet `altitude` skjermpunkter
    /// over havflaten. Et sted bak horisonten havner utenfor den, og lenger ut
    /// jo lenger unna det er. Ellers ville det brettet seg inn i visningen.
    pub fn lifted(&self, map: [f32; 2], altitude: f32) -> [f32; 2] {
        let offset = [0, 1].map(|axis| (map[axis] - self.center[axis]) * self.scale);
        let away = offset[0].hypot(offset[1]);
        let toward = if away > 0.0 {
            offset.map(|part| part / away)
        } else {
            [0.0; 2]
        };
        let (at, seen) = self.on_globe_at(toward, away, altitude);
        if seen {
            return at;
        }
        const HALVINGS: usize = 16;
        let (mut near, mut far) = (0.0, away);
        for _ in 0..HALVINGS {
            let middle = (near + far) / 2.0;
            if self.on_globe_at(toward, middle, altitude).1 {
                near = middle;
            } else {
                far = middle;
            }
        }
        let (edge, _) = self.on_globe_at(toward, near, altitude);
        [0, 1].map(|axis| edge[axis] + toward[axis] * (away - near))
    }

    /// Hvor stedet `away` skjermpunkter fra midten i retningen `toward` ses på
    /// skjermen, og om det er på siden av kloden som vender mot øyet.
    fn on_globe_at(&self, toward: [f32; 2], away: f32, altitude: f32) -> ([f32; 2], bool) {
        let (sin, cos) = self.tilt().sin_cos();
        let radius = self.radius();
        let eye = self.eye();
        let angle = (away / radius).min(LIMIT);
        // Enhetsvektoren opp fra kloden: x mot høyre, y nedover på kartet og
        // z mot den som ser rett ovenfra.
        let (out, up) = angle.sin_cos();
        let [x, y] = toward.map(|part| part * (radius + altitude) * out);
        // `1 - up` regnet slik at det ikke mister presisjon på en stor klode.
        let z = altitude * up - 2.0 * (angle / 2.0).sin().powi(2) * radius;
        let depth = 1.0 - (y * sin + z * cos) / eye;
        let facing =
            -x * toward[0] * out + (eye * sin - y) * toward[1] * out + (eye * cos - z) * up;
        let seen = facing > 0.0 && away <= LIMIT * radius;
        let depth = depth.max(NEAR);
        let at = [
            self.viewport[0] / 2.0 + x / depth,
            self.viewport[1] / 2.0 + (y * cos - z * sin) / depth,
        ];
        (at, seen)
    }

    /// Stedet som ses i et skjermpunkt når alt land er hevet `altitude`
    /// skjermpunkter over havflaten. Over horisonten er det stedet på
    /// horisonten.
    pub fn at_altitude(&self, screen: [f32; 2], altitude: f32) -> [f32; 2] {
        let (sin, cos) = self.tilt().sin_cos();
        let (radius, distance) = (self.radius(), self.eye());
        let at = [
            screen[0] - self.viewport[0] / 2.0,
            screen[1] - self.viewport[1] / 2.0,
        ];
        // Strålen fra øyet gjennom skjermpunktet, og der den treffer en klode
        // som er `altitude` større. Aksene er som i `lifted`.
        let eye = [0.0, distance * sin, distance * cos];
        let ray = [at[0], at[1] * cos - eye[1], -at[1] * sin - eye[2]];
        let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let a = dot(ray, ray);
        let b = dot(eye, ray) + radius * ray[2];
        let c = dot(eye, eye) + 2.0 * radius * eye[2] - altitude * (2.0 * radius + altitude);
        let inside = b * b - a * c;
        let along = if inside >= 0.0 && b < 0.0 {
            c / (inside.sqrt() - b)
        } else {
            (-b / a).max(0.0)
        };
        let hit = [0, 1].map(|axis| eye[axis] + ray[axis] * along);
        let up = eye[2] + ray[2] * along + radius;
        // Vinkelen fra midten av kloden til stedet, og så langt det er langs
        // flaten.
        let out = hit[0].hypot(hit[1]);
        let flat = if out > 0.0 {
            out.atan2(up) * radius / out
        } else {
            1.0
        };
        [0, 1].map(|axis| self.center[axis] + hit[axis] * flat / self.scale)
    }

    pub fn map_to_screen(&self, map: [f32; 2]) -> [f32; 2] {
        if self.tilt() > 0.0 {
            return self.lifted(map, 0.0);
        }
        let offset = [map[0] - self.center[0], map[1] - self.center[1]];
        let scale = self.scale * bulge(offset[0].hypot(offset[1]) * self.curvature());
        [
            offset[0] * scale + self.viewport[0] / 2.0,
            offset[1] * scale + self.viewport[1] / 2.0,
        ]
    }

    pub fn screen_to_map(&self, screen: [f32; 2]) -> [f32; 2] {
        if self.tilt() > 0.0 {
            return self.at_altitude(screen, 0.0);
        }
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
        // Et kart som lener seg, er forkortet oppover på skjermen.
        self.center[1] -= delta[1] / (self.scale * self.tilt().cos());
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
            lean: None,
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
            lean: None,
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
    fn a_leaning_camera_is_inverse_and_leans_more_up_close() {
        // Kloden følger målestokken, som i spillet.
        let camera = |scale: f32| Camera {
            center: [120.0, -40.0],
            scale,
            viewport: [390.0, 844.0],
            curve: 0.4 / 790.0,
            lean: Some(Lean {
                start: 0.5,
                full: 4.0,
                raised: 1.0,
            }),
        };
        // Langt unna er kartet det samme som uten.
        let far = camera(0.4);
        assert_eq!(far.tilt(), 0.0);
        let above = Camera { lean: None, ..far };
        assert_eq!(
            far.map_to_screen([300.0, 0.0]),
            above.map_to_screen([300.0, 0.0])
        );
        assert!(camera(1.0).tilt() < camera(2.0).tilt());
        assert_eq!(camera(9.0).tilt(), STEEPEST);
        // Overgangen er myk: like over grensen er kartet nesten likt.
        let (just, flat) = (
            camera(0.51),
            Camera {
                lean: None,
                ..camera(0.51)
            },
        );
        let (a, b) = (
            just.map_to_screen([400.0, 300.0]),
            flat.map_to_screen([400.0, 300.0]),
        );
        assert!((a[0] - b[0]).hypot(a[1] - b[1]) < 1.5, "{a:?} {b:?}");
        for scale in [0.8, 2.0, 30.0] {
            let camera = camera(scale);
            for screen in [[195.0, 422.0], [10.0, 20.0], [380.0, 830.0], [200.0, 100.0]] {
                for altitude in [0.0, 15.0] {
                    let map = camera.at_altitude(screen, altitude);
                    let back = camera.lifted(map, altitude);
                    let off = (back[0] - screen[0]).hypot(back[1] - screen[1]);
                    assert!(off < 0.2, "{scale} {screen:?} ble {back:?}");
                }
            }
            // Midten ligger stille, og det som er langt unna er mindre.
            assert!(close(camera.map_to_screen(camera.center), [195.0, 422.0]));
            let gap =
                |y: f32| camera.screen_to_map([200.0, y])[0] - camera.screen_to_map([190.0, y])[0];
            assert!(gap(50.0) > gap(800.0));
        }
    }

    #[test]
    fn nothing_behind_a_leaning_globe_folds_back_into_view() {
        let camera = Camera {
            center: [0.0, 0.0],
            scale: 1.0,
            viewport: [390.0, 844.0],
            curve: 1.0 / 900.0,
            lean: Some(Lean {
                start: 0.5,
                full: 3.5,
                raised: 1.0,
            }),
        };
        // Rett bakover, på skrå og ut til siden.
        for toward in [[0.0, -1.0], [0.6, -0.8], [1.0, 0.0]] {
            let mut last = 0.0;
            for step in 1..200 {
                let map = toward.map(|part| part * step as f32 * 40.0);
                let at = camera.map_to_screen(map);
                let out = (at[0] - 195.0).hypot(at[1] - 422.0);
                assert!(out > last, "{map:?} ble {at:?}");
                last = out;
            }
        }
    }

    #[test]
    fn the_horizon_never_comes_into_view() {
        for viewport in [[390.0, 844.0], [844.0, 390.0], [1400.0, 900.0]] {
            let half = f32::hypot(viewport[0] / 2.0, viewport[1] / 2.0);
            for step in 0..60 {
                let scale = 0.45 * 1.08f32.powi(step);
                let camera = Camera {
                    center: [0.0, 0.0],
                    scale,
                    viewport,
                    // Kloden er som i spillet når kartet begynner å lene seg.
                    curve: 0.45 / (1.7 * half),
                    lean: Some(Lean {
                        start: 0.5,
                        full: 3.5,
                        raised: 1.0,
                    }),
                };
                // Et punkt over horisonten ville ikke kommet tilbake dit.
                for corner in [[0.0, 0.0], [viewport[0], 0.0], [viewport[0] / 2.0, 0.0]] {
                    let back = camera.map_to_screen(camera.screen_to_map(corner));
                    let off = (back[0] - corner[0]).hypot(back[1] - corner[1]);
                    assert!(off < 0.5, "{viewport:?} {scale} {corner:?} ble {back:?}");
                }
            }
        }
    }

    #[test]
    fn a_pinch_keeps_its_place_while_the_map_leans() {
        let mut camera = Camera {
            center: [0.0, 0.0],
            scale: 1.0,
            viewport: [390.0, 844.0],
            curve: 0.0,
            lean: Some(Lean {
                start: 0.5,
                full: 4.0,
                raised: 1.0,
            }),
        }
        .on_globe(20_000.0);
        let anchor = [300.0, 250.0];
        let under = camera.screen_to_map(anchor);
        camera.zoom_about(anchor, 1.8, 0.01, 100.0);
        let at = camera.map_to_screen(under);
        assert!((at[0] - anchor[0]).hypot(at[1] - anchor[1]) < 0.5, "{at:?}");
        // Og en finger som drar midt på, har kartet med seg.
        let under = camera.screen_to_map([195.0, 422.0]);
        camera.pan([10.0, 20.0]);
        let at = camera.map_to_screen(under);
        assert!((at[0] - 205.0).hypot(at[1] - 442.0) < 1.0, "{at:?}");
    }

    #[test]
    fn nothing_behind_the_globe_folds_back_into_view() {
        let camera = Camera {
            center: [0.0, 0.0],
            scale: 1.0,
            viewport: [400.0, 400.0],
            curve: 0.0,
            lean: None,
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
            lean: None,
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
            lean: None,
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
