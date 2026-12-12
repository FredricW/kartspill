//! Merket og navnet, og åpningen der de tegnes opp før forsiden kommer.
//!
//! Merket er en klode med gradnett der én rute er valgt, som et svar på
//! kartet. I åpningen står merket stort midt på skjermen: omrisset trekkes
//! opp, kloden dreier til ruten kommer fram, og navnet skrives under. Så
//! flytter de seg opp til plassen sin øverst på forsiden.

use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::Arc;

use egui::emath::TSTransform;
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId, Mesh, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};

use crate::motion::{ease_out, smooth};
use crate::theme::{self, Palette};

/// Navnet på spillet, slik det står i merket.
pub const NAME: &str = "STEDSANS";

/// Merket på forsiden: bredden på kloden, avstanden til navnet og skriften.
const MARK: f32 = 30.0;
const GAP: f32 = 10.0;
const TEXT: f32 = 22.0;
const SPACING: f32 = 2.0;
/// Radien til kloden i ikonet, som andel av bredden.
const ICON: f32 = 0.34;
/// Hvor mye større navnet er i åpningen, og avstanden fra kloden ned til det.
const HERO_TEXT: f32 = 1.5;
const HERO_GAP: f32 = 30.0;

/// Tidslinjen i åpningen, i sekunder: når hver del begynner og er ferdig.
const OUTLINE: [f32; 2] = [0.0, 0.55];
const LINES: [f32; 2] = [0.1, 0.75];
const TURN: [f32; 2] = [0.0, 1.25];
const CELL: [f32; 2] = [0.6, 0.9];
const PULSE: [f32; 2] = [0.7, 1.2];
const WORD: [f32; 2] = [0.55, 1.05];
const FLY: [f32; 2] = [1.3, 1.75];
/// Forsiden kommer når merket er nesten oppe, så de ikke ligger oppå
/// hverandre på veien.
const REVEAL: f32 = 1.66;
/// Så langt dreier kloden før den faller til ro, i radianer.
const TURNED: f32 = 2.2;

/// Kloden ses litt ovenfra: breddegraden midt i merket, i radianer.
const TILT: f32 = 0.44;
/// Lengdegraden midt i merket når kloden står stille.
const REST: f32 = 0.26;
/// Avstanden mellom strekene i gradnettet, og mellom punktene langs dem.
const GRID: f32 = TAU / 12.0;
const STEP: f32 = TAU / 72.0;

/// Farten kloden dreier med mens noe hentes, i radianer per sekund.
/// Lastesiden på web, `platforms/web/index.html`, tegner det samme merket
/// med samme fart.
pub(crate) const SPIN: f32 = 1.2;
/// Det korteste kloden dreier fra lastesiden slipper den til den står
/// stille, i radianer.
const SETTLE: f32 = 0.5;

/// Åpningen: sekundene siden den begynte.
#[derive(Clone, Copy, Default)]
pub(crate) struct Opening {
    at: f32,
    /// Satt når en lasteside har tegnet merket før appen startet.
    carried: Option<Carried>,
}

/// Merket slik lastesiden ga det fra seg.
#[derive(Clone, Copy)]
struct Carried {
    /// Sekundene merket har vært framme. Omrisset og gradnettet følger
    /// denne klokken, så de fortsetter der de var.
    drawn: f32,
    /// Hvor langt kloden hadde igjen å dreie, og når i åpningen det var.
    turn: f32,
    since: f32,
}

impl Opening {
    /// En åpning som fortsetter der lastesiden slapp. `shown` er sekundene
    /// lastesiden har vist merket, og `turn` hvor langt kloden er dreid.
    ///
    /// Kloden bremser jevnt fra farten den hadde, og faller til ro når
    /// ruten skal fram. Gradnettet er likt for hver [`GRID`] kloden dreier,
    /// så den kan stanse i hvilestillingen uansett hvor den var.
    pub fn carried(shown: f32, turn: f32) -> Self {
        let phase = turn.rem_euclid(GRID);
        let left = phase + GRID * ((SETTLE - phase) / GRID).ceil().max(0.0);
        // Jevn bremsing fra farten `SPIN` rekker `left` på denne tiden.
        let seconds = 2.0 * left / SPIN;
        let since = TURN[1] - seconds;
        Self {
            at: since,
            carried: Some(Carried {
                drawn: shown,
                turn: left,
                since,
            }),
        }
    }

