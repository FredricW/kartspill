//! Kartprojeksjonene pakkene er laget i, så appen kan gå mellom et sted på
//! kartet og lengde- og breddegraden. Kartenheter er meter i projeksjonen,
//! med y nedover, altså motsatt av nord.

use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

/// Store halvakse i meter. GRS80 og WGS84 har den samme.
const A: f64 = 6_378_137.0;
const GRS80_FLATTENING: f64 = 1.0 / 298.257_222_101;
const WGS84_FLATTENING: f64 = 1.0 / 298.257_223_563;
/// Radien i meter til kula avstander måles på.
const MEAN_RADIUS: f64 = 6_371_008.8;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Projection {
    /// UTM på den nordlige halvkulen, på GRS80.
    Utm { zone: u8 },
    /// Lamberts flatetro asimutalprojeksjon på WGS84, med sentrum i
    /// `lat` og `lon` i grader.
    Laea { lat: f64, lon: f64 },
    /// Equal Earth på WGS84: hele verden på ett flatetro kart, med
    /// lengdegraden `lon` i grader midt på. Kartet er klippet 180 grader
    /// fra den.
    EqualEarth { lon: f64 },
}

impl Projection {
    /// Lengdegraden midt i projeksjonen, i grader.
    pub fn central_meridian(&self) -> f64 {
        match *self {
            Self::Utm { zone } => zone as f64 * 6.0 - 183.0,
            Self::Laea { lon, .. } | Self::EqualEarth { lon } => lon,
        }
    }

    /// Stedet på kartet for en lengde- og breddegrad i grader.
    pub fn to_map(&self, lon: f64, lat: f64) -> [f32; 2] {
        let east = (lon - self.central_meridian()).to_radians();
        let [x, y] = match *self {
            Self::Utm { .. } => Mercator::new().forward(east, lat.to_radians()),
            Self::Laea { lat: center, .. } => Laea::new(center).forward(east, lat.to_radians()),
            Self::EqualEarth { .. } => EqualEarth::new().forward(east, lat.to_radians()),
        };
        [x as f32, -y as f32]
    }

    /// Lengde- og breddegraden i grader for et sted på kartet.
    pub fn to_geo(&self, point: [f32; 2]) -> [f64; 2] {
        let (x, y) = (point[0] as f64, -point[1] as f64);
        let [east, lat] = match *self {
            Self::Utm { .. } => Mercator::new().inverse(x, y),
            Self::Laea { lat: center, .. } => Laea::new(center).inverse(x, y),
            Self::EqualEarth { .. } => EqualEarth::new().inverse(x, y),
        };
        [
            self.central_meridian() + east.to_degrees(),
            lat.to_degrees(),
        ]
    }

    /// Avstanden i meter mellom to steder på kartet, langs storsirkelen på
    /// en kule. Kartet strekker avstander ulikt fra sted til sted, så den
    /// måles på kloden og ikke i kartenheter.
    pub fn distance(&self, a: [f32; 2], b: [f32; 2]) -> f64 {
        let [lon_a, lat_a] = self.to_geo(a).map(f64::to_radians);
        let [lon_b, lat_b] = self.to_geo(b).map(f64::to_radians);
        let half = ((lat_b - lat_a) / 2.0).sin().powi(2)
            + lat_a.cos() * lat_b.cos() * ((lon_b - lon_a) / 2.0).sin().powi(2);
        2.0 * MEAN_RADIUS * half.sqrt().min(1.0).asin()
    }
}

/// Transversal Mercator slik UTM bruker den, med Krügers rekker i den tredje
/// flattrykningen. De holder godt langt utenfor sonen, som trengs når hele
/// Norge ligger i sone 33.
struct Mercator {
    n: f64,
    /// Målestokken ganget med radien til meridianbuen.
    radius: f64,
    alpha: [f64; 3],
    beta: [f64; 3],
    delta: [f64; 3],
}

const UTM_SCALE: f64 = 0.9996;
const UTM_FALSE_EASTING: f64 = 500_000.0;

impl Mercator {
    fn new() -> Self {
        let n = GRS80_FLATTENING / (2.0 - GRS80_FLATTENING);
        let (n2, n3) = (n * n, n * n * n);
        Self {
            n,
            radius: UTM_SCALE * A / (1.0 + n) * (1.0 + n2 / 4.0 + n2 * n2 / 64.0),
            alpha: [
                n / 2.0 - 2.0 * n2 / 3.0 + 5.0 * n3 / 16.0,
                13.0 * n2 / 48.0 - 3.0 * n3 / 5.0,
                61.0 * n3 / 240.0,
            ],
            beta: [
                n / 2.0 - 2.0 * n2 / 3.0 + 37.0 * n3 / 96.0,
                n2 / 48.0 + n3 / 15.0,
                17.0 * n3 / 480.0,
            ],
            delta: [
                2.0 * n - 2.0 * n2 / 3.0 - 2.0 * n3,
                7.0 * n2 / 3.0 - 8.0 * n3 / 5.0,
                56.0 * n3 / 15.0,
            ],
        }
    }

