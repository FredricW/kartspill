//! Farger og mål. Samlet her så uttrykket kan endres ett sted.
//!
//! Uttrykket er et tegnebrett: fastbreddeskrift, tynne streker, et svakt
//! rutenett bak kartet og fire dempede toner som skiller naboflater.

use egui::{Color32, Stroke};
use kart_core::camera::Lean;
use kart_core::fade::Fade;
use kart_core::map::LoadedMap;
use kart_core::pack::{Pack, Side};
use kart_core::terrain::{LayerKind, LoadedTerrain, RoadClass};
use kart_render::{LineStyle, RoadThinning, SeaStyle, Shading, Ties};
use serde::{Deserialize, Serialize};

use crate::Layers;

/// Minste trykkfelt, i skjermpunkter.
pub const TOUCH: f32 = 44.0;
pub const CARD_RADIUS: u8 = 10;
pub const BUTTON_RADIUS: u8 = 7;
pub const LABEL_RADIUS: u8 = 5;
/// Den minste avstanden mellom de vanlige strekene i gradnettet bak kartet,
/// i skjermpunkter. Hovedstrekene ligger fire ganger så langt fra hverandre.
/// Gradnettet følger kartet, så avstanden vokser til det dobbelte før rutene
/// deles i to.
pub const GRID: f32 = 24.0;
/// Radien til kloden brettet ligger på, målt i halve diagonaler av
/// kartvisningen når hele brettet vises. Mindre tall gir mer krumning.
pub const GLOBE: f32 = 1.7;
/// Hvor langt fra naturflatene kartet har full styrke, som andel av
/// utstrekningen deres. Landet de ligger i er omgivelser i kartpakken, og
/// skal synes selv om det er et stykke til nærmeste fjord eller innsjø.
const NATURE_CLEAR: f32 = 0.12;

/// Om appen følger systemet eller holder seg til ett utseende.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

/// Alle fargene i ett utseende.
#[derive(Clone, Copy)]
pub struct Palette {
    /// Bakgrunnen, også bak kartet.
    pub bg: Color32,
    /// De vanlige strekene i gradnettet bak kartet.
    pub grid: Color32,
    /// Hovedstrekene i gradnettet, og gradtallene på dem.
    pub grid_major: Color32,
    pub grid_text: Color32,
    pub card: Color32,
    pub card_line: Color32,
    /// Feltet med innstillinger i arket, som skal skille seg fra kortene.
    pub band: Color32,
    pub button_line: Color32,
    pub hover: Color32,
    pub ink: Color32,
    pub ink_soft: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub good: Color32,
    pub bad: Color32,
    /// Prikken det spørres om, og ringen rundt den. Fargen er ikke brukt av
    /// grensene, vannet eller svarene.
    pub spot: Color32,

    /// Toner for ubesvarte flater. Naboer får ulik tone.
    pub tints: [[u8; 4]; 4],
    pub context: [u8; 4],
    pub outside_board: [u8; 4],
    pub correct: [u8; 4],
    pub correct_late: [u8; 4],
    pub missed: [u8; 4],
    pub wrong_flash: [u8; 4],
    pub highlight: [u8; 4],
    /// Omrisset rundt en uthevet flate: strekene som vandrer rundt den, og
    /// kanten som blusser opp når den er funnet.
    pub trace: [u8; 4],
    pub border: [u8; 4],
    /// Grenser der ingen av sidene hører til brettet. De er grå, så de ikke
    /// konkurrerer med grensene på brettet.
    pub border_outside: [u8; 4],
    /// Kystlinjen er tett, så den er svakere enn grensene.
    pub coast: [u8; 4],
    pub faint: [u8; 4],

