//! Gradnettet bak kartet: lengde- og breddegrader som streker på skjermen.
//!
//! Avstanden mellom strekene er en toerpotens i grader, så strekene blir
//! liggende på samme sted når rutene deles: annenhver strek har full styrke,
//! og de mellom dem kommer gradvis fram mens kartet zoomes inn.

use crate::camera::Camera;
use crate::projection::Projection;

/// Største avstand mellom strekene, i grader.
const WIDEST: f64 = 32.0;
/// Hvor mange punkter utsnittet måles i bortover og nedover.
const SAMPLES: usize = 5;
/// Strekene tegnes ikke helt til polene, der UTM ikke har noen verdi.
const POLE: f64 = 89.5;

/// En lengde- eller breddegrad gjennom utsnittet.
pub struct Line {
    /// Punktene langs streken i skjermpunkter, med origo øverst til venstre
    /// i kartvisningen.
    pub points: Vec<[f32; 2]>,
    /// 1 for strekene som alltid synes, og mindre for dem som er på vei inn.
    pub strength: f32,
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

    let mut lines = Vec::new();
    let mut add = |fine: f32, index: i64, point: &dyn Fn(f64) -> [f32; 2], turn: f64| {
        let strength = if index.rem_euclid(2) == 0 { 1.0 } else { fine };
        if strength < 0.02 {
            return;
        }
        // Nok ledd til at streken ikke avviker synlig fra buen: avviket er
        // lengden ganger vinkelen delt på åtte, per ledd.
        let length = distance(point(0.0), point(1.0)).min(4000.0);
        let segments = ((length * turn.to_radians() / 2.0).sqrt().ceil() as usize).clamp(1, 96);
        lines.push(Line {
            points: (0..=segments)
                .map(|step| point(step as f64 / segments as f64))
                .collect(),
            strength,
        });
    };
    // Lengdegradene står på hele steg fra Greenwich, ikke fra midten.
    let first = ((meridian + east[0]) / east_step).ceil() as i64;
    let last = ((meridian + east[1]) / east_step).floor() as i64;
    for index in first..=last {
        let along = index as f64 * east_step - meridian;
        add(
            east_fine,
            index,
            &|t| to_screen(along, lat[0] + (lat[1] - lat[0]) * t),
            lat[1] - lat[0],
        );
    }
    let first = (lat[0] / lat_step).ceil() as i64;
    let last = (lat[1] / lat_step).floor() as i64;
    for index in first..=last {
        let along = index as f64 * lat_step;
        add(
            lat_fine,
            index,
            &|t| to_screen(east[0] + (east[1] - east[0]) * t, along),
            east[1] - east[0],
        );
    }
    lines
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
            // 1024-deler av en grad.
            let parts = geo[0][fixed] * 1024.0;
            assert!((parts - parts.round()).abs() < 0.05, "{geo:?}");
            let inside = |point: &[f32; 2]| {
                (0.0..=viewport[0]).contains(&point[0]) && (0.0..=viewport[1]).contains(&point[1])
            };
            crossing += line.points.iter().any(inside) as usize;
        }
        crossing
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
    }
}
