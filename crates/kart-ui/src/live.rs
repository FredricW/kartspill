//! «Underveis»: en reise med den virkelige posisjonen. Før runden kan begynne, må appen
//! vite hvor på reisen spilleren er og hvilken vei det går. Denne siden står
//! mens den finner det ut.

use egui::vec2;
use kart_core::journey::{Journey, Located, Locator};
use kart_core::projection::Projection;

use crate::motion::Entrance;
use crate::text::Lang;
use crate::theme::{self, Palette};
use crate::{Round, brand};

/// Posisjoner som er mindre nøyaktige enn dette, i meter, brukes ikke. Den
/// første posisjonen kommer ofte fra mobilnettet og kan være kilometer unna.
pub(crate) const WORST_ACCURACY: f32 = 300.0;

/// En posisjon fra enheten.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Position {
    /// Lengde- og breddegrad.
    pub geo: [f64; 2],
    /// Meter.
    pub accuracy: f32,
    /// Teller opp for hver posisjon, så samme posisjon ikke brukes to ganger.
    pub number: u64,
}

/// Hva appen vet om posisjonen til enheten.
#[derive(Default)]
pub(crate) struct Device {
    /// Plattformen kan gi posisjonen.
    pub offered: bool,
    /// Spilleren eller plattformen sa nei.
    pub denied: bool,
    pub last: Option<Position>,
}

pub(crate) struct Locating {
    pub round: Round,
    /// Navnet på banen eller ruten, til meldingene.
    name: String,
    locator: Locator,
    projection: Projection,
    status: Option<Located>,
    /// Den siste posisjonen som er brukt.
    used: u64,
    waited: f32,
}

/// Hva som skjer etter et bilde av siden.
pub(crate) enum Step {
    Wait,
    Cancel,
    /// Reisen herfra er funnet. Runden kan begynne.
    Ready(Journey),
}

impl Locating {
    pub fn new(round: Round, name: String, journey: Journey, projection: Projection) -> Self {
        Self {
            round,
            name,
            locator: Locator::new(journey),
            projection,
            status: None,
            used: 0,
            waited: 0.0,
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, device: &Device, lang: Lang, dt: f32) -> Step {
        self.waited += dt;
        if let Some(position) = device.last
            && position.number != self.used
            && position.accuracy <= WORST_ACCURACY
        {
            self.used = position.number;
            let at = self.projection.to_map(position.geo[0], position.geo[1]);
            match self.locator.feed(at) {
                Located::Ready(journey) => return Step::Ready(journey),
                status => self.status = Some(status),
            }
        }
        let palette = theme::palette(ui.ctx());
        let text = self.message(device, lang);
        if self.page(ui, palette, lang, &text) {
            Step::Cancel
        } else {
            Step::Wait
        }
    }

    fn message(&self, device: &Device, lang: Lang) -> String {
        if device.denied {
            return lang
                .pick(
                    "Appen får ikke bruke posisjonen din. Slå det på i innstillingene og prøv igjen.",
                    "The app may not use your location. Turn it on in the settings and try again.",
                )
                .to_string();
        }
        match &self.status {
            None => lang
                .pick("Finner posisjonen din …", "Finding your location …")
                .to_string(),
            Some(Located::Away(meters)) => format!(
                "{} {} {} {}.",
                lang.pick("Du er", "You are"),
                crate::game::distance(meters.round() as u32, lang),
                lang.pick("fra", "from"),
                self.name
            ),
            Some(Located::Still) => lang
                .pick(
                    "Du er på reisen. Når du er i bevegelse, ser jeg hvilken vei det går.",
                    "You are on the journey. Once you are moving, I can tell which way you are going.",
                )
                .to_string(),
            Some(Located::Past) => lang
                .pick(
                    "Du er forbi det siste stoppet. Det er ikke noe neste å gjette.",
                    "You are past the last stop. There is nothing next to guess.",
                )
                .to_string(),
            Some(Located::Ready(_)) => String::new(),
        }
    }

    /// Merket som dreier, meldingen og en vei tilbake. Gir `true` når
    /// spilleren avbryter.
    fn page(&self, ui: &mut egui::Ui, palette: &Palette, lang: Lang, text: &str) -> bool {
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, palette.bg);
        let safe = ui.ctx().content_rect().intersect(full);
        let width = (safe.width() - 32.0).min(320.0);
        let radius = (safe.width().min(safe.height()) * 0.12).clamp(32.0, 56.0);
        let top = safe.center().y - radius - safe.height() * 0.1;
        let rect = egui::Rect::from_min_max(
            egui::pos2(safe.center().x - width / 2.0, top),
            egui::pos2(safe.center().x + width / 2.0, safe.max.y - 8.0),
        );
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        Entrance::of(ui.ctx()).apply(&mut child, rect.top());
        let mut cancel = false;
        child.vertical_centered(|ui| {
            let (mark, _) =
                ui.allocate_exact_size(vec2(2.0 * radius, 2.0 * radius), egui::Sense::hover());
            brand::waiting(ui.painter(), mark.center(), radius, palette, self.waited);
            ui.add_space(20.0);
            ui.label(egui::RichText::new(self.name.to_uppercase()).strong());
            ui.add_space(6.0);
            ui.label(egui::RichText::new(text).color(palette.ink_soft));
            ui.add_space(16.0);
            let size = vec2(ui.available_width(), theme::TOUCH + 4.0);
            cancel = ui
                .add(egui::Button::new(lang.pick("AVBRYT", "CANCEL")).min_size(size))
                .clicked();
        });
        cancel |= ui.input(|input| input.key_pressed(egui::Key::Escape));
        ui.ctx().request_repaint();
        cancel
    }
}
