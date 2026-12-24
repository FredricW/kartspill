//! Bevegelse i grensesnittet: hvordan en side kommer fram og går ut.
//!
//! En side kommer nedenfra og blir tydelig, øverst først, så innholdet
//! ruller fram nedover skjermen. Den går ut ved å svinne hen på stedet.
//! Klokkene telles opp bilde for bilde med en øvre grense, så et bilde som
//! bruker lang tid ikke hopper over bevegelsen.
//!
//! Et ark glir opp fra kanten nederst og ned igjen, over en side som står.

use egui::{Painter, Rect, vec2};

/// Sekundene en side bruker på å svinne hen før den neste kommer.
pub(crate) const OUT: f32 = 0.12;
/// Sekundene ett element bruker på å komme fram.
const IN: f32 = 0.26;
/// Så mye senere begynner det som står nederst på skjermen.
const CASCADE: f32 = 0.22;
/// Så langt under plassen sin begynner et element, i skjermpunkter.
const RISE: f32 = 14.0;
/// Det lengste ett bilde får flytte klokkene.
const LONGEST_FRAME: f32 = 0.05;

/// Sekundene siden forrige bilde, slik bevegelsene teller dem.
pub(crate) fn dt(ctx: &egui::Context) -> f32 {
    ctx.input(|input| input.stable_dt.min(LONGEST_FRAME))
}

/// Bremser inn mot målet.
pub(crate) fn ease_out(t: f32) -> f32 {
    let left = 1.0 - t.clamp(0.0, 1.0);
    1.0 - left * left * left
}

/// Begynner og slutter rolig. Gir 0 før `from` og 1 etter `to`.
pub(crate) fn smooth(from: f32, to: f32, value: f32) -> f32 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Hvor siden er i å komme fram eller gå ut. `App` legger den i konteksten
/// hvert bilde, og sidene leser den der.
#[derive(Clone, Copy)]
pub(crate) struct Entrance {
    /// Sekunder siden siden begynte å komme fram.
    pub shown: f32,
    /// Hvor mye som er igjen av en side på vei ut. 1 ellers.
    pub left: f32,
    /// Siden tar ikke imot trykk, som under åpningen.
    pub locked: bool,
    /// Toppen og høyden av skjermen, som rekkefølgen regnes etter.
    pub top: f32,
    pub height: f32,
}

impl Default for Entrance {
    fn default() -> Self {
        Self {
            shown: f32::INFINITY,
            left: 1.0,
            locked: false,
            top: 0.0,
            height: 1.0,
        }
    }
}

impl Entrance {
    /// Den som gjelder dette bildet.
    pub fn of(ctx: &egui::Context) -> Self {
        ctx.data(|data| data.get_temp(egui::Id::NULL))
            .unwrap_or_default()
    }

    pub fn publish(self, ctx: &egui::Context) {
        ctx.data_mut(|data| data.insert_temp(egui::Id::NULL, self));
    }

    /// Om noe på siden fortsatt er i bevegelse.
    pub fn moving(&self) -> bool {
        self.shown < IN + CASCADE || self.left < 1.0
    }

    /// Hvor langt det som står i høyden `y` er kommet, fra 0 til 1.
    fn progress(&self, y: f32) -> f32 {
        let down = ((y - self.top) / self.height.max(1.0)).clamp(0.0, 1.0);
        ease_out((self.shown - down * CASCADE) / IN)
    }

    /// Hvor tydelig det som står i høyden `y` er.
    fn opacity(&self, y: f32) -> f32 {
        self.progress(y) * self.left
    }

    /// Hvor langt under plassen sin toppen av siden står.
    pub fn rise(&self) -> f32 {
        RISE * (1.0 - self.progress(self.top))
    }

    /// Gjør `ui` klar for en del av siden som begynner i høyden `y`.
    pub fn apply(&self, ui: &mut egui::Ui, y: f32) {
        ui.set_opacity(self.opacity(y));
        if self.locked {
            ui.disable();
        }
    }
}

/// Sekundene et ark bruker på å gli opp.
const SHEET_IN: f32 = 0.3;
/// Sekundene et ark bruker på å gli ned igjen.
const SHEET_OUT: f32 = 0.2;

