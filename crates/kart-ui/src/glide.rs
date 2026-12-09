//! Kartet glir videre når det slippes i fart, og bremser rolig ned.
//!
//! En styreflate på macOS gir dette selv: systemet sender rullehendelser
//! også etter at fingrene er løftet. En finger på en skjerm og en mus som
//! drar, gir bare bevegelsen mens de holder, så farten måles her.

use egui::Vec2;

/// Så langt tilbake teller bevegelsen når farten måles, i sekunder. En
/// finger som har ligget stille så lenge før den løftes, gir ingen fart.
const WINDOW: f64 = 0.1;
/// Så mye av farten forsvinner per sekund, som en naturlig logaritme.
/// Det er bremsingen iOS bruker i rullelister: 0,998 per millisekund.
const BRAKING: f32 = 2.0;
/// Den laveste farten som setter kartet i bevegelse, i punkter per sekund.
const SLOWEST_START: f32 = 60.0;
/// Under denne farten stopper kartet.
const STOP: f32 = 8.0;
/// Den høyeste farten et slipp kan gi.
const FASTEST: f32 = 6000.0;
/// Så lenge regnes det første bildet i et drag å ha vart, i sekunder.
const FIRST_FRAME: f64 = 1.0 / 60.0;

#[derive(Default)]
pub struct Glide {
    /// Bevegelsen i de siste bildene mens kartet ble dratt: når bildet
    /// sluttet, hvor lenge det varte og hvor langt kartet ble flyttet.
    samples: Vec<(f64, f64, Vec2)>,
    /// Farten kartet glir med, i punkter per sekund.
    velocity: Vec2,
}

impl Glide {
    /// Kartet ble dratt `delta` punkter i dette bildet.
    pub fn drag(&mut self, delta: Vec2, now: f64) {
        self.velocity = Vec2::ZERO;
        // Det første bildet i et drag har ikke noe bilde før seg å måle fra.
        let lasted = self.samples.last().map_or(FIRST_FRAME, |(at, ..)| now - at);
        self.samples.push((now, lasted, delta));
        self.samples.retain(|(at, ..)| now - at <= WINDOW);
    }

    /// Kartet holdes fast eller flyttes av noe annet, så det glir ikke.
    pub fn stop(&mut self) {
        self.samples.clear();
        self.velocity = Vec2::ZERO;
    }

    /// Om kartet glir nå.
    pub fn moving(&self) -> bool {
        self.velocity != Vec2::ZERO
    }