    /// Ett trinn i høydelagene. Lagene ligger oppå hverandre, så fargen
    /// legges på én gang per trinn landet ligger over. Alfa styrer hvor mye
    /// hvert trinn gjør.
    pub relief: [u8; 4],
    /// Isbreer. Sløret er lyst i begge utseender, så isen står fram mot
    /// landet uten is.
    pub ice: [u8; 4],
    pub forest: [u8; 4],
    pub urban: [u8; 4],
    /// Innsjøene og elvene. Fargen er dekkende og den samme for begge, så en
    /// elv går i ett med innsjøen den renner ut i.
    pub water: [u8; 4],
    /// Havet i 3D, der det er grunnest og der det er dypest.
    pub sea_shallow: Color32,
    pub sea_deep: Color32,
    /// Hovedveiene og de mindre veiene. Fargene er dekkende, og ligger nær
    /// flatene, så veiene ikke tar oppmerksomheten fra grensene.
    pub road: [u8; 4],
    pub road_minor: [u8; 4],
    /// Jernbanen. Den skiller seg fra veiene og grensene, for på brettene
    /// med stasjoner er det den spilleren ser etter.
    pub rail: [u8; 4],
    /// Kraftnettet. Streken er stiplet, og fargen er ikke brukt av noe annet
    /// på kartet.
    pub power: [u8; 4],
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

const fn map(hex: u32) -> [u8; 4] {
    [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255]
}

/// En farge som legges oppå kartet. `alpha` er hvor mye den dekker, av 255.
const fn veil(hex: u32, alpha: u8) -> [u8; 4] {
    [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8, alpha]
}

pub static DARK: Palette = Palette {
    bg: rgb(0x0e1016),
    grid: rgb(0x161a26),
    grid_major: rgb(0x232a40),
    grid_text: rgb(0x4a5378),
    card: rgb(0x12151d),
    card_line: rgb(0x2f354d),
    band: rgb(0x1c2233),
    button_line: rgb(0x3b4261),
    hover: rgb(0x1b2030),
    ink: rgb(0xc8d3f5),
    ink_soft: rgb(0x7a84b8),
    accent: rgb(0x7aa2f7),
    on_accent: rgb(0x0e1016),
    good: rgb(0x9ece6a),
    bad: rgb(0xf7768e),
    spot: rgb(0xffd400),
    tints: [map(0x1d2a4a), map(0x33264f), map(0x17383f), map(0x3d3324)],
    context: map(0x11141b),
    outside_board: map(0x161922),
    correct: map(0x9ece6a),
    correct_late: map(0xe0af68),
    missed: map(0xf7768e),
    wrong_flash: map(0xff4d6a),
    highlight: map(0x7dcfff),
    trace: map(0xffffff),
    border: map(0x8fb0f9),
    border_outside: map(0x555a66),
    coast: map(0x5873b8),
    faint: map(0x2f354d),
    relief: veil(0xc8d3f5, 20),
    ice: veil(0xb4f9f8, 64),
    forest: veil(0x9ece6a, 36),
    urban: veil(0xe0af68, 150),
    water: map(0x2f6690),
    sea_shallow: rgb(0x173447),
    sea_deep: rgb(0x080e1f),
    road: map(0xa88c62),
    road_minor: map(0x6e6557),
    rail: map(0xe8e4d8),
    power: map(0xd2a8ff),
};

pub static LIGHT: Palette = Palette {
    bg: rgb(0xf2f0ea),
    grid: rgb(0xe4e1d8),
    grid_major: rgb(0xd6d2c7),
    grid_text: rgb(0xa29d8e),
    card: rgb(0xf8f6f1),
    card_line: rgb(0x9aa3b8),
    band: rgb(0xe9e5da),
    button_line: rgb(0x1f2a44),
    hover: rgb(0xe6e9f2),
    ink: rgb(0x1f2a44),
    ink_soft: rgb(0x687089),
    accent: rgb(0x1f4fbf),
    on_accent: rgb(0xffffff),
    good: rgb(0x2f7d3a),
    bad: rgb(0xc23a50),
    spot: rgb(0xe8590c),
    tints: [map(0xd9e4fb), map(0xe9dcf7), map(0xd3ece8), map(0xf6e8c9)],
    context: map(0xedeae3),
    outside_board: map(0xe6e3dc),
    correct: map(0x4fae5a),
    correct_late: map(0xe0b040),
    missed: map(0xe0566a),
    wrong_flash: map(0xd0283f),
    highlight: map(0x1f4fbf),
    trace: map(0x1f2a44),
    border: map(0x1f4fbf),
    border_outside: map(0xa9a8a2),
    coast: map(0x5f7fcf),
    faint: map(0xa9b0c2),
    relief: veil(0x1f2a44, 26),
    ice: veil(0xffffff, 120),
    forest: veil(0x2f7d3a, 50),
    urban: veil(0x8a4b2a, 140),
    water: map(0x86b7dc),
    sea_shallow: rgb(0xd8ecf2),
    sea_deep: rgb(0x90b9d6),
    road: map(0xab6a47),
    road_minor: map(0xc4a48c),
    rail: map(0x2b2f3a),
    power: map(0x7b2fb5),
};

/// Fargen til en strek i gradnettet på nivået [`kart_core::graticule`] gir
/// den: fra bakgrunnen for en strek som er på vei inn, til en hovedstrek.
pub fn grid_line(palette: &Palette, level: f32) -> Color32 {
    let faint = palette.bg.lerp_to_gamma(palette.grid, 0.55);
    let stops = [palette.bg, faint, palette.grid, palette.grid_major];
    let level = level.clamp(0.0, 3.0);
    let below = (level as usize).min(2);
    stops[below].lerp_to_gamma(stops[below + 1], level - below as f32)
}

/// Paletten som gjelder nå.
pub fn palette(ctx: &egui::Context) -> &'static Palette {
    match ctx.theme() {
        egui::Theme::Dark => &DARK,
        egui::Theme::Light => &LIGHT,
    }
}

