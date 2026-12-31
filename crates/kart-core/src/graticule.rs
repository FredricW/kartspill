//! Gradnettet bak kartet: lengde- og breddegrader som streker på skjermen.
//!
//! Avstanden mellom strekene er en toerpotens i grader, så strekene blir
//! liggende på samme sted når rutene deles. Strekene har nivå etter hvor
//! mange ganger gradtallet kan deles på steget: annenhver strek er vanlig,
//! hver åttende er en hovedstrek, og de mellom de vanlige kommer gradvis
//! fram mens kartet zoomes inn. Nivået følger zoomen jevnt, så ingen strek
//! skifter styrke i et hopp.
//!
//! I tillegg kommer polarsirklene og vendekretsene, som ikke ligger på
//! steget.

use crate::camera::Camera;
use crate::projection::Projection;

/// Største avstand mellom strekene, i grader.
const WIDEST: f64 = 32.0;
/// Hvor mange punkter utsnittet måles i bortover og nedover.
const SAMPLES: usize = 5;
/// Strekene tegnes ikke helt til polene, der UTM ikke har noen verdi.
const POLE: f64 = 89.5;
/// Nivået til en hovedstrek.
pub const MAJOR: f32 = 3.0;
/// Breddegraden til den nordlige vendekretsen, altså jordaksens helning.
/// Polarsirklene ligger like langt fra polene.
const TROPIC: f64 = 23.436;

/// Om streken er en lengde- eller en breddegrad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Meridian,
    Parallel,
}

/// Breddegradene som har navn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Circle {
    Arctic,
    Cancer,
    Equator,
    Capricorn,
    Antarctic,
}

impl Circle {
    const ALL: [Self; 5] = [
        Self::Arctic,
        Self::Cancer,
        Self::Equator,
        Self::Capricorn,
        Self::Antarctic,
    ];

    /// Breddegraden i grader.
    pub fn latitude(self) -> f64 {
        match self {
            Self::Arctic => 90.0 - TROPIC,
            Self::Cancer => TROPIC,
            Self::Equator => 0.0,
            Self::Capricorn => -TROPIC,
            Self::Antarctic => TROPIC - 90.0,
        }
    }
}

/// En lengde- eller breddegrad gjennom utsnittet.
pub struct Line {
    /// Punktene langs streken i skjermpunkter, med origo øverst til venstre
    /// i kartvisningen.
    pub points: Vec<[f32; 2]>,
    pub axis: Axis,
    /// Gradtallet: nord for breddegrader og øst for lengdegrader, fra -180
    /// til 180.
    pub degrees: f64,
    /// Fra 0 til [`MAJOR`]. Under 1 er streken på vei inn, 1 til 2 er en
    /// vanlig strek, og [`MAJOR`] er en hovedstrek.
    pub level: f32,
    /// Satt når breddegraden har navn. Bare ekvator av dem ligger på steget.
    pub circle: Option<Circle>,
}