    /// `east` er lengdegraden fra sentralmeridianen. Alt er i radianer.
    fn forward(&self, east: f64, lat: f64) -> [f64; 2] {
        let k = 2.0 * self.n.sqrt() / (1.0 + self.n);
        let t = (lat.sin().atanh() - k * (k * lat.sin()).atanh()).sinh();
        let xi = t.atan2(east.cos());
        let eta = (east.sin() / (1.0 + t * t).sqrt()).atanh();
        let (mut x, mut y) = (eta, xi);
        for (j, alpha) in self.alpha.iter().enumerate() {
            let twice = 2.0 * (j + 1) as f64;
            x += alpha * (twice * xi).cos() * (twice * eta).sinh();
            y += alpha * (twice * xi).sin() * (twice * eta).cosh();
        }
        [UTM_FALSE_EASTING + self.radius * x, self.radius * y]
    }

    fn inverse(&self, x: f64, y: f64) -> [f64; 2] {
        let (xi, eta) = (y / self.radius, (x - UTM_FALSE_EASTING) / self.radius);
        let (mut xi_sphere, mut eta_sphere) = (xi, eta);
        for (j, beta) in self.beta.iter().enumerate() {
            let twice = 2.0 * (j + 1) as f64;
            xi_sphere -= beta * (twice * xi).sin() * (twice * eta).cosh();
            eta_sphere -= beta * (twice * xi).cos() * (twice * eta).sinh();
        }
        let conformal = (xi_sphere.sin() / eta_sphere.cosh()).asin();
        let mut lat = conformal;
        for (j, delta) in self.delta.iter().enumerate() {
            lat += delta * (2.0 * (j + 1) as f64 * conformal).sin();
        }
        [eta_sphere.sinh().atan2(xi_sphere.cos()), lat]
    }
}

/// Lamberts flatetro asimutalprojeksjon på ellipsoiden, etter Snyder.
struct Laea {
    e: f64,
    /// q ved polen.
    q_pole: f64,
    /// Radien til kula med samme areal som ellipsoiden.
    radius: f64,
    /// Sinus og cosinus til den flatetro breddegraden i sentrum.
    center: (f64, f64),
    d: f64,
}

impl Laea {
    fn new(center_lat: f64) -> Self {
        let e = (WGS84_FLATTENING * (2.0 - WGS84_FLATTENING)).sqrt();
        let lat = center_lat.to_radians();
        let q_pole = q(e, 1.0);
        let radius = A * (q_pole / 2.0).sqrt();
        let sin_center = q(e, lat.sin()) / q_pole;
        let cos_center = (1.0 - sin_center * sin_center).sqrt();
        let m = lat.cos() / (1.0 - e * e * lat.sin() * lat.sin()).sqrt();
        Self {
            e,
            q_pole,
            radius,
            center: (sin_center, cos_center),
            d: A * m / (radius * cos_center),
        }
    }

    fn forward(&self, east: f64, lat: f64) -> [f64; 2] {
        let sin = q(self.e, lat.sin()) / self.q_pole;
        let cos = (1.0 - sin * sin).max(0.0).sqrt();
        let (sin_center, cos_center) = self.center;
        // Null i punktet rett overfor sentrum. Der har projeksjonen ingen verdi.
        let facing = (1.0 + sin_center * sin + cos_center * cos * east.cos()).max(1e-12);
        let b = self.radius * (2.0 / facing).sqrt();
        [
            b * self.d * cos * east.sin(),
            b / self.d * (cos_center * sin - sin_center * cos * east.cos()),
        ]
    }

    fn inverse(&self, x: f64, y: f64) -> [f64; 2] {
        let (sin_center, cos_center) = self.center;
        let (x, y) = (x / self.d, y * self.d);
        let rho = x.hypot(y);
        if rho < 1e-9 {
            return [0.0, geodetic(self.e, sin_center.asin())];
        }
        let c = 2.0 * (rho / (2.0 * self.radius)).min(1.0).asin();
        let authalic = (c.cos() * sin_center + y * c.sin() * cos_center / rho).asin();
        let east = (x * c.sin()).atan2(rho * cos_center * c.cos() - y * sin_center * c.sin());
        [east, geodetic(self.e, authalic)]
    }
}

