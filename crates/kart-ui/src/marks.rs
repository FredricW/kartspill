//! Det som beveger seg på kartet når spilleren svarer: en ring som brer seg
//! fra trykket, en prikk som spretter eller rister, og streker som vandrer
//! rundt forekomsten som er uthevet, eller langs den når den er en strek.
//!
//! Klokkene telles opp bilde for bilde, som i [`crate::motion`]. Her ligger
//! bare hva som beveger seg og hvor langt det er kommet. Flatene på kartet
//! bytter farge i [`crate::flood`], og omrisset tegnes av rendereren.

use std::f32::consts::{PI, TAU};

use egui::{Painter, Pos2, Stroke, vec2};
use kart_render::OutlineStyle;

use crate::motion::{ease_out, smooth};
use crate::theme::Palette;

/// Sekundene en flate eller prikk er rød etter et galt svar.
const FLASH: f32 = 0.7;
/// Sekundene ringen fra et trykk bruker på å bre seg og bli borte.
const PING: f32 = 0.6;
/// Sekundene en prikk rister etter et galt svar, og hvor langt til siden.
const SHAKE: f32 = 0.4;
const SHAKE_REACH: f32 = 5.0;
/// Sekundene en prikk bruker på å sprette når den er funnet.
const POP: f32 = 0.45;
/// Sekundene omrisset av en flate blusser opp når den er funnet, og bredden
/// det når. Det blusser idet fargen som brer seg fra trykket når kanten.
const PULSE: f32 = 0.9;
const PULSE_WIDTH: f32 = 2.6;
/// Sekundene de vandrende strekene bruker på å komme fram rundt en flate.
const TRACE: f32 = 0.35;
/// Strekene som vandrer rundt en flate: bredden, lengden av en strek med
/// mellomrom, og hvor mange slike de går i sekundet. Rundt svaret spilleren
/// ikke fant er de bredere og raskere enn rundt et spørsmål.
const TRACE_WIDTH: f32 = 2.4;
const TRACE_PERIOD: f32 = 13.0;
const TRACE_SPEED: f32 = 1.3;
const ASKED_WIDTH: f32 = 1.8;
const ASKED_SPEED: f32 = 0.8;
/// Ringen rundt en prikk har så mange streker, og går så mange ganger rundt
/// i sekundet.
const RING_DASHES: usize = 8;
const RING_SPEED: f32 = 0.22;
/// Bredden på strekene i ringen når kartet er zoomet ut og inn, og på kanten
/// i kortfargen på hver side av dem. Kanten skiller ringen fra grensene og
/// prikkene den går over.
const RING_WIDTH: [f32; 2] = [2.0, 3.0];
const RING_CASING: f32 = 1.5;
/// Hvor mye av kartet innenfor ringen som dekkes, så prikken står fram også
/// når andre prikker ligger tett inntil. Det gjelder når kartet er zoomet inn.
const RING_COVER: f32 = 0.6;
/// Sekundene mellom ringene som brer seg fra svaret spilleren ikke fant og
/// fra stedet det spørres om, og hvor lenge hver av dem varer.
const SONAR_EVERY: f32 = 1.7;
const ASKED_SONAR_EVERY: f32 = 2.4;
const SONAR: f32 = 1.0;
/// Sekundene kortet med svarene rører seg etter et svar.
const NUDGE: f32 = 0.34;

/// Hva et trykk eller et svar førte til.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    Right,
    Wrong,
    /// Trykket traff ingenting.
    Nothing,
}

/// Hvorfor en forekomst er uthevet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Emphasis {
    /// Spilleren skal si hva den heter.
    Asked,
    /// Spilleren fant den.
    Solved,
    /// Spilleren fant den ikke, og den vises fram.
    Revealed,
}

/// Hvordan en uthevet strek, som en jernbanelinje, tegnes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LineMark {
    /// Hvor mange ganger bredere streken er enn ellers.
    pub width: f32,
    /// Hvor langt strekene som vandrer langs den er kommet, i punkter, og
    /// hvor sterke de er fra 0 til 1. `None` når ingen vandrer.
    pub trace: Option<(f32, f32)>,
}

/// Hvor ofte skjermen må tegnes på nytt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pace {
    Still,
    /// Noe går rolig rundt og rundt.
    Slow,
    Fast,
}