/// Strekene som krysser utsnittet. `spacing` er den minste avstanden mellom
/// de tydelige strekene, i skjermpunkter.
pub fn lines(camera: &Camera, projection: &Projection, spacing: f32) -> Vec<Line> {
    if !(camera.scale > 0.0 && camera.scale.is_finite() && spacing > 0.0) {
        return Vec::new();
    }
    let meridian = projection.central_meridian();
    let to_screen =
        |east: f64, lat: f64| camera.map_to_screen(projection.to_map(meridian + east, lat));
    let distance = |a: [f32; 2], b: [f32; 2]| ((a[0] - b[0]) as f64).hypot((a[1] - b[1]) as f64);

    // Utsnittet i grader. Lengdegraden regnes fra midten av projeksjonen,
    // så den ikke hopper ved datolinjen.
    let mut east = [f64::MAX, f64::MIN];
    let mut lat = [f64::MAX, f64::MIN];
    for index in 0..SAMPLES * SAMPLES {
        let at = [index % SAMPLES, index / SAMPLES].map(|step| step as f32 / (SAMPLES - 1) as f32);
        let [lon, here] = projection
            .to_geo(camera.screen_to_map([at[0] * camera.viewport[0], at[1] * camera.viewport[1]]));
        east = [east[0].min(lon - meridian), east[1].max(lon - meridian)];
        lat = [lat[0].min(here), lat[1].max(here)];
    }
    if !(east[0] <= east[1] && lat[0] <= lat[1]) {
        return Vec::new();
    }
    // Med en pol i utsnittet går alle lengdegradene gjennom det.
    for pole in [-90.0f64, 90.0] {
        let [x, y] = to_screen(0.0, pole.clamp(-POLE, POLE));
        if (0.0..=camera.viewport[0]).contains(&x) && (0.0..=camera.viewport[1]).contains(&y) {
            east = [-180.0, 180.0];
            lat = [lat[0].min(pole), lat[1].max(pole)];
        }
    }

    // Skjermpunkter per grad midt i utsnittet, nordover og østover.
    let middle = [
        (east[0] + east[1]) / 2.0,
        ((lat[0] + lat[1]) / 2.0).clamp(-80.0, 80.0),
    ];
    let here = to_screen(middle[0], middle[1]);
    const SMALL: f64 = 0.01;
    let (lat_step, lat_fine) = step(
        distance(here, to_screen(middle[0], middle[1] + SMALL)) / SMALL,
        spacing as f64,
    );
    let (east_step, east_fine) = step(
        distance(here, to_screen(middle[0] + SMALL, middle[1])) / SMALL,
        spacing as f64,
    );

    // Strekene buer, så utsnittet kan nå litt lenger enn målepunktene.
    let east = [
        (east[0] - east_step).max(-180.0),
        (east[1] + east_step).min(180.0),
    ];
    let lat = [
        (lat[0] - lat_step).max(-POLE),
        (lat[1] + lat_step).min(POLE),
    ];

    let bend = (camera.curvature() / camera.scale) as f64;
    let mut lines = Vec::new();
    let mut add = |line: Line, point: &dyn Fn(f64) -> [f32; 2], turn: f64| {
        if line.level < 0.02 {
            return;
        }
        // Nok ledd til at streken ikke avviker synlig fra buen: avviket er
        // lengden ganger vinkelen delt på åtte, per ledd.
        // Lengden måles i biter, for rundt en pol går breddegradene hele
        // veien rundt og ender der de begynte.
        const PIECES: usize = 8;
        let length = (0..PIECES)
            .map(|piece| {
                let at = |piece: usize| point(piece as f64 / PIECES as f64);
                distance(at(piece), at(piece + 1))
            })
            .sum::<f64>()
            .min(4000.0);
        // Krumningen til kameraet bøyer streken i tillegg, omtrent én
        // radian per radius på skjermen.
        let turn = turn.to_radians() + length * bend;
        let segments = ((length * turn / 2.0).sqrt().ceil() as usize).clamp(1, 96);
        lines.push(Line {
            points: (0..=segments)
                .map(|step| point(step as f64 / segments as f64))
                .collect(),
            ..line
        });
    };
    // Lengdegradene står på hele steg fra Greenwich, ikke fra midten.
    let first = ((meridian + east[0]) / east_step).ceil() as i64;
    let last = ((meridian + east[1]) / east_step).floor() as i64;
    for index in first..=last {
        let degrees = index as f64 * east_step;
        let along = degrees - meridian;
        add(
            Line {
                points: Vec::new(),
                axis: Axis::Meridian,
                degrees: (degrees + 180.0).rem_euclid(360.0) - 180.0,
                level: level(index, east_fine),
                circle: None,
            },
            &|t| to_screen(along, lat[0] + (lat[1] - lat[0]) * t),
            lat[1] - lat[0],
        );
    }
    let first = (lat[0] / lat_step).ceil() as i64;
    let last = (lat[1] / lat_step).floor() as i64;
    for index in first..=last {
        let along = index as f64 * lat_step;
        add(
            Line {
                points: Vec::new(),
                axis: Axis::Parallel,
                degrees: along,
                level: level(index, lat_fine),
                circle: (index == 0).then_some(Circle::Equator),
            },
            &|t| to_screen(east[0] + (east[1] - east[0]) * t, along),
            east[1] - east[0],
        );
    }
    for circle in Circle::ALL {
        let along = circle.latitude();
        if circle == Circle::Equator || !(lat[0]..=lat[1]).contains(&along) {
            continue;
        }
        add(
            Line {
                points: Vec::new(),
                axis: Axis::Parallel,
                degrees: along,
                level: MAJOR,
                circle: Some(circle),
            },
            &|t| to_screen(east[0] + (east[1] - east[0]) * t, along),
            east[1] - east[0],
        );
    }
    lines
}

