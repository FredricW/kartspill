//! Fargeendringer på kartet. En flate som bytter farge gjør det fra et punkt
//! og utover, som regel der spilleren trykket.
//!
//! Rendereren kan la noen få endringer bre seg samtidig. Her holdes det orden
//! på hvilken flate som følger hvilken, og hvor langt hver av dem er kommet.

use std::sync::Arc;

use kart_render::{FLOODS, Flood, NO_FLOOD};

/// Sekundene en fargeendring bruker på å nå ytterkanten av flaten.
const SECONDS: f32 = 0.42;
/// Så mye lenger enn til ytterkanten går endringen, så den myke kanten
/// også kommer ut av flaten.
const PAST: f32 = 1.15;

/// En endring på vei utover.
#[derive(Clone, Copy)]
struct Wave {
    origin: [f32; 2],
    /// Avstanden fra `origin` til ytterkanten av flaten.
    reach: f32,
    age: f32,
    /// Sekundene endringen bruker på å nå ytterkanten.
    seconds: f32,
}

/// Hvor langt fronten er kommet etter `age` sekunder, som del av veien til
/// ytterkanten. Den går fort ut og bremser mot kanten.
fn front(age: f32, seconds: f32) -> f32 {
    let left = 1.0 - (age / seconds).clamp(0.0, 1.0);
    PAST * (1.0 - left * left)
}

/// Sekundene en endring som bruker `seconds` på å nå `reach`, bruker på å nå
/// et sted `distance` unna der den går ut fra.
pub(crate) fn arrival(distance: f32, reach: f32, seconds: f32) -> f32 {
    let part = (distance / (reach.max(f32::MIN_POSITIVE) * PAST)).clamp(0.0, 1.0);
    seconds * (1.0 - (1.0 - part).sqrt())
}

/// Fargene på kartet, og endringene som brer seg over det.
#[derive(Default)]
pub(crate) struct Recolor {
    /// Fargen til hver minste enhet, og til slutt omgivelsene.
    colors: Arc<Vec<[u8; 4]>>,
    /// Fargen hver av dem hadde før.
    before: Arc<Vec<[u8; 4]>>,
    /// Endringen hver enhet følger, eller [`NO_FLOOD`].
    follows: Arc<Vec<u8>>,
    waves: [Option<Wave>; FLOODS],
}

impl Recolor {
    /// Setter alle fargene på én gang, uten bevegelse.
    pub fn set(&mut self, colors: Vec<[u8; 4]>) {
        self.follows = Arc::new(vec![NO_FLOOD; colors.len()]);
        self.colors = Arc::new(colors);
        self.before = self.colors.clone();
        self.waves = [None; FLOODS];
    }

    /// Bytter til `colors`. Flatene som får ny farge, får den fra et punkt og
    /// utover. `area_of_unit` gir flaten hver enhet hører til, og `source`
    /// gir stedet endringen i en flate går ut fra og avstanden derfra til
    /// ytterkanten av flaten. Uten et sted bytter flaten farge med en gang.
    pub fn change(
        &mut self,
        colors: Vec<[u8; 4]>,
        area_of_unit: &[u32],
        source: impl Fn(u32) -> Option<([f32; 2], f32)>,
    ) {
        if colors.len() != self.colors.len() {
            return self.set(colors);
        }
        let changed = |unit: usize| colors[unit] != self.colors[unit];
        let mut areas: Vec<u32> = Vec::new();
        for (unit, &area) in area_of_unit.iter().enumerate() {
            if unit < colors.len() && changed(unit) && !areas.contains(&area) {
                areas.push(area);
            }
        }
        let mut before = (*self.before).clone();
        let mut follows = (*self.follows).clone();
        for area in areas {
            let free = self.waves.iter().position(Option::is_none);
            let wave = source(area).zip(free).map(|((origin, reach), slot)| {
                // Flatene som fulgte forrige endring på denne plassen, er
                // ferdige med den.
                for unit in 0..follows.len() {
                    if follows[unit] == slot as u8 {
                        follows[unit] = NO_FLOOD;
                        before[unit] = self.colors[unit];
                    }
                }
                self.waves[slot] = Some(Wave {
                    origin,
                    reach,
                    age: 0.0,
                    seconds: SECONDS,
                });
                slot as u8
            });
            for (unit, _) in area_of_unit
                .iter()
                .enumerate()
                .filter(|&(unit, &of)| of == area && unit < colors.len() && changed(unit))
            {
                // En flate som var midt i en endring, begynner fra fargen den
                // var på vei til.
                before[unit] = self.colors[unit];
                follows[unit] = wave.unwrap_or(NO_FLOOD);
            }
        }
        self.before = Arc::new(before);
        self.follows = Arc::new(follows);
        self.colors = Arc::new(colors);
    }

