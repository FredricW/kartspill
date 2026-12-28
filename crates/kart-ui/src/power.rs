//! Filteret på kraftbrettene: hvor stort et kraftverk må være for at det
//! spørres om det.

use kart_core::pack::Pack;
use kart_core::practice::Drill;

use crate::text::Lang;
use crate::theme::{self, Palette};
use crate::{PLANT_LEVEL, asks_about, trivia};

/// Grensene spilleren kan velge, i kilowatt. De minste kraftverkene er på
/// noen få kilowatt og de største på over tusen megawatt, så hvert trinn er
/// omtrent det dobbelte av det forrige. Null er alle.
const STEPS: [u32; 14] = [
    0, 100, 250, 500, 1_000, 2_000, 5_000, 10_000, 20_000, 50_000, 100_000, 200_000, 300_000,
    500_000,
];

/// Et brett med færre kraftverk enn dette er for lite til en runde. Det er
/// samme grense som når brettene per fylke bygges.
const FEWEST: usize = 4;

/// Hva filteret gjør med et brett.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Filtered {
    /// Brettet handler ikke om kraftverk, eller alle på det er store nok.
    Whole,
    /// Bare disse forekomstene er store nok.
    Part(Vec<u32>),
    /// For få er store nok til en runde.
    TooFew,
}

/// Kraftverkene på brettet som er på minst `least` kilowatt. De som mangler
/// effekten, er bare med når alle er det.
pub(crate) fn filter(pack: &Pack, board: usize, least: u32) -> Filtered {
    if least == 0 || !asks_about(pack, board, PLANT_LEVEL) {
        return Filtered::Whole;
    }
    let board = &pack.boards[board];
    let features = &pack.levels[board.level as usize].features;
    let kept: Vec<u32> = board
        .features
        .iter()
        .copied()
        .filter(|&feature| {
            let plant = features[feature as usize].facts.plant;
            plant.is_some_and(|plant| kilowatts(plant.megawatts) >= least)
        })
        .collect();
    if kept.len() == board.features.len() {
        Filtered::Whole
    } else if kept.len() < FEWEST {
        Filtered::TooFew
    } else {
        Filtered::Part(kept)
    }
}

/// Grensen `least`, senket så den ikke fjerner noe av det som skal øves på,
/// eller det er forvekslet med.
pub(crate) fn reaching(pack: &Pack, board: usize, least: u32, drill: &Drill) -> u32 {
    let features = &pack.levels[pack.boards[board].level as usize].features;
    let rivals = drill.rivals.iter().map(|&(_, rival)| rival);
    let needed = drill.features.iter().copied().chain(rivals);
    let least = needed.fold(least, |least, feature| {
        let plant = features[feature as usize].facts.plant;
        least.min(plant.map_or(0, |plant| kilowatts(plant.megawatts)))
    });
    match filter(pack, board, least) {
        Filtered::TooFew => 0,
        _ => least,
    }
}

fn kilowatts(megawatts: f32) -> u32 {
    (megawatts * 1000.0).round() as u32
}

/// Grensen som tekst: «Alle», «500 kW» eller «10 MW».
pub(crate) fn label(least: u32, lang: Lang) -> String {
    trivia::power(least as f32 / 1000.0, lang).unwrap_or_else(|| lang.pick("Alle", "All").into())
}

/// Grensen etter navnet på en runde: « · fra 10 MW», og ingenting når alle
/// er med.
pub(crate) fn from(least: u32, lang: Lang) -> String {
    match least {
        0 => String::new(),
        _ => format!(" · {} {}", lang.pick("fra", "from"), label(least, lang)),
    }
}

