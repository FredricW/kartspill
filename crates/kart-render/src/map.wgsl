// Kartrenderer. Holder seg til det WebGL2 kan: ingen lagringsbuffere og
// ingen beregningsskyggere.

struct Globals {
    // Kartpunktet midt i visningen.
    center: vec2<f32>,
    // Klippenheter per kartenhet. y er allerede snudd.
    clip_per_unit: vec2<f32>,
    // Størrelsen på visningen i fysiske piksler.
    viewport_px: vec2<f32>,
    // Fysiske piksler per skjermpunkt. Linjebredder oppgis i skjermpunkter.
    pixels_per_point: f32,
    // Krumningen til kloden kartet ligger på: én delt på radien i
    // kartenheter. 0 gir et flatt kart.
    curve: f32,
    // Hjørnet til teksturen med styrken i kartenheter, og én delt på størrelsen.
    fade_origin: vec2<f32>,
    fade_per_unit: vec2<f32>,
    // Der kartet samles fra, og én delt på avstanden derfra til ytterkanten
    // av brettet.
    gather_origin: vec2<f32>,
    gather_per_unit: f32,
    // Hvor langt samlingen er kommet: 0 er spredt og usynlig, 1 er ferdig.
    gathered: f32,
    // Hjørnet og størrelsen til flaten ankrene i `unit_anchors` er oppgitt i.
    anchor_origin: vec2<f32>,
    anchor_size: vec2<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;
// Én piksel per flate. Spilltilstanden skrives hit, geometrien røres ikke.
// Terrenglagene tegnes med de samme skyggerne og en egen tekstur med én
// piksel per lag. Fargene der har alfa ganget inn.
@group(0) @binding(1) var feature_colors: texture_2d<f32>;
// Én piksel per flate: midten av brikken flaten hører til som andel av
// `anchor_size` i rødt og grønt, og i blått om brikken flytter seg når kartet
// samles. Resten av kartet kommer bare til syne.
@group(0) @binding(2) var unit_anchors: texture_2d<f32>;

// Hvor mye av kartet som er borte på hvert sted: ingenting på brettet og mer
// jo lenger unna. Fargene har alfa ganget inn, så resten ganges med alt.
@group(1) @binding(0) var fade_amount: texture_2d<f32>;
@group(1) @binding(1) var fade_sampler: sampler;

fn to_fade(position: vec2<f32>) -> vec2<f32> {
    return (position - globals.fade_origin) * globals.fade_per_unit;
}

// `pixel` er pikselen som tegnes. Der kartet er delvis borte får fargen litt
// støy, mindre enn ett trinn i en fargekanal. Uten den avrundes de jevne
// overgangene til synlige striper.
fn faded(color: vec4<f32>, at: vec2<f32>, pixel: vec2<f32>) -> vec4<f32> {
    let gone = textureSampleLevel(fade_amount, fade_sampler, at, 0.0).r;
    if gone <= 0.0 {
        return color;
    }
    if gone >= 1.0 || color.a <= 0.0 {
        return vec4<f32>(0.0);
    }
    let noise = fract(52.9829189 * fract(dot(pixel, vec2<f32>(0.06711056, 0.00583715))));
    return max(color * (1.0 - gone) + (noise - 0.5) / 255.0, vec4<f32>(0.0));
}

// Vinkelen fra midten der krumningen slutter. Samme tall som `LIMIT` i
// `kart_core::camera`.
const LIMIT: f32 = 1.2;

// Kartet krummer bort fra midten av visningen som på en klode sett rett
// ovenfra. Regnestykket er det samme som i `Camera::map_to_screen`.
fn to_clip(position: vec2<f32>) -> vec2<f32> {
    let offset = position - globals.center;
    let angle = length(offset) * globals.curve;
    var bulge = 1.0;
    if angle > LIMIT {
        bulge = (sin(LIMIT) + (angle - LIMIT) * cos(LIMIT)) / angle;
    } else if angle >= 1e-3 {
        bulge = sin(angle) / angle;
    }
    return offset * bulge * globals.clip_per_unit;
}

// Kartet samles i en bølge fra `gather_origin` og utover. Brikkene kommer
// først: de ligger spredt og forminsket, og glir på plass. Grensene og
// terrenget tegnes inn like bak. Tallene er andeler av hele samlingen.
//
// Så lenge bølgen bruker på å nå ytterkanten av brettet.
const WAVE: f32 = 0.5;
// Så lenge bruker én brikke på å komme på plass.
const SETTLE: f32 = 0.32;
// Så lenge etter brikken begynner strekene å komme, og så lenge bruker de.
const INK_LAG: f32 = 0.16;
const INK: f32 = 0.34;
// Hvor mye lenger fra midten en brikke ligger før den er samlet, og hvor
// stor den er da.
const APART: f32 = 0.3;
const SHRUNK: f32 = 0.72;

// Avstanden fra der kartet samles, der 1 er ytterkanten av brettet. Det som
// ligger utenfor kommer sammen med ytterkanten.
fn outward(position: vec2<f32>) -> f32 {
    return min(length(position - globals.gather_origin) * globals.gather_per_unit, 1.0);
}

// Hvor mye av strekene og terrenget som er tegnet inn på et sted.
fn inked(position: vec2<f32>) -> f32 {
    if globals.gathered >= 1.0 {
        return 1.0;
    }
    let t = clamp((globals.gathered - outward(position) * WAVE - INK_LAG) / INK, 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

struct FillOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) color: vec4<f32>,
    @location(1) fade: vec2<f32>,
    // Hvor mye av flaten som synes mens kartet samles.
    @location(2) shown: f32,
};

@vertex
fn vs_fill(@location(0) position: vec2<f32>, @location(1) feature: u32) -> FillOutput {
    var placed = position;
    var shown = 1.0;
    if globals.gathered < 1.0 {
        let piece = textureLoad(unit_anchors, vec2<i32>(i32(feature), 0), 0);
        if piece.z > 0.5 {
            let anchor = globals.anchor_origin + piece.xy * globals.anchor_size;
            let t = clamp((globals.gathered - outward(anchor) * WAVE) / SETTLE, 0.0, 1.0);
            if t < 1.0 {
                // Brikken bremser inn mot plassen sin.
                let left = (1.0 - t) * (1.0 - t) * (1.0 - t);
                let from_origin = anchor - globals.gather_origin;
                placed = globals.gather_origin + from_origin * (1.0 + APART * left)
                    + (position - anchor) * mix(1.0, SHRUNK, left);
                shown = min(t * 2.5, 1.0);
            }
        } else {
            shown = inked(position);
        }
    }
    var out: FillOutput;
    out.position = vec4<f32>(to_clip(placed), 0.0, 1.0);
    out.color = textureLoad(feature_colors, vec2<i32>(i32(feature), 0), 0);
    // Styrken følger flaten, ikke stedet den ligger på underveis.
    out.fade = to_fade(position);
    out.shown = shown;
    return out;
}

@fragment
fn fs_fill(in: FillOutput) -> @location(0) vec4<f32> {
    return faded(in.color * in.shown, in.fade, in.position.xy);
}

struct LineOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) color: vec4<f32>,
    @location(1) fade: vec2<f32>,
    @location(2) shown: f32,
};