/// Setter skrift og mål én gang, og stilen for begge utseender.
pub fn install(ctx: &egui::Context) {
    // Fastbreddeskriften egui har med seg brukes til all tekst.
    let mut fonts = egui::FontDefinitions::default();
    if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
        family.insert(0, "Hack".to_owned());
    }
    ctx.set_fonts(fonts);

    for (theme, palette) in [(egui::Theme::Dark, &DARK), (egui::Theme::Light, &LIGHT)] {
        ctx.style_mut_of(theme, |style| {
            style.spacing.item_spacing = egui::vec2(8.0, 8.0);
            style.spacing.button_padding = egui::vec2(14.0, 9.0);
            for (text_style, font) in style.text_styles.iter_mut() {
                font.size = match text_style {
                    egui::TextStyle::Heading => 22.0,
                    egui::TextStyle::Button => 13.5,
                    egui::TextStyle::Small => 11.5,
                    _ => 14.0,
                };
            }

            let visuals = &mut style.visuals;
            *visuals = match theme {
                egui::Theme::Dark => egui::Visuals::dark(),
                egui::Theme::Light => egui::Visuals::light(),
            };
            visuals.override_text_color = Some(palette.ink);
            visuals.panel_fill = palette.bg;
            visuals.window_fill = palette.card;
            visuals.extreme_bg_color = palette.bg;
            visuals.selection.bg_fill = palette.accent;
            visuals.selection.stroke = Stroke::new(1.0, palette.on_accent);
            visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, palette.card_line);
            let line = Stroke::new(1.0, palette.button_line);
            for (widget, fill, stroke) in [
                (&mut visuals.widgets.inactive, Color32::TRANSPARENT, line),
                (&mut visuals.widgets.hovered, palette.hover, line),
                (
                    &mut visuals.widgets.active,
                    palette.hover,
                    Stroke::new(1.5, palette.accent),
                ),
                (&mut visuals.widgets.open, palette.hover, line),
            ] {
                widget.corner_radius = BUTTON_RADIUS.into();
                widget.weak_bg_fill = fill;
                widget.bg_fill = fill;
                widget.bg_stroke = stroke;
                widget.fg_stroke = Stroke::new(1.0, palette.ink);
                widget.expansion = 0.0;
            }
        });
    }
}