struct Ping {
    /// Kartpunktet ringen brer seg fra, så den følger kartet.
    at: [f32; 2],
    verdict: Verdict,
    age: f32,
}

#[derive(Default)]
pub(crate) struct Marks {
    pings: Vec<Ping>,
    /// Forekomsten som er rød etter et galt svar, og sekundene siden.
    wrong: Option<(u32, f32)>,
    /// Forekomsten spilleren nettopp fant.
    solved: Option<(u32, f32)>,
    /// Forekomsten som vises fram fordi spilleren ikke fant den.
    revealed: Option<(u32, f32)>,
    /// Forekomsten spilleren skal si navnet på.
    asked: Option<(u32, f32)>,
    /// Hvor mye prikken til det siste svaret var vokst da svaret kom. Den kan ha
    /// vært uthevet som spørsmål, og skal ikke hoppe i størrelse.
    answered_from: f32,
    /// Det siste svaret, som kortet med svarene rører seg etter.
    nudge: Option<(Verdict, f32)>,
}

impl Marks {
    /// En ring brer seg fra kartpunktet `at`.
    pub fn ping(&mut self, at: [f32; 2], verdict: Verdict) {
        self.pings.push(Ping {
            at,
            verdict,
            age: 0.0,
        });
    }

    /// Et galt svar. `picked` er forekomsten spilleren traff eller valgte.
    pub fn wrong(&mut self, picked: Option<u32>) {
        if let Some(picked) = picked {
            self.wrong = Some((picked, 0.0));
        }
        self.nudge = Some((Verdict::Wrong, 0.0));
    }

    pub fn solve(&mut self, feature: u32) {
        self.answered_from = self.grown(feature);
        self.solved = Some((feature, 0.0));
        self.nudge = Some((Verdict::Right, 0.0));
    }

    pub fn reveal(&mut self, feature: u32) {
        self.answered_from = self.grown(feature);
        self.revealed = Some((feature, 0.0));
    }

    /// Forekomsten spilleren skal si navnet på nå, hvis noen.
    pub fn ask(&mut self, feature: Option<u32>) {
        if self.asked.map(|(asked, _)| asked) != feature {
            self.asked = feature.map(|feature| (feature, 0.0));
        }
    }

    /// Et nytt spørsmål. Det forrige svaret står ikke lenger uthevet.
    pub fn next(&mut self) {
        self.solved = None;
        self.revealed = None;
    }

    /// Lar `seconds` gå. Gir hvor ofte skjermen må tegnes, og om en
    /// forekomst nettopp sluttet å være rød.
    pub fn advance(&mut self, seconds: f32) -> (Pace, bool) {
        for ping in &mut self.pings {
            ping.age += seconds;
        }
        self.pings.retain(|ping| ping.age < PING);
        for (_, age) in [&mut self.solved, &mut self.revealed, &mut self.asked]
            .into_iter()
            .flatten()
        {
            *age += seconds;
        }
        let mut faded = false;
        if let Some((_, age)) = &mut self.wrong {
            *age += seconds;
            if *age >= FLASH {
                self.wrong = None;
                faded = true;
            }
        }
        if let Some((_, age)) = &mut self.nudge {
            *age += seconds;
            if *age >= NUDGE {
                self.nudge = None;
            }
        }
        let fast = !self.pings.is_empty()
            || self.wrong.is_some()
            || self.nudge.is_some()
            || self.solved.is_some_and(|(_, age)| age < PULSE.max(POP))
            || self.revealed.is_some_and(|(_, age)| age < TRACE)
            || self.asked.is_some_and(|(_, age)| age < TRACE);
        let pace = if fast {
            Pace::Fast
        } else if self.revealed.is_some() || self.asked.is_some() {
            Pace::Slow
        } else {
            Pace::Still
        };
        (pace, faded)
    }

    /// Forekomsten som er rød etter et galt svar.
    pub fn flashing(&self) -> Option<u32> {
        self.wrong.map(|(feature, _)| feature)
    }