// Hvert linjestykke er én instans. De seks hjørnene i firkanten regnes ut i
// skjermrommet, så bredden er den samme på alle zoomnivåer.
@vertex
fn vs_line(
    @builtin(vertex_index) corner: u32,
    @location(0) segment: vec4<f32>,
    @location(1) width: f32,
    @location(2) color: vec4<f32>,
) -> LineOutput {
    let a = to_clip(segment.xy);
    let b = to_clip(segment.zw);
    let half_viewport = globals.viewport_px * 0.5;
    let a_px = a * half_viewport;
    let b_px = b * half_viewport;
    var direction = b_px - a_px;
    let length = max(length(direction), 1e-6);
    direction = direction / length;
    let normal = vec2<f32>(-direction.y, direction.x);

    // Hjørnene 0..5 danner to trekanter: (a-, a+, b-) og (b-, a+, b+).
    let at_b = corner == 2u || corner == 3u || corner == 5u;
    let side = select(-1.0, 1.0, corner == 1u || corner == 4u || corner == 5u);
    let half_width = width * globals.pixels_per_point * 0.5;
    let along = select(-half_width, half_width, at_b);
    let base = select(a_px, b_px, at_b);
    let position_px = base + direction * along + normal * side * half_width;

    var out: LineOutput;
    let clip = position_px / half_viewport;
    out.position = vec4<f32>(clip, 0.0, 1.0);
    out.color = color;
    let end = select(segment.xy, segment.zw, at_b);
    out.fade = to_fade(end);
    out.shown = inked(end);
    return out;
}

@fragment
fn fs_line(in: LineOutput) -> @location(0) vec4<f32> {
    return faded(in.color * in.shown, in.fade, in.position.xy);
}