    /// Bytter til `colors` med én endring som går over hele kartet fra
    /// `origin` og når `reach` på `seconds` sekunder. Endringene som var på
    /// vei, er ferdige med en gang.
    pub fn sweep(&mut self, colors: Vec<[u8; 4]>, origin: [f32; 2], reach: f32, seconds: f32) {
        if colors.len() != self.colors.len() {
            return self.set(colors);
        }
        let follows = colors
            .iter()
            .zip(self.colors.iter())
            .map(|(new, old)| if new == old { NO_FLOOD } else { 0 })
            .collect();
        self.before = std::mem::replace(&mut self.colors, Arc::new(colors));
        self.follows = Arc::new(follows);
        self.waves = [None; FLOODS];
        self.waves[0] = Some(Wave {
            origin,
            reach,
            age: 0.0,
            seconds,
        });
    }

    /// Lar `seconds` gå. Gir `true` så lenge noe er i bevegelse.
    pub fn advance(&mut self, seconds: f32) -> bool {
        for slot in &mut self.waves {
            if let Some(wave) = slot {
                wave.age += seconds;
                if wave.age >= wave.seconds {
                    *slot = None;
                }
            }
        }
        self.waves.iter().any(Option::is_some)
    }

    pub fn colors(&self) -> Arc<Vec<[u8; 4]>> {
        self.colors.clone()
    }

    pub fn before(&self) -> Arc<Vec<[u8; 4]>> {
        self.before.clone()
    }

    pub fn follows(&self) -> Arc<Vec<u8>> {
        self.follows.clone()
    }

