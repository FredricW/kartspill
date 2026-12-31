//! Havet i 3D: hvor dypt det er, og hvordan bunnen heller. Fargene er myke og
//! rutenettet grovt, så alt pakkes ut med en gang.

use crate::terrain::DepthMap;

/// Kvadratroten av dybden som gir den mørkeste fargen, i meter. Dypere hav
/// finnes nesten bare i dyphavsgropene.
const DEEPEST: f32 = 80.0;
/// Så mye endrer kvadratroten av dybden seg på én rute der bunnen er brattest.
const STEEPEST: f32 = 6.0;

/// Kvadratroten av den grunneste dybden, i meter. Mindre enn det er land.
pub const SHALLOWEST: f32 = 3.0;

/// Havet rundt et kart, slik rendereren laster det opp.
pub struct Sea {
    /// Min x, min y, maks x og maks y i kartenheter.
    pub bounds: [f32; 4],
    pub size: [u32; 2],
    /// Rad for rad fra toppen: hvor dypt det er, fra 0 til 255, og hvor mye
    /// dypere det blir mot høyre og nedover, der 128 er flatt. Så om det er
    /// hav, der 0 er inne på land.
    pub texels: Vec<[u8; 4]>,
}

impl Sea {
    /// Gir `None` når flisene ikke fyller rutenettet.
    pub fn from_map(map: &DepthMap) -> Option<Self> {
        let depths = map.layer.unpack(map.size)?;
        let [width, height] = map.size.map(|side| side as usize);
        let at = |x: usize, y: usize| depths[y.min(height - 1) * width + x.min(width - 1)].max(0.0);
        let slope = |change: f32| {
            let share = (change / 2.0 / STEEPEST).clamp(-1.0, 1.0);
            (128.0 + share * 127.0).round() as u8
        };
        let texels = (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .map(|(x, y)| {
                [
                    (at(x, y) / DEEPEST * 255.0).min(255.0).round() as u8,
                    slope(at(x + 1, y) - at(x.saturating_sub(1), y)),
                    slope(at(x, y + 1) - at(x, y.saturating_sub(1))),
                    // Tallene er rundet av, så litt slingring på begge sider er ikke
                    // en strand.
                    (((at(x, y) - 1.0) / (SHALLOWEST - 1.8)).clamp(0.0, 1.0) * 255.0) as u8,
                ]
            })
            .collect();
        Some(Self {
            bounds: map.bounds,
            size: map.size,
            texels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::heights::TILE;
    use crate::terrain::HeightLayer;
    use crate::wavelet;

    #[test]
    fn the_sea_is_deeper_and_slopes_away_from_the_coast() {
        // Land til venstre, og en bunn som faller jevnt mot høyre.
        let values: Vec<f32> = (0..TILE * TILE)
            .map(|at| ((at % TILE) as f32 - 20.0).max(0.0) * 0.5)
            .collect();
        let mut map = DepthMap {
            bounds: [0.0, 0.0, 200.0, 100.0],
            size: [200, 100],
            layer: HeightLayer {
                step: 0.1,
                tiles: vec![wavelet::pack([TILE; 2], &values, 0.1)],
            },
        };
        let sea = Sea::from_map(&map).unwrap();
        assert_eq!(sea.texels.len(), 200 * 100);
        let at = |x: usize| sea.texels[50 * 200 + x];
        assert_eq!((at(5)[0], at(5)[3]), (0, 0));
        assert_eq!(at(60)[3], 255);
        assert!(at(60)[0] < at(120)[0]);
        assert!(at(100)[1] > 130);
        assert!(at(100)[2].abs_diff(128) <= 1);

        map.size = [300, 100];
        assert!(Sea::from_map(&map).is_none());
    }
}