pub fn set_appearance(ctx: &egui::Context, appearance: Appearance) {
    ctx.set_theme(match appearance {
        Appearance::System => egui::ThemePreference::System,
        Appearance::Light => egui::ThemePreference::Light,
        Appearance::Dark => egui::ThemePreference::Dark,
    });
}

/// Hvor sterkt kartet tegnes rundt et brett: fullt på flatene `in_board`
/// velger blant de minste enhetene, og svakere jo lenger unna. På et kart
/// med naturflater regnes alle flatene med, for de viser hvor landet er.
pub fn fade(map: &LoadedMap, nature: bool, in_board: impl Fn(u32) -> bool) -> Fade {
    if nature {
        Fade::around(map, |_| true, NATURE_CLEAR)
    } else {
        Fade::around(map, in_board, 0.0)
    }
}

/// Hvordan en grense tegnes. `group` gir flaten en enhet hører til, og
/// grenser tegnes bare mellom ulike flater. `in_board` sier om en enhet
/// hører til brettet, og grenser som ikke berører brettet tones ned.
/// `shore` gjelder kart der enhetene er naturflater.
pub fn line_style(
    palette: &Palette,
    sides: [Side; 2],
    group: impl Fn(u32) -> Option<u32>,
    in_board: impl Fn(u32) -> bool,
    shore: bool,
) -> Option<LineStyle> {
    let touches_board = sides
        .iter()
        .any(|side| matches!(side, Side::Unit(unit) if in_board(*unit)));
    let border = if touches_board {
        palette.border
    } else {
        palette.border_outside
    };
    match sides {
        [Side::Unit(a), Side::Unit(b)] => (group(a) != group(b)).then_some(LineStyle {
            width: 1.0,
            color: border,
        }),
        [Side::Unit(_), Side::Sea] | [Side::Sea, Side::Unit(_)] => Some(LineStyle {
            width: 0.8,
            color: palette.coast,
        }),
        // Naturflater ligger i landet som innsjøer i terrenget, og får en
        // strandlinje i stedet for en grense.
        [Side::Unit(_), Side::Context] | [Side::Context, Side::Unit(_)] if shore => {
            Some(LineStyle {
                width: 0.8,
                color: palette.coast,
            })
        }
        [Side::Unit(_), Side::Context] | [Side::Context, Side::Unit(_)] => Some(LineStyle {
            width: 1.3,
            color: border,
        }),
        _ => Some(LineStyle {
            width: 0.7,
            color: palette.faint,
        }),
    }
}

/// Fargen til hvert terrenglag slik rendereren vil ha den, med alfa ganget
/// inn. Lag som er slått av blir gjennomsiktige og tegnes ikke. `steps` er
/// hvor sterke høydetrinnene er, fra 0 til 1.
pub fn terrain_colors(
    palette: &Palette,
    shown: Layers,
    terrain: &LoadedTerrain,
    steps: f32,
) -> Vec<[u8; 4]> {
    terrain
        .layers
        .iter()
        .map(|(kind, _)| {
            let (color, shown) = match kind {
                LayerKind::Elevation(_) => (palette.relief, shown.elevation),
                LayerKind::Forest => (palette.forest, shown.forest),
                LayerKind::Urban => (palette.urban, shown.urban),
                LayerKind::Ice => (palette.ice, shown.ice),
                LayerKind::Lake => (palette.water, shown.lakes),
            };
            if !shown {
                return [0; 4];
            }
            let [r, g, b, mut a] = color.map(u16::from);
            if matches!(kind, LayerKind::Elevation(_)) {
                a = (f32::from(a) * steps).round() as u16;
            }
            let scaled = |part: u16| ((part * a + 127) / 255) as u8;
            [scaled(r), scaled(g), scaled(b), a as u8]
        })
        .collect()
}