    /// Forekomsten som er uthevet, hvorfor, og sekundene den har vært det.
    pub fn emphasis(&self) -> Option<(u32, Emphasis, f32)> {
        let pulse = self.solved.filter(|(_, age)| *age < PULSE);
        None.or(pulse.map(|(feature, age)| (feature, Emphasis::Solved, age)))
            .or(self
                .revealed
                .map(|(feature, age)| (feature, Emphasis::Revealed, age)))
            .or(self
                .asked
                .map(|(feature, age)| (feature, Emphasis::Asked, age)))
    }

    /// Sekundene siden spilleren fikk svaret på `feature`, så lenge det er
    /// det siste svaret.
    pub fn answered(&self, feature: u32) -> Option<f32> {
        [self.solved, self.revealed]
            .into_iter()
            .flatten()
            .find(|(answered, _)| *answered == feature)
            .map(|(_, age)| age)
    }

    /// Sekundene siden det siste svaret.
    pub fn last_answer(&self) -> Option<f32> {
        [self.solved, self.revealed]
            .into_iter()
            .flatten()
            .map(|(_, age)| age)
            .reduce(f32::min)
    }

    /// Hvor langt til siden prikken til `feature` står mens den rister.
    pub fn shift(&self, feature: u32) -> f32 {
        match self.wrong {
            Some((wrong, age)) if wrong == feature && age < SHAKE => {
                SHAKE_REACH * (1.0 - age / SHAKE) * (age * 42.0).sin()
            }
            _ => 0.0,
        }
    }

    /// Hvor mye større prikken til `feature` er mens den spretter.
    pub fn swell(&self, feature: u32) -> f32 {
        match self.solved {
            Some((solved, age)) if solved == feature && age < POP => {
                1.0 + 0.8 * (PI * age / POP).sin()
            }
            _ => 1.0,
        }
    }

    /// Hvor mye prikken til `feature` er vokst fordi den er uthevet, der 1 er
    /// helt. Den vokser når den blir spurt om eller vist fram, og går tilbake
    /// når spilleren har funnet den.
    pub fn grown(&self, feature: u32) -> f32 {
        let of = |mark: Option<(u32, f32)>| {
            mark.filter(|(marked, _)| *marked == feature)
                .map(|(_, age)| age)
        };
        let (from, to, t) = if let Some(age) = of(self.solved) {
            (self.answered_from, 0.0, age / POP)
        } else if let Some(age) = of(self.revealed) {
            (self.answered_from, 1.0, age / TRACE)
        } else if let Some(age) = of(self.asked) {
            (0.0, 1.0, age / TRACE)
        } else {
            return 0.0;
        };
        from + (to - from) * ease_out(t)
    }

    /// Forekomsten som er markert på kartet, og hvorfor. Et riktig svar står
    /// til neste spørsmål. `None` så lenge spilleren leter etter den, så det
    /// som tegnes etter dette, røper ikke svaret.
    pub fn marked(&self) -> Option<(u32, Emphasis)> {
        let because = |mark: Option<(u32, f32)>, emphasis| mark.map(|(at, _)| (at, emphasis));
        because(self.asked, Emphasis::Asked)
            .or(because(self.revealed, Emphasis::Revealed))
            .or(because(self.solved, Emphasis::Solved))
    }

    /// Om `feature` skal ligge øverst, så ingen prikk ved siden av dekker
    /// den.
    pub fn on_top(&self, feature: u32) -> bool {
        [self.wrong, self.solved, self.revealed, self.asked]
            .into_iter()
            .flatten()
            .any(|(marked, _)| marked == feature)
    }

    /// Hvordan streken til `feature` tegnes mens den er uthevet: den blusser
    /// opp når den er funnet, og har streker som vandrer langs seg når den
    /// er spurt om eller vises fram. `None` når den ikke er uthevet.
    pub fn line(&self, feature: u32) -> Option<LineMark> {
        let (emphasised, emphasis, age) = self.emphasis()?;
        if emphasised != feature {
            return None;
        }
        Some(match emphasis {
            Emphasis::Solved => LineMark {
                width: 1.0 + 1.2 * pulse(age / PULSE),
                trace: None,
            },
            Emphasis::Revealed | Emphasis::Asked => {
                let speed = match emphasis {
                    Emphasis::Asked => ASKED_SPEED,
                    _ => TRACE_SPEED,
                };
                let shown = ease_out(age / TRACE);
                LineMark {
                    width: 1.0 + 0.8 * shown,
                    trace: Some(((age * speed * TRACE_PERIOD) % TRACE_PERIOD, shown)),
                }
            }
        })
    }