    /// Flytter åpningen `dt` sekunder fram. Med `skip` går den rett til der
    /// forsiden kommer.
    pub fn advance(&mut self, dt: f32, skip: bool) {
        self.at += dt;
        if let Some(carried) = &mut self.carried {
            carried.drawn += dt;
        }
        if skip {
            self.at = self.at.max(FLY[0]);
            if let Some(carried) = &mut self.carried {
                carried.drawn = carried.drawn.max(FLY[0]);
            }
        }
    }

    /// Om forsiden er på vei fram.
    pub fn revealing(&self) -> bool {
        self.at >= REVEAL
    }

    pub fn done(&self) -> bool {
        self.at >= FLY[1]
    }

    fn pose(&self) -> Pose {
        let part = |[from, to]: [f32; 2]| ((self.at - from) / (to - from)).clamp(0.0, 1.0);
        let (outline, lines, turn) = match self.carried {
            Some(carried) => {
                let left = 1.0 - part([carried.since, TURN[1]]);
                (
                    drawn(carried.drawn).0,
                    drawn(carried.drawn).1,
                    carried.turn * left * left,
                )
            }
            None => (
                drawn(self.at).0,
                drawn(self.at).1,
                TURNED * (1.0 - ease_out(part(TURN))),
            ),
        };
        Pose {
            outline,
            lines,
            turn,
            cell: smooth(0.0, 1.0, part(CELL)),
            pulse: part(PULSE),
        }
    }
}

/// Hvor langt omrisset er trukket opp og hvor tydelig gradnettet er når
/// merket har vært framme i `seconds`.
fn drawn(seconds: f32) -> (f32, f32) {
    let part = |[from, to]: [f32; 2]| ((seconds - from) / (to - from)).clamp(0.0, 1.0);
    (ease_out(part(OUTLINE)), smooth(0.0, 1.0, part(LINES)))
}

/// Hvor langt merket er tegnet opp.
#[derive(Clone, Copy)]
struct Pose {
    /// Andelen av omrisset som er trukket opp.
    outline: f32,
    /// Hvor tydelig gradnettet er.
    lines: f32,
    /// Hvor langt kloden er dreid bort fra hvilestillingen, i radianer.
    turn: f32,
    /// Hvor tydelig den valgte ruten er.
    cell: f32,
    /// Ringen som går ut fra ruten når den velges: 0 er ny, 1 er borte.
    pulse: f32,
}

const DRAWN: Pose = Pose {
    outline: 1.0,
    lines: 1.0,
    turn: 0.0,
    cell: 1.0,
    pulse: 1.0,
};

/// Plassen merket og navnet tar øverst på forsiden.
pub(crate) fn size(ui: &egui::Ui) -> egui::Vec2 {
    let word = wordmark(ui.painter(), TEXT, Color32::PLACEHOLDER, 1.0);
    vec2(MARK + GAP + word.size().x - SPACING, theme::TOUCH)
}