    /// Ingen holder kartet. Gir hvor langt det glir i dette bildet, som
    /// varer `dt` sekunder. Første gang etter et drag begynner glidningen
    /// med farten draget hadde.
    pub fn coast(&mut self, now: f64, dt: f32) -> Vec2 {
        if !self.samples.is_empty() {
            // Tiden fra siste bevegelse til fingeren løftes, teller med, så
            // en finger som nøler før den slipper, gir mindre fart.
            let waited = self.samples.last().map_or(0.0, |(at, ..)| now - at);
            let (moved, seconds) = self
                .samples
                .iter()
                .filter(|(at, ..)| now - at <= WINDOW)
                .fold(
                    (Vec2::ZERO, waited),
                    |(moved, seconds), (_, lasted, delta)| (moved + *delta, seconds + lasted),
                );
            self.samples.clear();
            let velocity = moved / seconds.max(FIRST_FRAME / 2.0) as f32;
            let speed = velocity.length();
            self.velocity = if speed < SLOWEST_START {
                Vec2::ZERO
            } else {
                velocity * (speed.min(FASTEST) / speed)
            };
            // Bildet der fingeren løftes, hører til draget.
            return Vec2::ZERO;
        }
        if !self.moving() {
            return Vec2::ZERO;
        }
        // Farten faller jevnt gjennom bildet, så veien regnes nøyaktig og
        // blir den samme uansett hvor mange bilder som tegnes.
        let kept = (-BRAKING * dt).exp();
        let step = self.velocity * ((1.0 - kept) / BRAKING);
        self.velocity *= kept;
        if self.velocity.length() < STOP {
            self.velocity = Vec2::ZERO;
        }
        step
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::vec2;

    const FRAME: f64 = 1.0 / 60.0;

    /// Drar med `per_frame` punkter i hvert bilde i `frames` bilder, og gir
    /// tiden etter det siste.
    fn drag(glide: &mut Glide, per_frame: Vec2, frames: usize) -> f64 {
        let mut now = 0.0;
        for _ in 0..frames {
            now += FRAME;
            glide.drag(per_frame, now);
        }
        now
    }

    /// Lar kartet gli til det stopper, og gir hvor langt det kom.
    fn run_out(glide: &mut Glide, mut now: f64, frame: f64) -> Vec2 {
        let mut total = Vec2::ZERO;
        for _ in 0..10_000 {
            now += frame;
            total += glide.coast(now, frame as f32);
            if !glide.moving() {
                break;
            }
        }
        total
    }

    #[test]
    fn a_released_drag_keeps_going_and_slows_to_a_stop() {
        let mut glide = Glide::default();
        // 10 punkter per bilde er 600 punkter i sekundet.
        let now = drag(&mut glide, vec2(10.0, 0.0), 12);
        assert_eq!(glide.coast(now, FRAME as f32), Vec2::ZERO);
        assert!(glide.moving());
        let first = glide.coast(now + FRAME, FRAME as f32);
        assert!(first.x > 8.0 && first.x < 10.0, "{first:?}");
        assert_eq!(first.y, 0.0);
        let total = first + run_out(&mut glide, now + FRAME, FRAME);
        // Farten delt på bremsingen, minus det som mangler når den stopper.
        assert!(total.x > 280.0 && total.x < 300.0, "{total:?}");
        assert!(!glide.moving());
    }

    #[test]
    fn the_distance_does_not_depend_on_the_frame_rate() {
        let mut fast = Glide::default();
        let now = drag(&mut fast, vec2(6.0, -8.0), 12);
        fast.coast(now, FRAME as f32);
        let mut slow = Glide::default();
        let now = drag(&mut slow, vec2(6.0, -8.0), 12);
        slow.coast(now, FRAME as f32);
        let a = run_out(&mut fast, now, 1.0 / 120.0);
        let b = run_out(&mut slow, now, 1.0 / 30.0);
        assert!((a - b).length() < 3.0, "{a:?} {b:?}");
    }

    #[test]
    fn a_finger_that_rests_before_it_lifts_leaves_the_map_still() {
        let mut glide = Glide::default();
        let now = drag(&mut glide, vec2(10.0, 0.0), 12);
        // Ingen bilder tegnes mens fingeren ligger stille.
        glide.coast(now + 0.3, FRAME as f32);
        assert!(!glide.moving());
    }

    #[test]
    fn a_slow_drag_does_not_glide() {
        let mut glide = Glide::default();
        let now = drag(&mut glide, vec2(0.5, 0.0), 12);
        glide.coast(now, FRAME as f32);
        assert!(!glide.moving());
    }

    #[test]
    fn a_short_flick_is_measured_over_its_own_length() {
        let mut glide = Glide::default();
        // To bilder med 20 punkter hver: 1200 punkter i sekundet.
        let now = drag(&mut glide, vec2(20.0, 0.0), 2);
        glide.coast(now, FRAME as f32);
        let step = glide.coast(now + FRAME, FRAME as f32);
        assert!(step.x > 17.0 && step.x < 20.0, "{step:?}");
    }

    #[test]
    fn catching_the_map_stops_it() {
        let mut glide = Glide::default();
        let now = drag(&mut glide, vec2(10.0, 0.0), 12);
        glide.coast(now, FRAME as f32);
        assert!(glide.moving());
        glide.stop();
        assert_eq!(glide.coast(now + FRAME, FRAME as f32), Vec2::ZERO);
        assert!(!glide.moving());
    }
}