/// Så stor del av kartet er på skjermen når det begynner å lene seg i 3D, og så
/// mange ganger nærmere har det lent seg helt.
const LEANS_FROM: f32 = 0.5;
const LEANS_OVER: f32 = 7.0;

/// Hvordan kartet lener seg bakover i 3D. Hele kartet ses rett ovenfra, for et
/// langt land på skrå er vanskelig å lese. `raised` er hvor langt det er kommet
/// fra 2D, fra 0 til 1.
pub fn lean(map: &LoadedMap, viewport: [f32; 2], raised: f32) -> Option<Lean> {
    if raised <= 0.0 {
        return None;
    }
    let [min_x, min_y, max_x, max_y] = map.bounds;
    let extent = (max_x - min_x).max(max_y - min_y).max(f32::MIN_POSITIVE);
    let start = viewport[0].min(viewport[1]) / (extent * LEANS_FROM);
    Some(Lean {
        start,
        full: start * LEANS_OVER,
        raised: crate::motion::smooth(0.0, 1.0, raised),
    })
}

/// Hvordan høydene skygger kartet i 3D. `raised` er hvor langt det er kommet
/// fra 2D, fra 0 til 1.
pub fn shading(palette: &Palette, raised: f32) -> Shading {
    // De lyse fargene tåler lite lys før de blir hvite, og de mørke trenger
    // mer av både lys og skygge.
    let dark = std::ptr::eq(palette, &DARK);
    let (strength, glow, steep) = if dark {
        (0.9, 1.1, 1.2)
    } else {
        (0.95, 0.3, 1.4)
    };
    // Snøen er dempet i det mørke utseendet, som i måneskinn.
    let snow = if dark {
        [0.74, 0.81, 0.95, 0.75 * raised]
    } else {
        [1.0, 1.0, 1.0, 0.86 * raised]
    };
    Shading {
        strength: strength * raised,
        glow,
        steep,
        growth: 0.5,
        snow,
        gullies: 0.45,
        shadow: 0.35,
        depth: 0.5,
        haze: 0.35,
        rock: raised * if dark { 0.15 } else { 0.25 },
        ..Shading::NONE
    }
}

/// Om kartene i pakken har havene som flater.
pub fn has_oceans(pack: &Pack) -> bool {
    pack.levels.iter().any(|level| level.id == "hav")
}

/// Hvordan havet farges i 3D. Det er lyst på grunnene langs kysten og mørkere
/// ute på dypet, men svakere enn flatene på brettet. `raised` er som i
/// [`shading`]. Når havene er flatene det spørres om, som `oceans` sier, vises
/// bare formene på bunnen.
pub fn sea(palette: &Palette, raised: f32, oceans: bool) -> SeaStyle {
    let dark = std::ptr::eq(palette, &DARK);
    let color = |color: Color32| {
        let [r, g, b, _] = color.to_array().map(|part| f32::from(part) / 255.0);
        // Gradnettet under skal så vidt synes.
        [r, g, b, 0.85 * raised]
    };
    SeaStyle {
        shallow: color(palette.sea_shallow),
        deep: color(palette.sea_deep),
        relief: raised * if dark { 0.8 } else { 0.3 } * if oceans { 1.4 } else { 1.0 },
        glitter: if dark { 0.5 } else { 0.95 },
        over_units: oceans,
    }
}

/// Hvordan elvene, veiene i en klasse, jernbanen eller kraftnettet tegnes på
/// nært hold, eller `None` når lagene som er slått på, skjuler dem.
pub fn road_style(palette: &Palette, shown: Layers, class: RoadClass) -> Option<LineStyle> {
    shown.shows(class).then_some(match class {
        RoadClass::Main => LineStyle {
            width: 1.2,
            color: palette.road,
        },
        RoadClass::Minor => LineStyle {
            width: 0.7,
            color: palette.road_minor,
        },
        RoadClass::Rail => LineStyle {
            width: 1.6,
            color: palette.rail,
        },
        RoadClass::Power => LineStyle {
            width: 1.4,
            color: palette.power,
        },
        RoadClass::River => LineStyle {
            width: 1.0,
            color: palette.water,
        },
    })
}