/// Tegner merket og navnet. `slot` er plassen deres øverst på forsiden. Under
/// åpningen står de midt på skjermen og flytter seg dit til slutt.
pub(crate) fn show(ui: &egui::Ui, slot: Rect, palette: &Palette, opening: Option<&Opening>) {
    let home_center = pos2(slot.left() + MARK / 2.0, slot.center().y);
    let Some(opening) = opening else {
        let painter = ui.painter();
        mark(painter, home_center, MARK / 2.0, palette, DRAWN);
        let word = wordmark(painter, TEXT, palette.ink, 1.0);
        let at = pos2(
            slot.left() + MARK + GAP,
            slot.center().y - word.size().y / 2.0,
        );
        painter.galley(at, word, palette.ink);
        return;
    };

    // Åpningen ligger over forsiden, som ruller fram under den.
    let screen = ui.ctx().content_rect();
    let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("opening"));
    let painter = ui.ctx().layer_painter(layer);
    let letters = ((opening.at - WORD[0]) / (WORD[1] - WORD[0])).clamp(0.0, 1.0);
    let word = wordmark(&painter, TEXT * HERO_TEXT, palette.ink, letters);
    let word_size = word.size() - vec2(SPACING * HERO_TEXT, 0.0);

    let radius = (screen.width().min(screen.height()) * 0.2).clamp(48.0, 96.0);
    let height = 2.0 * radius + HERO_GAP + word_size.y;
    let top = screen.center().y - height / 2.0 - screen.height() * 0.03;
    let hero_center = pos2(screen.center().x, top + radius);
    let hero_word = pos2(
        screen.center().x - word_size.x / 2.0,
        top + 2.0 * radius + HERO_GAP,
    );
    let home_word = pos2(
        slot.left() + MARK + GAP,
        slot.center().y - word_size.y / HERO_TEXT / 2.0,
    );

    let fly = smooth(FLY[0], FLY[1], opening.at);
    let center = hero_center.lerp(home_center, fly);
    let radius = egui::lerp(radius..=MARK / 2.0, fly);
    mark(&painter, center, radius, palette, opening.pose());
    // Navnet er satt i størrelsen det har i åpningen og krympes på veien,
    // så det slipper å settes på nytt for hvert bilde.
    let scale = egui::lerp(1.0..=1.0 / HERO_TEXT, fly);
    let at = hero_word.lerp(home_word, fly);
    let mut text = Shape::galley(Pos2::ZERO, word, palette.ink);
    text.transform(TSTransform::new(at.to_vec2(), scale));
    painter.add(text);
}

/// Ikonet til appen: merket slik det står på forsiden, midt på en flate i
/// bakgrunnsfargen. `kart-tools icons` tegner det til bildefilene.
pub fn app_icon(painter: &Painter, rect: Rect, palette: &Palette) {
    painter.rect_filled(rect, 0.0, palette.bg);
    mark(painter, rect.center(), rect.width() * ICON, palette, DRAWN);
}

/// Kloden mens noe hentes: bare omrisset og gradnettet, og den dreier.
/// `seconds` er tiden siden ventingen begynte.
pub(crate) fn waiting(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    palette: &Palette,
    seconds: f32,
) {
    let (outline, lines) = drawn(seconds);
    let pose = Pose {
        outline,
        lines,
        turn: -SPIN * seconds,
        cell: 0.0,
        pulse: 1.0,
    };
    mark(painter, center, radius, palette, pose);
}

/// Navnet satt med luft mellom bokstavene. `shown` er andelen av bokstavene
/// som er skrevet, fra venstre.
fn wordmark(painter: &Painter, size: f32, ink: Color32, shown: f32) -> Arc<egui::Galley> {
    let count = NAME.chars().count() as f32;
    let mut job = LayoutJob::default();
    for (index, letter) in NAME.chars().enumerate() {
        let written = (shown * count - index as f32).clamp(0.0, 1.0);
        let format = TextFormat {
            font_id: FontId::proportional(size),
            extra_letter_spacing: SPACING * size / TEXT,
            color: ink.gamma_multiply(written),
            ..Default::default()
        };
        job.append(letter.encode_utf8(&mut [0; 4]), 0.0, format);
    }
    painter.layout_job(job)
}

/// Et punkt på kloden, sett fra `center` lengdegrader: stedet i merket, der
/// kloden har radius 1 og y peker ned, og hvor langt fram på kloden punktet
/// ligger. Det som ligger bak har negativ verdi.
fn project(latitude: f32, longitude: f32, center: f32) -> ([f32; 2], f32) {
    let (sin_lat, cos_lat) = latitude.sin_cos();
    let (sin_lon, cos_lon) = (longitude - center).sin_cos();
    let (sin_tilt, cos_tilt) = TILT.sin_cos();
    let x = cos_lat * sin_lon;
    let y = cos_tilt * sin_lat - sin_tilt * cos_lat * cos_lon;
    let front = sin_tilt * sin_lat + cos_tilt * cos_lat * cos_lon;
    ([x, -y], front)
}