    /// Hvor langt navnelappen til `feature` er kommet fram, fra 0 til 1.
    pub fn arrived(&self, feature: u32) -> f32 {
        self.answered(feature)
            .map_or(1.0, |age| smooth(0.12, 0.4, age))
    }

    /// Hvor langt til siden og nedover kortet med svarene står. Det rister
    /// etter et galt svar og hopper etter et riktig.
    pub fn nudge(&self) -> egui::Vec2 {
        match self.nudge {
            Some((Verdict::Wrong, age)) => {
                vec2(6.0 * (1.0 - age / NUDGE) * (age * 44.0).sin(), 0.0)
            }
            Some((Verdict::Right, age)) => vec2(0.0, -4.0 * (PI * age / NUDGE).sin()),
            _ => egui::Vec2::ZERO,
        }
    }

    /// Hvordan omrisset rundt den uthevede forekomsten tegnes. `presence` er
    /// hvor mye av spillskjermen som er kommet fram.
    pub fn outline(&self, palette: &Palette, presence: f32) -> OutlineStyle {
        let Some((_, emphasis, age)) = self.emphasis() else {
            return OutlineStyle::NONE;
        };
        let shown = smooth(0.8, 1.0, presence);
        let style = match emphasis {
            // Kanten blusser opp og tynnes ut igjen.
            Emphasis::Solved => OutlineStyle {
                width: PULSE_WIDTH * pulse(age / PULSE),
                dash: 1.0,
                ..OutlineStyle::NONE
            },
            Emphasis::Revealed | Emphasis::Asked => {
                let (width, speed) = match emphasis {
                    Emphasis::Asked => (ASKED_WIDTH, ASKED_SPEED),
                    _ => (TRACE_WIDTH, TRACE_SPEED),
                };
                OutlineStyle {
                    width: width * ease_out(age / TRACE),
                    period: TRACE_PERIOD,
                    dash: 0.5,
                    phase: age * speed,
                    ..OutlineStyle::NONE
                }
            }
        };
        OutlineStyle {
            color: palette.trace,
            width: style.width * shown,
            ..style
        }
    }

    /// Ringene som brer seg fra trykkene. `place` gir skjermpunktet til et
    /// kartpunkt.
    pub fn pings(&self, painter: &Painter, place: impl Fn([f32; 2]) -> Pos2, palette: &Palette) {
        for ping in &self.pings {
            let center = place(ping.at);
            let t = ping.age / PING;
            let out = ease_out(t);
            let color = match ping.verdict {
                Verdict::Right => palette.good,
                Verdict::Wrong => palette.bad,
                Verdict::Nothing => palette.ink_soft,
            }
            .gamma_multiply((1.0 - t).powf(1.5));
            painter.circle_stroke(center, 5.0 + 24.0 * out, Stroke::new(2.4 - 1.6 * t, color));
            match ping.verdict {
                // Korte streker som spruter utover.
                Verdict::Right => {
                    let (from, length) = (11.0 + 24.0 * out, 7.0 * (1.0 - t));
                    for spoke in 0..8 {
                        let direction = egui::Vec2::angled(TAU * (spoke as f32 + 0.5) / 8.0);
                        painter.line_segment(
                            [
                                center + direction * from,
                                center + direction * (from + length),
                            ],
                            Stroke::new(1.8, color),
                        );
                    }
                }
                // Et kryss der trykket traff.
                Verdict::Wrong => {
                    let arm = 3.5 + 2.5 * ease_out(t * 3.0);
                    for arm in [vec2(arm, arm), vec2(arm, -arm)] {
                        painter.line_segment([center - arm, center + arm], Stroke::new(2.0, color));
                    }
                }
                Verdict::Nothing => {}
            }
        }
    }

