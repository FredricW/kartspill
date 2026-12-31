//! Hvor høyt snøen ligger på fjellene i 3D.
//!
//! Grensen følger breddegraden, og er lagt omtrent der snøen ligger igjen
//! tidlig på sommeren. Bare i det tørre høylandet i Tibet er den flyttet, for
//! ellers ble hele vidda hvit. Den er pynt som gjør fjellene lettere å kjenne
//! igjen, og ikke data spillet spør om.

use crate::projection::Projection;

/// Høyden snøen begynner på i meter, for noen breddegrader fra sør til nord.
/// Den sørlige halvkulen er kaldere enn den nordlige på samme breddegrad.
const LINE: [(f64, f32); 21] = [
    (-90.0, 0.0),
    (-66.0, 0.0),
    (-60.0, 250.0),
    (-55.0, 900.0),
    (-48.0, 1500.0),
    (-42.0, 2100.0),
    (-35.0, 3500.0),
    (-27.0, 5400.0),
    (-15.0, 5200.0),
    (0.0, 4900.0),
    (15.0, 5000.0),
    (27.0, 4900.0),
    (35.0, 3900.0),
    (40.0, 3400.0),
    (46.0, 2700.0),
    (55.0, 2000.0),
    (62.0, 1500.0),
    (66.0, 1150.0),
    (70.0, 850.0),
    (78.0, 500.0),
    (90.0, 0.0),
];

/// Midten av Tibet i lengde- og breddegrad, hvor langt høylandet rekker hver
/// vei, og hvor mye høyere snøen begynner der.
const TIBET: ([f64; 2], [f64; 2], f64) = ([89.0, 34.0], [18.0, 6.5], 1700.0);

/// Høyden snøen begynner på i meter over havet, på et sted i grader.
pub fn line(lon: f64, lat: f64) -> f32 {
    let (center, reach, higher) = TIBET;
    let away = ((lon - center[0]) / reach[0]).hypot((lat - center[1]) / reach[1]);
    let dry = (1.0 - away.powi(4)).max(0.0);
    by_latitude(lat) + (higher * dry) as f32
}

fn by_latitude(lat: f64) -> f32 {
    let above = LINE.partition_point(|&(at, _)| at < lat);
    let Some(&(north, upper)) = LINE.get(above) else {
        return LINE[LINE.len() - 1].1;
    };
    let Some(&(south, lower)) = above.checked_sub(1).and_then(|below| LINE.get(below)) else {
        return upper;
    };
    lower + (upper - lower) * ((lat - south) / (north - south)) as f32
}

/// Snøgrensen over et kart, i `size` × `size` punkter rad for rad fra toppen.
/// Punktene ligger midt i rutene sine, som pikslene i en tekstur.
pub fn over(
    projection: &Projection,
    bounds: [f32; 4],
    size: u32,
) -> impl Iterator<Item = f32> + '_ {
    let [min_x, min_y, max_x, max_y] = bounds;
    let at = move |index: u32, min: f32, max: f32| {
        min + (max - min) * (index as f32 + 0.5) / size as f32
    };
    (0..size * size).map(move |index| {
        let point = [
            at(index % size, min_x, max_x),
            at(index / size, min_y, max_y),
        ];
        let [lon, lat] = projection.to_geo(point);
        // Utenfor kloden finnes ingen breddegrad, og der er det ikke snø.
        if lon.is_finite() && lat.is_finite() {
            line(lon, lat)
        } else {
            f32::from(u16::MAX / 8)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_mountains_have_the_snow_they_should() {
        let snowy = |(lon, lat, top): (f64, f64, f32)| top > line(lon, lat);
        for mountain in [
            (8.3, 61.6, 2469.0),    // Galdhøpiggen
            (19.9, 69.5, 1834.0),   // Jiehkkevárri
            (6.9, 45.8, 4808.0),    // Mont Blanc
            (86.9, 28.0, 8849.0),   // Everest
            (37.4, -3.1, 5895.0),   // Kilimanjaro
            (-70.0, -32.7, 6961.0), // Aconcagua
        ] {
            assert!(snowy(mountain), "{mountain:?}");
        }
        for mountain in [
            (-5.0, 56.8, 1345.0), // Ben Nevis
            (24.0, 69.5, 500.0),  // Finnmarksvidda
            (91.1, 31.5, 4900.0), // vidda i Tibet
        ] {
            assert!(!snowy(mountain), "{mountain:?}");
        }
        assert_eq!(line(0.0, -90.0), 0.0);
        assert_eq!(line(0.0, 95.0), 0.0);
        assert_eq!(line(0.0, -95.0), 0.0);
    }

    #[test]
    fn the_line_falls_northwards_over_norway() {
        let utm = Projection::Utm { zone: 33 };
        let [min_x, max_y] = utm.to_map(5.0, 58.0);
        let [max_x, min_y] = utm.to_map(28.0, 71.0);
        let lines: Vec<f32> = over(&utm, [min_x, min_y, max_x, max_y], 16).collect();
        assert_eq!(lines.len(), 256);
        for column in 0..16 {
            for row in 1..16 {
                assert!(lines[row * 16 + column] > lines[(row - 1) * 16 + column]);
            }
        }
    }
}