/// Delene av en strek som ligger på forsiden av kloden. Der streken går
/// rundt kanten, slutter delen på kanten.
fn visible(points: impl Iterator<Item = ([f32; 2], f32)>) -> Vec<Vec<[f32; 2]>> {
    let mut runs: Vec<Vec<[f32; 2]>> = Vec::new();
    let mut last: Option<([f32; 2], f32)> = None;
    let mut open = false;
    for (point, front) in points {
        if let Some((before, before_front)) = last
            && (front >= 0.0) != (before_front >= 0.0)
        {
            let t = before_front / (before_front - front);
            let edge = [
                before[0] + (point[0] - before[0]) * t,
                before[1] + (point[1] - before[1]) * t,
            ];
            if front >= 0.0 {
                runs.push(vec![edge]);
                open = true;
            } else if let Some(run) = runs.last_mut().filter(|_| open) {
                run.push(edge);
            }
        }
        if front >= 0.0 {
            if !open || runs.is_empty() {
                runs.push(Vec::new());
            }
            open = true;
            if let Some(run) = runs.last_mut() {
                run.push(point);
            }
        } else {
            open = false;
        }
        last = Some((point, front));
    }
    runs.retain(|run| run.len() > 1);
    runs
}

/// Tegner kloden med midten i `center`.
fn mark(painter: &Painter, center: Pos2, radius: f32, palette: &Palette, pose: Pose) {
    let at = |[x, y]: [f32; 2]| center + vec2(x, y) * radius;
    let view = REST - pose.turn;
    let outline = (radius * 0.075).clamp(1.2, 2.6);
    let thin = (radius * 0.035).clamp(0.9, 1.3);

    // Den valgte ruten ligger mellom 30 og 60 grader nord og 0 og 30 øst.
    // Den tegnes når hele ruten er på forsiden.
    let (south, north) = (GRID, 2.0 * GRID);
    let edge = |latitude: f32| -> Vec<([f32; 2], f32)> {
        (0..=6)
            .map(|step| project(latitude, step as f32 * STEP, view))
            .collect()
    };
    let (low, high) = (edge(south), edge(north));
    let front = low
        .iter()
        .chain(&high)
        .map(|(_, front)| *front)
        .fold(f32::MAX, f32::min);
    let cell = pose.cell * smooth(0.0, 0.25, front);
    if cell > 0.0 {
        let mut mesh = Mesh::default();
        let fill = palette.accent.gamma_multiply(0.55 * cell);
        for (point, _) in low.iter().chain(&high) {
            mesh.colored_vertex(at(*point), fill);
        }
        let across = low.len() as u32;
        for index in 0..across - 1 {
            mesh.add_triangle(index, index + 1, across + index);
            mesh.add_triangle(index + 1, across + index + 1, across + index);
        }
        painter.add(Shape::mesh(mesh));
    }

    let line = Stroke::new(thin, palette.ink.gamma_multiply(0.5 * pose.lines));
    if pose.lines > 0.0 {
        for index in 0..12 {
            let longitude = index as f32 * GRID;
            let points =
                (0..=36).map(|step| project(-FRAC_PI_2 + step as f32 * STEP, longitude, view));
            for run in visible(points) {
                painter.add(Shape::line(run.into_iter().map(at).collect(), line));
            }
        }
        for index in -2..=2 {
            let latitude = index as f32 * GRID;
            let points = (0..=72).map(|step| project(latitude, view + step as f32 * STEP, view));
            for run in visible(points) {
                painter.add(Shape::line(run.into_iter().map(at).collect(), line));
            }
        }
    }

    if cell > 0.0 {
        let around: Vec<Pos2> = low
            .iter()
            .chain(high.iter().rev())
            .map(|(point, _)| at(*point))
            .collect();
        let stroke = Stroke::new(thin.max(1.2), palette.accent.gamma_multiply(cell));
        painter.add(Shape::closed_line(around, stroke));
        if pose.pulse > 0.0 && pose.pulse < 1.0 {
            let (middle, _) = project((south + north) / 2.0, GRID / 2.0, view);
            let ring = radius * (0.12 + 0.4 * ease_out(pose.pulse));
            let color = palette.accent.gamma_multiply((1.0 - pose.pulse) * cell);
            painter.circle_stroke(at(middle), ring, Stroke::new(thin, color));
        }
    }

    // Omrisset trekkes opp fra toppen og med klokken.
    if pose.outline > 0.0 {
        let steps = (96.0 * pose.outline).ceil() as usize;
        let points: Vec<Pos2> = (0..=steps)
            .map(|step| {
                let turned = (step as f32 / 96.0).min(pose.outline) * TAU - FRAC_PI_2;
                at([turned.cos(), turned.sin()])
            })
            .collect();
        painter.add(Shape::line(points, Stroke::new(outline, palette.ink)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_middle_of_the_mark_faces_the_viewer() {
        let (point, front) = project(TILT, REST, REST);
        assert!(point[0].abs() < 1e-5 && point[1].abs() < 1e-5);
        assert!((front - 1.0).abs() < 1e-5);
        // Baksiden av kloden ligger bak.
        assert!(project(-TILT, REST + TAU / 2.0, REST).1 < 0.0);
    }

    #[test]
    fn a_line_around_the_globe_is_cut_at_the_edge() {
        let equator = (0..=72).map(|step| project(0.0, step as f32 * STEP, REST));
        let runs = visible(equator);
        assert!(!runs.is_empty());
        for run in &runs {
            for point in run {
                assert!(point[0].hypot(point[1]) <= 1.0 + 1e-3);
            }
        }
        // Halve ekvator er på forsiden.
        let points: usize = runs.iter().map(Vec::len).sum();
        assert!((36..=40).contains(&points), "{points}");
    }

    #[test]
    fn a_carried_opening_goes_on_from_where_the_globe_was() {
        for (shown, turn) in [(0.05, -0.06), (0.4, -0.48), (3.0, -3.6), (7.3, -8.76)] {
            let mut opening = Opening::carried(shown, turn);
            let pose = opening.pose();
            // Kloden ser ut som den gjorde på lastesiden, og har et stykke igjen.
            let off = (pose.turn - turn).rem_euclid(GRID);
            assert!(off < 1e-3 || GRID - off < 1e-3, "{off}");
            assert!(pose.turn >= SETTLE && pose.turn < SETTLE + GRID);
            assert_eq!(pose.outline, drawn(shown).0);
            // Den begynner i farten lastesiden hadde, og bremser.
            opening.advance(0.01, false);
            let speed = (pose.turn - opening.pose().turn) / 0.01;
            assert!((speed - SPIN).abs() < 0.05, "{speed}");
            // Så faller den til ro før ruten velges, og åpningen går sin gang.
            while opening.at < TURN[1] {
                opening.advance(0.01, false);
            }
            assert!(opening.pose().turn.abs() < 1e-4);
            assert!(opening.pose().outline > 0.99 && !opening.revealing());
            opening.advance(FLY[1], false);
            assert!(opening.done());
        }
    }

    /// Lastesiden på web tegner merket i JavaScript før appen har startet,
    /// og åpningen tar over der den slapp. De må være enige om merket.
    #[test]
    fn the_loading_page_draws_the_same_mark() {
        let page = include_str!("../../../platforms/web/index.html");
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut word = 0.0;
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let size = TEXT * HERO_TEXT;
            word = wordmark(ui.painter(), size, Color32::WHITE, 1.0).size().y;
        })
        .textures_delta
        .clear();
        let ink = |palette: &Palette| {
            let [r, g, b, _] = palette.ink.to_array();
            format!("#{r:02x}{g:02x}{b:02x}")
        };
        for line in [
            format!("const TILT = {TILT}, REST = {REST}, SPIN = {SPIN};"),
            format!("const OUTLINE = {OUTLINE:?}, LINES = {LINES:?};"),
            format!("const GAP = {HERO_GAP}, WORD = {word};"),
            format!(
                "const INK = dark ? \"{}\" : \"{}\";",
                ink(&theme::DARK),
                ink(&theme::LIGHT)
            ),
        ] {
            assert!(page.contains(&line), "lastesiden mangler `{line}`");
        }
    }

    #[test]
    fn the_opening_ends_and_can_be_skipped() {
        let mut opening = Opening::default();
        assert!(!opening.revealing());
        // Et trykk går rett til der merket flytter seg opp.
        opening.advance(0.05, true);
        assert!(!opening.revealing() && !opening.done());
        opening.advance(REVEAL - FLY[0], false);
        assert!(opening.revealing() && !opening.done());
        opening.advance(FLY[1], false);
        assert!(opening.done());
    }
}