    /// Ringen som går rundt prikken til `feature` når den er uthevet, og
    /// ringene som brer seg fra den. `near` er hvor langt kartet er zoomet
    /// inn, fra 0 til 1: da er ringen tykkere, og kartet innenfor den dempes.
    /// En liten flate ligger selv innenfor ringen, og har alltid 0. Gir
    /// `false` når forekomsten ikke er uthevet og skal ha ringen sin som før.
    pub fn ring(
        &self,
        painter: &Painter,
        feature: u32,
        center: Pos2,
        radius: f32,
        near: f32,
        palette: &Palette,
    ) -> bool {
        let (emphasis, age) = match (self.revealed, self.asked) {
            (Some((revealed, age)), _) if revealed == feature => (Emphasis::Revealed, age),
            (_, Some((asked, age))) if asked == feature => (Emphasis::Asked, age),
            _ => return false,
        };
        let (color, every) = match emphasis {
            Emphasis::Revealed => (palette.bad, SONAR_EVERY),
            _ => (palette.spot, ASKED_SONAR_EVERY),
        };
        let shown = ease_out(age / TRACE);
        if near > 0.0 {
            painter.circle_filled(
                center,
                radius,
                palette.card.gamma_multiply(RING_COVER * near * shown),
            );
        }
        let t = (age % every) / SONAR;
        if t < 1.0 {
            painter.circle_stroke(
                center,
                radius + 24.0 * ease_out(t),
                Stroke::new(2.0, color.gamma_multiply((1.0 - t) * (1.0 - t))),
            );
        }
        // Ringen kommer utenfra og legger seg rundt prikken.
        let radius = radius + 9.0 * (1.0 - shown);
        // egui legger streken utenfor radien.
        let width = egui::lerp(RING_WIDTH[0]..=RING_WIDTH[1], near);
        let casing = width + 2.0 * RING_CASING;
        painter.circle_stroke(
            center,
            radius - casing / 2.0,
            Stroke::new(casing, palette.card.gamma_multiply(shown)),
        );
        dashed_ring(
            painter,
            center,
            radius,
            Stroke::new(width, color),
            age * RING_SPEED,
        );
        true
    }
}

/// Hvor bredt omrisset er på veien fra 0 til 1 gjennom et bluss: det kommer
/// fort og går rolig.
fn pulse(t: f32) -> f32 {
    smooth(0.12, 0.38, t) * (1.0 - smooth(0.45, 1.0, t))
}