/// Svillene på jernbanen. De er det som skiller sporet fra veiene for den som
/// ikke ser forskjell på fargene. Kraftnettet har hull der jernbanen har
/// sviller.
pub const RAIL_TIES: Ties = Ties {
    every: 10.0,
    thick: 1.0,
    reach: 4.0,
    gap: 2.0,
};

/// Så mange skjermpunkter bredt er hele kartet når veiene får full bredde.
const ROADS_FULL: f32 = 4000.0;

/// Hvordan veiene tynnes når kartet vises langt unna. Når hele kartet er på
/// skjermen, ligger de tett og skal ikke ta oppmerksomheten fra grensene.
pub fn road_thinning(map: &LoadedMap) -> RoadThinning {
    let [min_x, min_y, max_x, max_y] = map.bounds;
    let extent = (max_x - min_x).max(max_y - min_y).max(f32::MIN_POSITIVE);
    RoadThinning {
        full_at: ROADS_FULL / extent,
        thinnest: 0.6,
    }
}

/// Et kort: flate med tynn ramme og avrundede hjørner.
pub fn card(palette: &Palette) -> egui::Frame {
    egui::Frame::NONE
        .fill(palette.card)
        .corner_radius(CARD_RADIUS)
        .inner_margin(12)
        .stroke(Stroke::new(1.0, palette.card_line))
}