/// Equal Earth på ellipsoiden, etter Šavrič, Patterson og Jenny (2018).
/// Kartet er en bue med flate poler, og polene er streker og ikke punkter.
struct EqualEarth {
    e: f64,
    /// q ved polen.
    q_pole: f64,
    /// Radien til kula med samme areal som ellipsoiden.
    radius: f64,
}

/// Koeffisientene i polynomet som gir avstanden fra ekvator.
const EQUAL_EARTH: [f64; 4] = [1.340_264, -0.081_106, 0.000_893, 0.003_796];
/// Den største verdien hjelpevinkelen kan ha. Den når den ved polene.
const EQUAL_EARTH_POLE: f64 = std::f64::consts::FRAC_PI_3;

impl EqualEarth {
    fn new() -> Self {
        let e = (WGS84_FLATTENING * (2.0 - WGS84_FLATTENING)).sqrt();
        let q_pole = q(e, 1.0);
        Self {
            e,
            q_pole,
            radius: A * (q_pole / 2.0).sqrt(),
        }
    }

    /// Avstanden fra ekvator for hjelpevinkelen, og hvor fort den vokser.
    fn north(angle: f64) -> (f64, f64) {
        let [a1, a2, a3, a4] = EQUAL_EARTH;
        let square = angle * angle;
        let sixth = square * square * square;
        (
            angle * (a1 + a2 * square + sixth * (a3 + a4 * square)),
            a1 + 3.0 * a2 * square + sixth * (7.0 * a3 + 9.0 * a4 * square),
        )
    }

    /// `east` er lengdegraden fra midten av kartet. Alt er i radianer.
    fn forward(&self, east: f64, lat: f64) -> [f64; 2] {
        // Lengdegrader på den andre siden av klippet hører til motsatt kant.
        // Selve klippet er begge kantene, og blir stående der det er.
        let east = if east.abs() > PI + 1e-9 {
            (east + PI).rem_euclid(2.0 * PI) - PI
        } else {
            east
        };
        let sin = (q(self.e, lat.sin()) / self.q_pole).clamp(-1.0, 1.0);
        let angle = (3f64.sqrt() / 2.0 * sin).asin();
        let (north, slope) = Self::north(angle);
        [
            self.radius * 2.0 * 3f64.sqrt() * east * angle.cos() / (3.0 * slope),
            self.radius * north,
        ]
    }

    /// Et sted utenfor kartet gir det nærmeste stedet på kanten.
    fn inverse(&self, x: f64, y: f64) -> [f64; 2] {
        let pole = Self::north(EQUAL_EARTH_POLE).0;
        let north = (y / self.radius).clamp(-pole, pole);
        // Newtons metode. Avstanden fra ekvator er nesten rett i vinkelen,
        // så noen få runder holder.
        let mut angle = north / EQUAL_EARTH[0];
        for _ in 0..12 {
            let (value, slope) = Self::north(angle);
            let step = (value - north) / slope;
            angle -= step;
            if step.abs() < 1e-12 {
                break;
            }
        }
        let angle = angle.clamp(-EQUAL_EARTH_POLE, EQUAL_EARTH_POLE);
        let slope = Self::north(angle).1;
        let east = 3.0 * (x / self.radius) * slope / (2.0 * 3f64.sqrt() * angle.cos());
        let authalic = (2.0 * angle.sin() / 3f64.sqrt()).clamp(-1.0, 1.0).asin();
        [east.clamp(-PI, PI), geodetic(self.e, authalic)]
    }
}

/// Breddegraden for en flatetro breddegrad.
fn geodetic(e: f64, authalic: f64) -> f64 {
    let e2 = e * e;
    let (e4, e6) = (e2 * e2, e2 * e2 * e2);
    authalic
        + (e2 / 3.0 + 31.0 * e4 / 180.0 + 517.0 * e6 / 5040.0) * (2.0 * authalic).sin()
        + (23.0 * e4 / 360.0 + 251.0 * e6 / 3780.0) * (4.0 * authalic).sin()
        + (761.0 * e6 / 45360.0) * (6.0 * authalic).sin()
}