/// Glidebryteren for grensen, med det valgte over og hvor mange kraftverk
/// som er med under.
pub(crate) fn slider(
    ui: &mut egui::Ui,
    palette: &Palette,
    lang: Lang,
    least: &mut u32,
    count: impl Fn(u32) -> (usize, usize),
) {
    theme::card(palette).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let name = lang.pick("Minste effekt", "Minimum output");
        // En lagret grense som ikke finnes lenger, blir den nærmeste under.
        let mut step = STEPS.iter().rposition(|&step| step <= *least).unwrap_or(0);
        let head = ui.label(name).rect;
        let value_at = egui::pos2(ui.max_rect().right(), head.center().y);
        let response = ui
            .scope(|ui| {
                let width = ui.available_width();
                let spacing = ui.spacing_mut();
                spacing.slider_width = width;
                spacing.slider_rail_height = 4.0;
                spacing.interact_size.y = 32.0;
                let visuals = ui.visuals_mut();
                visuals.selection.bg_fill = palette.accent;
                visuals.widgets.inactive.bg_fill = palette.card_line;
                for state in [
                    &mut visuals.widgets.inactive,
                    &mut visuals.widgets.hovered,
                    &mut visuals.widgets.active,
                ] {
                    state.bg_fill = palette.card_line;
                    state.fg_stroke = egui::Stroke::new(2.0, palette.accent);
                    state.expansion = 0.0;
                }
                let slider = egui::Slider::new(&mut step, 0..=STEPS.len() - 1)
                    .show_value(false)
                    .trailing_fill(true)
                    .handle_shape(egui::style::HandleShape::Circle);
                ui.add(slider)
            })
            .inner;
        *least = STEPS[step];
        // Verdien er trinnet, for det er trinnene en skjermleser kan flytte
        // mellom. Grensen står i navnet.
        let spoken = format!("{name}: {}", label(*least, lang));
        response.widget_info(|| egui::WidgetInfo::slider(true, step as f64, &spoken));
        ui.painter().text(
            value_at,
            egui::Align2::RIGHT_CENTER,
            label(*least, lang),
            egui::FontId::proportional(14.0),
            palette.accent,
        );
        let (kept, all) = count(*least);
        let what = lang.pick("kraftverk", "power plants");
        let count = if kept == all {
            format!("{all} {what}")
        } else {
            format!("{kept} {} {all} {what}", lang.pick("av", "of"))
        };
        ui.label(egui::RichText::new(count).small().color(palette.ink_soft));
    });
}

/// Hvor mange av kraftverkene i pakken som er på minst `least` kilowatt, og
/// hvor mange det er til sammen.
pub(crate) fn count(pack: &Pack, least: u32) -> (usize, usize) {
    let plants = || {
        let levels = pack.levels.iter().filter(|level| level.id == PLANT_LEVEL);
        levels
            .flat_map(|level| &level.features)
            .filter_map(|feature| feature.facts.plant)
    };
    let kept = plants().filter(|plant| kilowatts(plant.megawatts) >= least);
    (kept.count(), plants().count())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn norway() -> Pack {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/packs/norge-2026.kartpack"
        );
        Pack::decode(&std::fs::read(path).unwrap()).unwrap()
    }

    #[test]
    fn only_boards_with_power_plants_are_narrowed() {
        let pack = norway();
        for (index, board) in pack.boards.iter().enumerate() {
            assert_eq!(filter(&pack, index, 0), Filtered::Whole);
            let asks = asks_about(&pack, index, PLANT_LEVEL);
            match filter(&pack, index, 10_000) {
                Filtered::Whole => {}
                Filtered::Part(kept) => {
                    assert!(asks && kept.len() >= FEWEST && kept.len() < board.features.len());
                    for feature in kept {
                        let feature = &pack.levels[board.level as usize].features[feature as usize];
                        assert!(feature.facts.plant.unwrap().megawatts >= 10.0);
                    }
                }
                Filtered::TooFew => assert!(asks, "{} ble borte", board.id),
            }
        }
        // Brettet med de store er helt, og det minste fylket blir borte.
        let at = |id: &str| pack.boards.iter().position(|b| b.id == id).unwrap();
        assert_eq!(filter(&pack, at("vannkraft"), 10_000), Filtered::Whole);
        assert_eq!(
            filter(&pack, at("kraftverk-i-39"), 10_000),
            Filtered::TooFew
        );
    }

    #[test]
    fn every_step_leaves_something_to_play() {
        let pack = norway();
        assert!(STEPS.is_sorted());
        let mut before = usize::MAX;
        for least in STEPS {
            let playable = (0..pack.boards.len())
                .filter(|&board| asks_about(&pack, board, PLANT_LEVEL))
                .filter(|&board| filter(&pack, board, least) != Filtered::TooFew);
            assert!(playable.count() > 0, "{least} kW");
            let (kept, _) = count(&pack, least);
            assert!(kept < before, "{least} kW endrer ingenting");
            before = kept;
        }
        assert_eq!(label(0, Lang::Nb), "Alle");
        assert_eq!(label(500, Lang::Nb), "500 kW");
        assert_eq!(label(10_000, Lang::Nb), "10 MW");
    }
}