/// Hvor et ark er på vei opp eller ned.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Slide {
    /// Sekunder siden arket begynte å gli den veien det går nå.
    clock: f32,
    /// Hvor mye av arket som var oppe da det begynte å gå ned.
    leaving: Option<f32>,
}

impl Slide {
    pub fn advance(&mut self, dt: f32) {
        self.clock += dt;
    }

    /// Arket har ikke begynt å gli ennå.
    pub fn fresh(&self) -> bool {
        self.clock == 0.0 && !self.leaving()
    }

    /// Sender arket ned fra der det står. Er det alt på vei ned, fortsetter
    /// det.
    pub fn leave(&mut self) {
        if self.leaving.is_none() {
            self.leaving = Some(self.up());
            self.clock = 0.0;
        }
    }

    pub fn leaving(&self) -> bool {
        self.leaving.is_some()
    }

    /// Hvor mye av arket som er oppe, fra 0 til 1.
    pub fn up(&self) -> f32 {
        match self.leaving {
            Some(from) => from * (1.0 - smooth(0.0, SHEET_OUT, self.clock)),
            None => ease_out(self.clock / SHEET_IN),
        }
    }

    pub fn moving(&self) -> bool {
        self.leaving() || self.clock < SHEET_IN
    }

    /// Arket er nede og kan tas bort.
    pub fn gone(&self) -> bool {
        self.leaving() && self.clock >= SHEET_OUT
    }
}

/// Innhold som kommer fram etter hvor langt ned på siden det står.
pub(crate) fn cascade<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let entrance = Entrance::of(ui.ctx());
    if !entrance.moving() {
        return add(ui);
    }
    ui.scope(|ui| {
        ui.set_opacity(entrance.opacity(ui.cursor().top()));
        add(ui)
    })
    .inner
}

/// Maleren og plassen til et kort som står i `rect`. Kortet kommer fram
/// etter hvor langt ned det står, litt under plassen sin.
pub(crate) fn card(ui: &egui::Ui, rect: Rect) -> (Painter, Rect) {
    let entrance = Entrance::of(ui.ctx());
    let mut painter = ui.painter().clone();
    if !entrance.moving() {
        return (painter, rect);
    }
    painter.set_opacity(entrance.opacity(rect.top()));
    // Kolonnen kortet står i har alt flyttet seg like langt som toppen.
    let behind = entrance.progress(entrance.top) - entrance.progress(rect.top());
    (painter, rect.translate(vec2(0.0, RISE * behind)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entrance(shown: f32) -> Entrance {
        Entrance {
            shown,
            left: 1.0,
            locked: false,
            top: 0.0,
            height: 800.0,
        }
    }

    #[test]
    fn the_top_of_a_page_arrives_before_the_bottom() {
        let early = entrance(0.1);
        assert!(early.opacity(0.0) > early.opacity(800.0));
        assert!(early.rise() > 0.0);
        assert!(early.moving());
    }

    #[test]
    fn a_page_comes_to_rest() {
        let done = entrance(IN + CASCADE);
        assert!(!done.moving());
        assert_eq!(done.opacity(800.0), 1.0);
        assert_eq!(done.rise(), 0.0);
        // En side som ikke er på vei noe sted, står stille.
        assert!(!Entrance::default().moving());
    }

    #[test]
    fn a_sheet_turns_around_where_it_is() {
        let mut slide = Slide::default();
        assert_eq!(slide.up(), 0.0);
        slide.advance(SHEET_IN / 4.0);
        let before = slide.up();
        assert!(before > 0.0 && before < 1.0);
        slide.leave();
        assert_eq!(slide.up(), before);
        // Et trykk til begynner ikke på nytt.
        slide.advance(SHEET_OUT / 2.0);
        slide.leave();
        assert!(slide.up() < before && !slide.gone());
        slide.advance(SHEET_OUT);
        assert!(slide.gone() && slide.up() == 0.0);
    }

    #[test]
    fn a_page_on_its_way_out_fades_everywhere() {
        let leaving = Entrance {
            left: 0.25,
            ..Entrance::default()
        };
        assert!(leaving.moving());
        assert_eq!(leaving.opacity(0.0), 0.25);
        assert_eq!(leaving.opacity(800.0), 0.25);
    }
}