/// Gradtallet som hele grader, minutter og sekunder, uten fortegn. `None`
/// når det ikke går opp i hele sekunder, som helt innerst i zoomen.
pub fn parts(degrees: f64) -> Option<[u32; 3]> {
    let seconds = degrees.abs() * 3600.0;
    let whole = seconds.round();
    ((seconds - whole).abs() < 1e-6).then(|| {
        let whole = whole as u32;
        [whole / 3600, whole / 60 % 60, whole % 60]
    })
}

/// Nivået til strek nummer `index` fra null. Hver gang nummeret kan deles på
/// to, går nivået opp ett trinn, og `fine` legges til så nivået er det samme
/// rett før og rett etter at rutene deles.
fn level(index: i64, fine: f32) -> f32 {
    if index == 0 {
        return MAJOR;
    }
    (index.trailing_zeros() as f32 + fine).min(MAJOR)
}

/// Avstanden mellom strekene i grader, og styrken til annenhver strek, når
/// en grad er `per_degree` skjermpunkter. Strekene ligger fra en halv til en
/// hel `spacing` fra hverandre.
fn step(per_degree: f64, spacing: f64) -> (f64, f32) {
    let smallest = spacing / 2.0;
    let step = (smallest / per_degree.max(f64::MIN_POSITIVE))
        .log2()
        .ceil()
        .exp2()
        .min(WIDEST);
    (
        step,
        (step * per_degree / smallest - 1.0).clamp(0.0, 1.0) as f32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_halve_as_the_map_zooms_in_and_new_lines_come_gradually() {
        for per_degree in [0.7, 13.0, 40.0, 100.0, 330.0, 5700.0] {
            let (degrees, fine) = step(per_degree, 24.0);
            // Strekene ligger på toerpotenser, fra en halv til en hel rute
            // fra hverandre.
            assert_eq!(degrees.log2().fract(), 0.0, "{per_degree}");
            assert!(
                (12.0..=24.0).contains(&(degrees * per_degree)),
                "{per_degree}"
            );
            // Dobbelt så nært gir halve avstanden og samme styrke.
            assert_eq!(step(per_degree * 2.0, 24.0), (degrees / 2.0, fine));
        }
        // Rett før rutene deles har alle strekene full styrke, og rett etter
        // er de nye usynlige.
        let (before, after) = (step(11.99, 24.0), step(12.01, 24.0));
        assert_eq!((before.0, after.0), (2.0, 1.0));
        assert!(before.1 > 0.99 && after.1 < 0.01);
        // Langt ute stopper avstanden å vokse.
        assert_eq!(step(0.001, 24.0).0, WIDEST);
    }

    /// Hver strek skal ligge på en hel lengde- eller breddegrad i steget.
    fn check(projection: Projection, center: [f64; 2], scale: f32) -> usize {
        let viewport = [800.0, 600.0];
        let camera = Camera {
            center: projection.to_map(center[0], center[1]),
            scale,
            viewport,
            curve: 0.0,
            lean: None,
        };
        let lines = lines(&camera, &projection, 24.0);
        let mut crossing = 0;
        for line in &lines {
            assert!(line.points.len() >= 2);
            let geo: Vec<[f64; 2]> = line
                .points
                .iter()
                .map(|&point| projection.to_geo(camera.screen_to_map(point)))
                .collect();
            let fixed = (0..2)
                .find(|&axis| {
                    geo.iter()
                        .all(|point| (point[axis] - geo[0][axis]).abs() < 1e-3)
                })
                .unwrap_or_else(|| panic!("streken følger ingen grad: {geo:?}"));
            // Stegene er toerpotenser, så verdien er et helt antall
            // 1024-deler av en grad. Med hele verden på skjermen er en
            // femdel av en slik del mindre enn skjermpunktene skiller.
            let parts = geo[0][fixed] * 1024.0;
            let named = line.circle.is_some_and(|circle| circle != Circle::Equator);
            assert!(named || (parts - parts.round()).abs() < 0.2, "{geo:?}");
            assert_eq!(fixed, (line.axis == Axis::Parallel) as usize);
            // Øst for datolinjen teller projeksjonen videre forbi 180 grader.
            let turns = (geo[0][fixed] - line.degrees) / 360.0;
            assert!((turns - turns.round()).abs() < 1e-5, "{geo:?}");
            let inside = |point: &[f32; 2]| {
                (0.0..=viewport[0]).contains(&point[0]) && (0.0..=viewport[1]).contains(&point[1])
            };
            crossing += line.points.iter().any(inside) as usize;
        }
        crossing
    }

    #[test]
    fn levels_do_not_jump_when_the_steps_halve() {
        // Rett før rutene deles har streken ett trinn lavere nummer og
        // `fine` nær 1. Rett etter har den dobbelt nummer og `fine` nær 0.
        for index in [1, 2, 3, 4, 6, 8, 12, -5, -8] {
            let (before, after) = (level(index, 0.999), level(index * 2, 0.001));
            assert!((before - after).abs() < 0.01, "{index}");
        }
        assert_eq!(level(1, 0.3), 0.3);
        assert_eq!(level(2, 0.3), 1.3);
        assert_eq!(level(8, 0.0), MAJOR);
        assert_eq!(level(64, 0.9), MAJOR);
        // Ekvator og nullmeridianen er alltid hovedstreker.
        assert_eq!(level(0, 0.0), MAJOR);
    }

    #[test]
    fn degrees_split_into_minutes_and_seconds() {
        assert_eq!(parts(64.0), Some([64, 0, 0]));
        assert_eq!(parts(-59.5), Some([59, 30, 0]));
        assert_eq!(parts(10.0625), Some([10, 3, 45]));
        assert_eq!(parts(10.03125), None);
    }

    #[test]
    fn the_arctic_circle_crosses_norway_and_not_the_south() {
        let utm = Projection::Utm { zone: 33 };
        let circles = |center: [f64; 2], scale: f32| -> Vec<Circle> {
            let camera = Camera {
                center: utm.to_map(center[0], center[1]),
                scale,
                viewport: [800.0, 600.0],
                curve: 0.0,
                lean: None,
            };
            lines(&camera, &utm, 24.0)
                .iter()
                .filter_map(|line| line.circle)
                .collect()
        };
        assert_eq!(circles([15.0, 65.0], 0.0004), [Circle::Arctic]);
        assert_eq!(circles([10.75, 59.91], 0.02), []);
    }

    #[test]
    fn lines_follow_whole_degrees_in_both_projections() {
        // Norge i UTM: hele landet, og tett på Oslo.
        let utm = Projection::Utm { zone: 33 };
        assert!(check(utm, [15.0, 65.0], 0.0004) > 10);
        assert!(check(utm, [10.75, 59.91], 0.02) > 10);
        // Europa i Lamberts projeksjon, også langt fra sentrum.
        let laea = Projection::Laea {
            lat: 53.0,
            lon: 14.0,
        };
        assert!(check(laea, [14.0, 53.0], 0.00015) > 10);
        assert!(check(laea, [-20.0, 64.5], 0.002) > 10);
        // Hele verden i Equal Earth, med hjørnene av skjermen utenfor
        // kartet, og tett på Japan ved kanten av det.
        let world = Projection::EqualEarth { lon: 11.0 };
        assert!(check(world, [11.0, 0.0], 0.000022) > 10);
        assert!(check(world, [138.0, 36.0], 0.0003) > 10);
    }

    #[test]
    fn every_meridian_is_drawn_around_a_pole() {
        let laea = Projection::Laea {
            lat: 42.0,
            lon: -96.0,
        };
        let camera = Camera {
            center: laea.to_map(-96.0, 89.0),
            scale: 0.0005,
            viewport: [800.0, 600.0],
            curve: 0.0,
            lean: None,
        };
        let lines = lines(&camera, &laea, 24.0);
        let pole = camera.map_to_screen(laea.to_map(0.0, 90.0));
        // Lengdegradene stopper en halv grad fra polen, fra alle kanter.
        let reach = 0.6 * 111_000.0 * camera.scale;
        let ends_at_pole = lines
            .iter()
            .filter(|line| {
                let last = line.points[line.points.len() - 1];
                (last[0] - pole[0]).hypot(last[1] - pole[1]) < reach
            })
            .count();
        assert!(ends_at_pole >= 8, "{ends_at_pole}");
        // Breddegradene går hele veien rundt polen og skal fortsatt bue.
        let around = lines
            .iter()
            .filter(|line| line.axis == Axis::Parallel && line.points.len() > 8)
            .count();
        assert!(around >= 2, "{around}");
    }
}