/// En ring av streker, dreid `turn` ganger rundt.
fn dashed_ring(painter: &Painter, center: Pos2, radius: f32, stroke: Stroke, turn: f32) {
    /// Punktene i hver strek.
    const STEPS: usize = 5;
    let sector = TAU / RING_DASHES as f32;
    for dash in 0..RING_DASHES {
        let from = TAU * turn + sector * dash as f32;
        let points: Vec<Pos2> = (0..=STEPS)
            .map(|step| {
                let angle = from + sector * 0.55 * step as f32 / STEPS as f32;
                center + egui::Vec2::angled(angle) * radius
            })
            .collect();
        painter.add(egui::Shape::line(points, stroke));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::DARK;

    #[test]
    fn nothing_moves_until_something_happens() {
        let mut marks = Marks::default();
        assert_eq!(marks.advance(0.1), (Pace::Still, false));
        assert_eq!(marks.emphasis(), None);
        assert_eq!(marks.outline(&DARK, 1.0), OutlineStyle::NONE);
    }

    #[test]
    fn a_wrong_answer_is_red_for_a_while_and_says_when_it_is_over() {
        let mut marks = Marks::default();
        marks.wrong(Some(3));
        assert_eq!(marks.flashing(), Some(3));
        assert_eq!(marks.advance(0.1), (Pace::Fast, false));
        assert_ne!(marks.nudge(), egui::Vec2::ZERO);
        assert_ne!(marks.shift(3), 0.0);
        assert_eq!(marks.advance(FLASH), (Pace::Still, true));
        assert_eq!(marks.flashing(), None);
        assert_eq!(marks.shift(3), 0.0);
    }

    #[test]
    fn a_line_flares_when_found_and_has_dashes_wandering_when_asked() {
        let mut marks = Marks::default();
        assert_eq!(marks.line(2), None);
        marks.ask(Some(2));
        marks.advance(TRACE);
        let asked = marks.line(2).unwrap();
        assert_eq!(asked.width, 1.8);
        let (first, shown) = asked.trace.unwrap();
        assert_eq!(shown, 1.0);
        marks.advance(0.1);
        assert_ne!(marks.line(2).unwrap().trace.unwrap().0, first);
        // Bare den uthevede streken tegnes annerledes.
        assert_eq!(marks.line(3), None);
        marks.solve(2);
        marks.advance(PULSE * 0.4);
        let found = marks.line(2).unwrap();
        assert_eq!((found.width, found.trace), (2.2, None));
    }

    #[test]
    fn the_outline_of_a_found_flat_flares_and_thins_away() {
        let mut marks = Marks::default();
        marks.solve(7);
        assert_eq!(marks.outline(&DARK, 1.0).width, 0.0);
        marks.advance(PULSE * 0.4);
        let wide = marks.outline(&DARK, 1.0);
        assert_eq!((wide.width, wide.dash), (PULSE_WIDTH, 1.0));
        marks.advance(PULSE * 0.3);
        let thinner = marks.outline(&DARK, 1.0).width;
        assert!(thinner > 0.0 && thinner < PULSE_WIDTH);
        marks.advance(PULSE);
        assert_eq!(marks.emphasis(), None);
        // Navnelappen har kommet fram, og blir stående.
        assert_eq!(marks.arrived(7), 1.0);
    }

    #[test]
    fn a_marked_dot_is_larger_and_lies_on_top() {
        let mut marks = Marks::default();
        assert_eq!((marks.grown(5), marks.on_top(5)), (0.0, false));
        marks.ask(Some(5));
        marks.advance(TRACE);
        assert_eq!((marks.grown(5), marks.on_top(5)), (1.0, true));
        assert_eq!((marks.grown(6), marks.on_top(6)), (0.0, false));
        // Svaret begynner der spørsmålet slapp, og prikken går rolig tilbake.
        marks.solve(5);
        marks.ask(None);
        assert_eq!(marks.grown(5), 1.0);
        marks.advance(POP);
        assert_eq!((marks.grown(5), marks.on_top(5)), (0.0, true));
        marks.next();
        // Et sted som ikke var uthevet, vokser når det vises fram.
        marks.reveal(6);
        assert_eq!(marks.grown(6), 0.0);
        marks.advance(TRACE);
        assert_eq!(marks.grown(6), 1.0);
    }

    #[test]
    fn a_place_is_marked_only_when_asked_about_or_answered() {
        let mut marks = Marks::default();
        // Et galt trykk røper ikke hvor stedet er.
        marks.wrong(Some(1));
        assert_eq!(marks.marked(), None);
        marks.solve(2);
        marks.advance(PULSE * 2.0);
        assert_eq!(marks.marked(), Some((2, Emphasis::Solved)));
        marks.next();
        assert_eq!(marks.marked(), None);
        marks.ask(Some(3));
        assert_eq!(marks.marked(), Some((3, Emphasis::Asked)));
        marks.reveal(3);
        marks.ask(None);
        assert_eq!(marks.marked(), Some((3, Emphasis::Revealed)));
    }

    #[test]
    fn dashes_walk_around_the_answer_until_the_next_question() {
        let mut marks = Marks::default();
        marks.reveal(2);
        marks.advance(1.0);
        let early = marks.outline(&DARK, 1.0);
        assert_eq!(marks.advance(1.0), (Pace::Slow, false));
        let later = marks.outline(&DARK, 1.0);
        assert_eq!(early.width, TRACE_WIDTH);
        assert!(early.dash < 1.0);
        assert!(later.phase > early.phase);
        // Skjermen er på vei ut, og omrisset går med.
        assert_eq!(marks.outline(&DARK, 0.5).width, 0.0);
        marks.next();
        assert_eq!(marks.emphasis(), None);
    }

    #[test]
    fn the_answer_takes_over_from_the_question() {
        let mut marks = Marks::default();
        marks.ask(Some(4));
        marks.advance(5.0);
        // Samme spørsmål begynner ikke på nytt.
        marks.ask(Some(4));
        assert_eq!(marks.emphasis(), Some((4, Emphasis::Asked, 5.0)));
        marks.reveal(4);
        assert_eq!(marks.emphasis(), Some((4, Emphasis::Revealed, 0.0)));
        marks.ask(None);
        marks.next();
        assert_eq!(marks.emphasis(), None);
    }
}