/// Liten tekst i versaler, som merkelapper og tellere.
pub fn label(text: &str, color: Color32) -> egui::RichText {
    egui::RichText::new(text.to_uppercase())
        .small()
        .color(color)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Roads;

    fn terrain() -> LoadedTerrain {
        LoadedTerrain {
            positions: vec![],
            vertex_layers: vec![],
            indices: vec![],
            layers: vec![
                (LayerKind::Elevation(600), 0..0),
                (LayerKind::Elevation(1200), 0..0),
                (LayerKind::Forest, 0..0),
                (LayerKind::Urban, 0..0),
                (LayerKind::Lake, 0..0),
            ],
            road_segments: vec![],
            roads: vec![],
        }
    }

    #[test]
    fn layers_that_are_off_are_transparent() {
        let shown = Layers {
            elevation: true,
            ice: true,
            forest: false,
            urban: true,
            lakes: true,
            rivers: true,
            roads: Roads::Off,
            rails: false,
            power: false,
        };
        let colors = terrain_colors(&LIGHT, shown, &terrain(), 1.0);
        assert_eq!(colors[2], [0; 4]);
        // Hvert høydetrinn får samme farge. De ligger oppå hverandre.
        assert_eq!(colors[0], colors[1]);
        assert_eq!(colors[0][3], LIGHT.relief[3]);
        assert_eq!(colors[3][3], LIGHT.urban[3]);
    }

    #[test]
    fn roads_follow_the_setting_and_are_opaque() {
        let layers = |roads, rails| Layers {
            roads,
            rails,
            ..Layers::default()
        };
        let shown = |roads, class| road_style(&LIGHT, layers(roads, false), class).is_some();
        assert!(!shown(Roads::Off, RoadClass::Main));
        assert!(shown(Roads::Main, RoadClass::Main));
        assert!(!shown(Roads::Main, RoadClass::Minor));
        assert!(shown(Roads::All, RoadClass::Main));
        assert!(shown(Roads::All, RoadClass::Minor));
        for palette in [&LIGHT, &DARK] {
            let main = road_style(palette, layers(Roads::All, false), RoadClass::Main).unwrap();
            let minor = road_style(palette, layers(Roads::All, false), RoadClass::Minor).unwrap();
            // Linjestykkene overlapper, så en gjennomsiktig vei ville blitt ujevn.
            assert_eq!((main.color[3], minor.color[3]), (255, 255));
            assert!(main.width > minor.width);
        }
    }

    #[test]
    fn rails_have_their_own_switch_and_stand_out_from_the_roads() {
        let shown = |roads, rails| {
            let layers = Layers {
                roads,
                rails,
                ..Layers::default()
            };
            road_style(&LIGHT, layers, RoadClass::Rail).is_some()
        };
        assert!(!shown(Roads::All, false));
        assert!(shown(Roads::Off, true));
        for palette in [&LIGHT, &DARK] {
            let all = Layers {
                roads: Roads::All,
                rails: true,
                ..Layers::default()
            };
            let rail = road_style(palette, all, RoadClass::Rail).unwrap();
            let main = road_style(palette, all, RoadClass::Main).unwrap();
            assert_eq!(rail.color[3], 255);
            assert!(rail.width > main.width);
            assert_ne!(rail.color, main.color);
            // Fargen alene skiller dem ikke for alle. Svillene rekker ut på
            // begge sider av sporet, og de står tettere enn de er lange nok
            // til å gro sammen.
            assert!(RAIL_TIES.reach > 2.0 * rail.width);
            const { assert!(RAIL_TIES.every > 4.0 * RAIL_TIES.thick) };
        }
    }

    #[test]
    fn the_power_grid_has_its_own_switch_and_is_dashed() {
        for palette in [&LIGHT, &DARK] {
            let on = Layers {
                power: true,
                ..Layers::default()
            };
            assert!(road_style(palette, Layers::default(), RoadClass::Power).is_none());
            assert!(road_style(palette, on, RoadClass::Rail).is_none());
            let power = road_style(palette, on, RoadClass::Power).unwrap();
            assert_eq!(power.color[3], 255);
            assert!(![palette.road, palette.road_minor, palette.rail].contains(&power.color));
        }
        // Hullene synes, og det er mer strek enn hull.
        const { assert!(RAIL_TIES.gap >= 2.0 && RAIL_TIES.every > 4.0 * RAIL_TIES.gap) };
    }

    #[test]
    fn lakes_and_rivers_have_the_same_opaque_color_and_a_switch_each() {
        let lake = terrain().layers.len() - 1;
        for palette in [&LIGHT, &DARK] {
            let on = Layers::default();
            let river = road_style(palette, on, RoadClass::River).unwrap();
            assert_eq!(river.color, palette.water);
            assert_eq!(river.color[3], 255);
            assert_eq!(
                terrain_colors(palette, on, &terrain(), 1.0)[lake],
                palette.water
            );
            let dry = Layers { lakes: false, ..on };
            assert_eq!(terrain_colors(palette, dry, &terrain(), 1.0)[lake], [0; 4]);
            assert!(road_style(palette, dry, RoadClass::River).is_some());
            let still = Layers {
                rivers: false,
                ..on
            };
            assert!(road_style(palette, still, RoadClass::River).is_none());
        }
    }

    #[test]
    fn alpha_is_multiplied_into_the_color() {
        let all = Layers {
            elevation: true,
            ice: true,
            forest: true,
            urban: true,
            lakes: true,
            rivers: true,
            roads: Roads::Off,
            rails: false,
            power: false,
        };
        for palette in [&LIGHT, &DARK] {
            for color in terrain_colors(palette, all, &terrain(), 1.0) {
                // Ingen fargekanal kan være sterkere enn dekningen.
                assert!(color[..3].iter().all(|&part| part <= color[3]));
                assert!(color[3] > 0);
            }
        }
        let [r, _, _, a] = DARK.urban;
        let urban = terrain_colors(&DARK, all, &terrain(), 1.0)[3];
        assert_eq!(urban[0] as u16, (r as u16 * a as u16 + 127) / 255);
    }
}