/// Snyders q for sinus til en breddegrad: arealet fra ekvator, skalert.
fn q(e: f64, sin: f64) -> f64 {
    (1.0 - e * e)
        * (sin / (1.0 - e * e * sin * sin)
            - (1.0 / (2.0 * e)) * ((1.0 - e * sin) / (1.0 + e * sin)).ln())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lengdegrad, breddegrad, øst og nord. Fasiten er regnet ut med PROJ.
    type Case = (f64, f64, f64, f64);

    fn check(projection: Projection, cases: &[Case]) {
        for &(lon, lat, east, north) in cases {
            let [x, y] = projection.to_map(lon, lat);
            // f32 har en halv meter mellom tallene så langt fra origo.
            assert!(
                (x as f64 - east).abs() < 1.0 && (-y as f64 - north).abs() < 1.0,
                "{lon}, {lat} ga {x}, {y}"
            );
            let [back_lon, back_lat] = projection.to_geo([east as f32, -north as f32]);
            assert!(
                (back_lon - lon).abs() < 1e-4 && (back_lat - lat).abs() < 1e-4,
                "{east}, {north} ga {back_lon}, {back_lat}"
            );
        }
    }

    #[test]
    fn utm_matches_proj_across_norway() {
        check(
            Projection::Utm { zone: 33 },
            &[
                (15.0, 60.0, 500_000.0, 6_651_411.190),
                (10.75, 59.91, 262_409.732, 6_649_017.749),
                (31.0, 70.4, 1_092_958.895, 7_889_102.228),
                (4.6, 58.0, -113_242.517, 6_476_112.824),
            ],
        );
    }

    #[test]
    fn distances_are_measured_on_the_globe() {
        // Oslo og Bergen ligger 305 km fra hverandre, uansett projeksjon.
        for projection in [
            Projection::Utm { zone: 33 },
            Projection::Laea {
                lat: 53.0,
                lon: 14.0,
            },
            Projection::EqualEarth { lon: 11.0 },
        ] {
            let oslo = projection.to_map(10.75, 59.91);
            let bergen = projection.to_map(5.32, 60.39);
            let meters = projection.distance(oslo, bergen);
            assert!((meters - 305_000.0).abs() < 2_000.0, "{meters}");
            assert!(projection.distance(oslo, oslo) < 1.0);
        }
    }

    #[test]
    fn equal_earth_matches_proj_across_the_world() {
        check(
            Projection::EqualEarth { lon: 0.0 },
            &[
                (0.0, 0.0, 0.0, 0.0),
                (10.75, 59.91, 777_396.694, 6_916_284.168),
                (-150.0, -45.0, -12_327_062.291, -5_466_867.760),
                (179.0, 80.0, 10_585_770.167, 8_205_603.096),
                (-70.0, -89.0, -3_974_824.951, -8_391_009.942),
                (100.0, 23.5, 9_201_111.357, 2_976_483.337),
            ],
        );
        // Med 11 grader øst midt på ligger klippet i Beringstredet, og det
        // som er vest for det havner på høyre kant.
        let shifted = Projection::EqualEarth { lon: 11.0 };
        check(
            shifted,
            &[
                (10.75, 59.91, -18_078.993, 6_916_284.168),
                (-150.0, -45.0, -13_231_046.859, -5_466_867.760),
                (170.0, -60.0, 11_487_954.093, -6_924_035.138),
            ],
        );
        let [x, y] = shifted.to_map(-170.0, 10.0);
        assert!((x as f64 - 17_024_658.540).abs() < 2.0 && (-y as f64 - 1_281_605.510).abs() < 1.0);
        // Klippet selv er både venstre og høyre kant. En strek langs en
        // breddegrad går fra den ene til den andre uten å hoppe tilbake.
        let (left, right) = (shifted.to_map(-169.0, 40.0), shifted.to_map(191.0, 40.0));
        assert!(left[0] < -1.3e7 && right[0] > 1.3e7, "{left:?} {right:?}");
    }

    #[test]
    fn a_spot_outside_the_world_is_moved_to_its_edge() {
        let projection = Projection::EqualEarth { lon: 11.0 };
        // Hjørnene av skjermen ligger utenfor kartet når hele verden vises.
        for point in [[-2.0e7, -1.0e7], [2.0e7, 1.0e7], [0.0, -9.5e6]] {
            let [lon, lat] = projection.to_geo(point);
            assert!((-169.0..=191.0).contains(&lon), "{lon}");
            assert!((-90.0..=90.0).contains(&lat), "{lat}");
        }
    }

    #[test]
    fn laea_matches_proj_far_from_the_center() {
        check(
            Projection::Laea {
                lat: 53.0,
                lon: 14.0,
            },
            &[
                (14.0, 53.0, 0.0, 0.0),
                (10.75, 59.91, -182_121.863, 773_119.456),
                (-24.0, 65.0, -1_697_099.521, 1_818_363.507),
                (60.0, 40.0, 3_675_500.450, -253_817.239),
                (30.0, 85.0, 160_124.320, 3_541_426.950),
            ],
        );
        // Sør for ekvator og over datolinjen.
        check(
            Projection::Laea {
                lat: -17.0,
                lon: 152.0,
            },
            &[
                (120.0, -40.0, -2_726_941.560, -2_835_903.886),
                (179.0, -17.0, 2_841_653.687, -198_240.100),
                (190.0, -10.0, 4_084_573.254, 407_297.554),
            ],
        );
    }
}