    /// Hvor langt hver endring er kommet, slik rendereren vil ha dem.
    pub fn floods(&self) -> [Flood; FLOODS] {
        self.waves.map(|wave| match wave {
            Some(wave) => Flood {
                origin: wave.origin,
                radius: wave.reach * front(wave.age, wave.seconds),
            },
            None => Flood::DONE,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: [u8; 4] = [255, 0, 0, 255];
    const GREEN: [u8; 4] = [0, 255, 0, 255];
    const GREY: [u8; 4] = [9, 9, 9, 255];

    /// Tre enheter i to flater, og omgivelsene til slutt.
    const AREAS: [u32; 3] = [0, 0, 1];

    fn recolor() -> Recolor {
        let mut recolor = Recolor::default();
        recolor.set(vec![GREY; 4]);
        recolor
    }

    fn from(origin: [f32; 2]) -> impl Fn(u32) -> Option<([f32; 2], f32)> {
        move |_| Some((origin, 10.0))
    }

    #[test]
    fn a_sweep_takes_every_changed_unit_with_it() {
        let mut recolor = recolor();
        recolor.change(vec![GREEN, GREEN, GREY, GREY], &AREAS, from([3.0, 4.0]));
        recolor.sweep(vec![RED, RED, RED, GREY], [1.0, 2.0], 10.0, 2.0);
        assert_eq!(*recolor.follows(), [0, 0, 0, NO_FLOOD]);
        assert_eq!(*recolor.before(), [GREEN, GREEN, GREY, GREY]);
        let floods = recolor.floods();
        assert_eq!(floods[0].origin, [1.0, 2.0]);
        assert_eq!(floods[1..], [Flood::DONE; FLOODS - 1]);
        // Fronten er framme på et sted når tiden dit er gått.
        let there = arrival(6.0, 10.0, 2.0);
        assert!(recolor.advance(there));
        assert!((recolor.floods()[0].radius - 6.0).abs() < 1e-3);
        assert!(!recolor.advance(2.0));
    }

    #[test]
    fn a_flat_that_changes_color_follows_a_flood_from_its_source() {
        let mut recolor = recolor();
        assert_eq!(recolor.floods(), [Flood::DONE; FLOODS]);
        recolor.change(vec![GREEN, GREEN, GREY, GREY], &AREAS, from([3.0, 4.0]));
        let follows = recolor.follows();
        assert_eq!(follows[0], follows[1]);
        assert_ne!(follows[0], NO_FLOOD);
        assert_eq!(follows[2..], [NO_FLOOD, NO_FLOOD]);
        assert_eq!(recolor.before()[..2], [GREY, GREY]);
        let flood = recolor.floods()[follows[0] as usize];
        assert_eq!((flood.origin, flood.radius), ([3.0, 4.0], 0.0));
    }

    #[test]
    fn a_flood_grows_past_the_edge_and_is_then_done() {
        let mut recolor = recolor();
        recolor.change(vec![GREEN, GREEN, GREY, GREY], &AREAS, from([0.0; 2]));
        let slot = recolor.follows()[0] as usize;
        assert!(recolor.advance(SECONDS / 2.0));
        let halfway = recolor.floods()[slot].radius;
        assert!(halfway > 5.0 && halfway < 10.0 * PAST);
        assert!(!recolor.advance(SECONDS));
        assert_eq!(recolor.floods(), [Flood::DONE; FLOODS]);
    }

    #[test]
    fn two_flats_that_change_at_once_get_a_flood_each() {
        let mut recolor = recolor();
        recolor.change(vec![GREEN, GREEN, RED, GREY], &AREAS, |area| {
            Some(([area as f32, 0.0], 10.0))
        });
        let follows = recolor.follows();
        assert_ne!(follows[0], follows[2]);
        assert_eq!(recolor.floods()[follows[2] as usize].origin, [1.0, 0.0]);
    }

    #[test]
    fn a_flood_that_is_done_leaves_its_place_to_the_next() {
        let mut recolor = recolor();
        recolor.change(vec![GREEN, GREEN, GREY, GREY], &AREAS, from([0.0; 2]));
        let first = recolor.follows()[0];
        recolor.advance(SECONDS);
        recolor.change(vec![GREEN, GREEN, RED, GREY], &AREAS, from([0.0; 2]));
        // Den andre flaten tar plassen, og den første skal ikke farges på nytt.
        assert_eq!(recolor.follows()[2], first);
        assert_eq!(recolor.follows()[0], NO_FLOOD);
        assert_eq!(recolor.before()[0], GREEN);
        assert_eq!(recolor.before()[2], GREY);
    }

    #[test]
    fn a_change_without_a_source_or_a_free_place_happens_at_once() {
        let mut recolor = recolor();
        recolor.change(vec![GREEN, GREEN, GREY, GREY], &AREAS, |_| None);
        assert_eq!(recolor.follows()[0], NO_FLOOD);
        assert!(!recolor.advance(0.01));

        // Flere flater enn det er plass til endringer for.
        let areas: Vec<u32> = (0..FLOODS as u32 + 1).collect();
        let mut recolor = Recolor::default();
        recolor.set(vec![GREY; areas.len() + 1]);
        let mut colors = vec![RED; areas.len()];
        colors.push(GREY);
        recolor.change(colors, &areas, from([0.0; 2]));
        assert_eq!(recolor.follows()[FLOODS], NO_FLOOD);
        assert_eq!(recolor.colors()[FLOODS], RED);
    }

    #[test]
    fn a_flat_in_the_middle_of_a_change_starts_from_where_it_was_going() {
        let mut recolor = recolor();
        recolor.change(vec![RED, RED, GREY, GREY], &AREAS, from([0.0; 2]));
        recolor.advance(SECONDS / 4.0);
        recolor.change(vec![GREEN, GREEN, GREY, GREY], &AREAS, from([0.0; 2]));
        assert_eq!(recolor.before()[0], RED);
        assert_eq!(recolor.colors()[0], GREEN);
        let slot = recolor.follows()[0] as usize;
        assert_eq!(recolor.floods()[slot].radius, 0.0);
    }
}
