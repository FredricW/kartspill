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
    // Fargeendringene som brer seg over kartet: stedet hver av dem går ut
    // fra, og hvor langt den er kommet, i kartenheter.
    floods: array<vec4<f32>, 4>,
    // Omrisset som tegnes oppå kartet. Fargen har alfa ganget inn.
    outline_color: vec4<f32>,
    // Bredden i skjermpunkter, og lengden av en strek og mellomrommet etter.
    outline_width: f32,
    outline_period: f32,
    // Hvor mye av perioden streken fyller. 1 gir en hel linje.
    outline_dash: f32,
    // Hvor langt mønsteret har vandret, i perioder.
    outline_phase: f32,
    // Bredden på kanten av en fargeendring, i kartenheter.
    flood_edge: f32,
    // Lysningen som går over kartet: hvor sterk den er, stedet den går ut
    // fra, hvor langt fronten er kommet og hvor bredt lyset er bak den.
    glint_strength: f32,
    glint_origin: vec2<f32>,
    glint_radius: f32,
    glint_width: f32,
    // Hvor mye av bredden sin veiene tegnes med. De er tynnere når kartet
    // vises langt unna.
    road_width: f32,
    // Svillene på tvers av jernbanen: avstanden mellom dem i kartenheter,
    // hvor mye annenhver er tonet ut, og tykkelsen langs sporet og lengden
    // på tvers i skjermpunkter. Uten lengde tegnes ingen.
    tie_period: f32,
    tie_fade: f32,
    tie_thick: f32,
    tie_reach: f32,
};

@group(0) @binding(0) var<uniform> globals: Globals;
// Tre piksler per flate, under hverandre: fargen, fargen den hadde før, og i
// rødt hvilken av `floods` som bytter den ene med den andre, og i grønt om
// lysningen faller på flaten. Spilltilstanden
// skrives hit, geometrien røres ikke. Terrenglagene tegnes med de samme
// skyggerne og en egen tekstur med tre piksler per lag. Fargene der har alfa
// ganget inn.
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

// En flate som bytter farge gjør det fra et punkt og utover, som maling som
// flyter ut. `flood` er stedet endringen går ut fra og hvor langt den er
// kommet, og `at` er stedet som tegnes. Fronten er litt lysere enn fargene
// på hver side av den.
const CREST: f32 = 0.22;

fn flooded(color: vec4<f32>, before: vec4<f32>, flood: vec3<f32>, at: vec2<f32>) -> vec4<f32> {
    let reached = (flood.z - distance(at, flood.xy)) / globals.flood_edge;
    if reached >= 1.0 {
        return color;
    }
    let t = clamp(reached, 0.0, 1.0);
    let mixed = mix(before, color, t * t * (3.0 - 2.0 * t));
    return mix(mixed, vec4<f32>(mixed.a), CREST * 4.0 * t * (1.0 - t));
}

// En lysning går over kartet som et bånd: skarpest like bak fronten, og så
// dør den ut. Den lyser opp fargen som ligger der, så terrenget og fargene
// synes gjennom den. `at` er stedet som tegnes, og `takes` er hvor mye av
// lyset det tar imot.
//
// Så langt bak fronten er lyset sterkest, som andel av bredden.
const GLINT_PEAK: f32 = 0.18;
// Så mye av lyset er hvitt. Resten gjør fargen sterkere.
const GLINT_WHITE: f32 = 0.35;

fn glinted(color: vec4<f32>, at: vec2<f32>, takes: f32) -> vec4<f32> {
    if globals.glint_strength <= 0.0 || takes <= 0.0 {
        return color;
    }
    let behind = (globals.glint_radius - distance(at, globals.glint_origin)) / globals.glint_width;
    if behind <= 0.0 || behind >= 1.0 {
        return color;
    }
    let light = globals.glint_strength * takes * smoothstep(0.0, GLINT_PEAK, behind)
        * (1.0 - smoothstep(GLINT_PEAK, 1.0, behind));
    let lifted = min(color * (1.0 + light), vec4<f32>(color.a));
    return mix(lifted, vec4<f32>(color.a), GLINT_WHITE * light);
}

// Hvor mye av lysningen et sted tar imot etter hvor dempet kartet er der:
// alt på brettet, og ingenting et lite stykke utenfor. Strekene og terrenget
// vet ikke selv om de ligger på brettet.
fn undimmed(fade: vec2<f32>) -> f32 {
    let gone = textureSampleLevel(fade_amount, fade_sampler, fade, 0.0).r;
    return clamp(1.0 - gone * 10.0, 0.0, 1.0);
}

struct FillOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) color: vec4<f32>,
    @location(1) fade: vec2<f32>,
    // Hvor mye av flaten som synes mens kartet samles.
    @location(2) shown: f32,
    // Fargen flaten hadde før, og fargeendringen som bytter den ut.
    @location(3) @interpolate(flat) before: vec4<f32>,
    @location(4) @interpolate(flat) flood: vec3<f32>,
    // Stedet på kartet, som fargeendringen måles fra.
    @location(5) at: vec2<f32>,
    // Om lysningen faller på flaten.
    @location(6) @interpolate(flat) lit: f32,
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
    out.before = textureLoad(feature_colors, vec2<i32>(i32(feature), 1), 0);
    let state = textureLoad(feature_colors, vec2<i32>(i32(feature), 2), 0);
    let flood = u32(state.r * 255.0 + 0.5);
    out.lit = step(0.5, state.g);
    // En flate uten fargeendring har alt fått fargen sin.
    out.flood = vec3<f32>(0.0, 0.0, 1e30);
    if flood < 4u {
        out.flood = globals.floods[flood].xyz;
    }
    // Styrken og fargeendringen følger flaten, ikke stedet den ligger på
    // underveis.
    out.fade = to_fade(position);
    out.at = position;
    out.shown = shown;
    return out;
}

@fragment
fn fs_fill(in: FillOutput) -> @location(0) vec4<f32> {
    let takes = in.lit * undimmed(in.fade);
    let color = glinted(flooded(in.color, in.before, in.flood, in.at), in.at, takes);
    return faded(color * in.shown, in.fade, in.position.xy);
}

struct LineOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) color: vec4<f32>,
    @location(1) fade: vec2<f32>,
    @location(2) shown: f32,
    // Stedet på kartet, som lysningen måles fra.
    @location(3) at: vec2<f32>,
};

// Ett hjørne i firkanten rundt et linjestykke, og om det ligger i enden av
// stykket eller i begynnelsen.
struct Corner {
    clip: vec2<f32>,
    at_b: bool,
    // Hvor langt hjørnet ligger fra midten av streken, i fysiske piksler.
    // Fortegnet sier hvilken side.
    across: f32,
    // Hvor langt forbi enden av stykket hjørnet ligger, i fysiske piksler.
    past: f32,
    // Fysiske piksler per kartenhet langs stykket.
    stretch: f32,
};

// De seks hjørnene i firkanten regnes ut i skjermrommet, så bredden er den
// samme på alle zoomnivåer. `width` er i skjermpunkter.
fn line_corner(corner: u32, segment: vec4<f32>, width: f32) -> Corner {
    return wide_corner(corner, segment, width, width);
}

// Som `line_corner`, men firkanten er `reach` skjermpunkter på tvers. Forbi
// endene rekker den fortsatt en halv `width`.
fn wide_corner(corner: u32, segment: vec4<f32>, width: f32, reach: f32) -> Corner {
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
    let half_reach = reach * globals.pixels_per_point * 0.5;
    let base = select(a_px, b_px, at_b);
    let position_px = base
        + direction * select(-half_width, half_width, at_b)
        + normal * side * half_reach;
    let stretch = length / max(distance(segment.xy, segment.zw), 1e-12);
    return Corner(position_px / half_viewport, at_b, side * half_reach, half_width, stretch);
}

fn line_vertex(corner: u32, segment: vec4<f32>, width: f32, color: vec4<f32>) -> LineOutput {
    let placed = line_corner(corner, segment, width);
    var out: LineOutput;
    out.position = vec4<f32>(placed.clip, 0.0, 1.0);
    out.color = color;
    let end = select(segment.xy, segment.zw, placed.at_b);
    out.fade = to_fade(end);
    out.shown = inked(end);
    out.at = end;
    return out;
}

// Hvert linjestykke er én instans.
@vertex
fn vs_line(
    @builtin(vertex_index) corner: u32,
    @location(0) segment: vec4<f32>,
    @location(1) width: f32,
    @location(2) color: vec4<f32>,
) -> LineOutput {
    return line_vertex(corner, segment, width, color);
}

// En vei er en strek som en grense, men bredden følger hvor nært kartet
// vises.
@vertex
fn vs_road(
    @builtin(vertex_index) corner: u32,
    @location(0) segment: vec4<f32>,
    @location(1) width: f32,
    @location(2) color: vec4<f32>,
) -> LineOutput {
    return line_vertex(corner, segment, width * globals.road_width, color);
}

@fragment
fn fs_line(in: LineOutput) -> @location(0) vec4<f32> {
    return faded(glinted(in.color, in.at, undimmed(in.fade)) * in.shown, in.fade, in.position.xy);
}

struct RailOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) color: vec4<f32>,
    @location(1) fade: vec2<f32>,
    @location(2) shown: f32,
    @location(3) at: vec2<f32>,
    // Hvor langt fra midten av sporet stedet ligger, i fysiske piksler.
    @location(4) across: f32,
    // Hvor langt ute på sporet stedet ligger, i kartenheter.
    @location(5) along: f32,
    // Halve bredden av sporet i fysiske piksler, og fysiske piksler per
    // kartenhet langs stykket.
    @location(6) @interpolate(flat) half_width: f32,
    @location(7) @interpolate(flat) stretch: f32,
    // Hvor lange hullene i en stiplet strek er, i fysiske piksler. Null for
    // jernbanen, som har sviller i stedet.
    @location(8) @interpolate(flat) gap: f32,
};

// Jernbanen er en strek som en vei, med sviller på tvers. Firkanten er så
// bred som svillene er lange, og `fs_rail` fyller sporet i midten og
// svillene. `along` er hvor langt ute på sporet stykket begynner.
//
// Kraftnettet tegnes på samme måte, men har hull i streken der jernbanen har
// sviller. `gap` er lengden av hullene i skjermpunkter.
@vertex
fn vs_rail(
    @builtin(vertex_index) corner: u32,
    @location(0) segment: vec4<f32>,
    @location(1) width: f32,
    @location(2) color: vec4<f32>,
    @location(3) along: f32,
    @location(4) gap: f32,
) -> RailOutput {
    let track = width * globals.road_width;
    // Kanten av sporet jevnes ut i `fs_rail`, så firkanten må rekke litt
    // utenfor den.
    let reach = max(track + 2.0 / globals.pixels_per_point, globals.tie_reach);
    let placed = wide_corner(corner, segment, track, reach);
    let end = select(segment.xy, segment.zw, placed.at_b);
    let stretch = max(placed.stretch, 1e-12);
    var out: RailOutput;
    out.position = vec4<f32>(placed.clip, 0.0, 1.0);
    out.color = color;
    out.fade = to_fade(end);
    out.shown = inked(end);
    out.at = end;
    out.across = placed.across;
    out.along = along
        + select(0.0, distance(segment.xy, segment.zw), placed.at_b)
        + select(-placed.past, placed.past, placed.at_b) / stretch;
    out.half_width = placed.past;
    out.stretch = stretch;
    out.gap = gap * globals.pixels_per_point;
    return out;
}

@fragment
fn fs_rail(in: RailOutput) -> @location(0) vec4<f32> {
    let color =
        faded(glinted(in.color, in.at, undimmed(in.fade)) * in.shown, in.fade, in.position.xy);
    // Kantene er én fysisk piksel myke.
    let track = 1.0 - smoothstep(in.half_width - 0.5, in.half_width + 0.5, abs(in.across));
    let dashed = in.gap > 0.0;
    if globals.tie_reach <= 0.0 && !dashed {
        return color * track;
    }
    let turn = in.along / globals.tie_period;
    let nearest = round(turn);
    let off = abs(turn - nearest) * globals.tie_period * in.stretch;
    // Svillene tynnes ikke med sporet. Langt unna er det de som viser at
    // streken er en jernbane.
    let half_tie = select(globals.tie_thick * globals.pixels_per_point, in.gap, dashed) * 0.5;
    var tie = 1.0 - smoothstep(half_tie - 0.5, half_tie + 0.5, off);
    // Annenhver sville tones ut før avstanden mellom dem dobles.
    if fract(nearest * 0.5) > 0.25 {
        tie *= 1.0 - globals.tie_fade;
    }
    return color * select(max(track, tie), track * (1.0 - tie), dashed);
}

struct OutlineOutput {
    @builtin(position) position: vec4<f32>,
    // Hvor langt rundt ringen stedet ligger, i perioder av strekmønsteret.
    @location(0) along: f32,
    // Ringen er kortere enn én periode. Den får ingen streker.
    @location(1) @interpolate(flat) short: f32,
};

// Så tynt tegnes omrisset der kanten ligger tettest, som andel av bredden
// langs en enslig grense.
const THINNEST: f32 = 0.35;

// Omrisset rundt en flate, med streker som vandrer rundt. Hvert linjestykke
// er én instans. `turns` er hvor langt rundt ringen stykket begynner og
// slutter, fra 0 til 1, `ring` er lengden av ringen i kartenheter, og
// `weight` er hvor bredt kanten kan tegnes her, fra 0 til 1. Der kanten
// ligger tett, som i en fjordkyst, ville en bred strek grodd igjen.
@vertex
fn vs_outline(
    @builtin(vertex_index) corner: u32,
    @location(0) segment: vec4<f32>,
    @location(1) turns: vec2<f32>,
    @location(2) ring: f32,
    @location(3) weight: f32,
) -> OutlineOutput {
    let width = globals.outline_width * max(weight, THINNEST);
    let placed = line_corner(corner, segment, width);
    // Et helt antall perioder går rundt ringen, så mønsteret møter seg selv.
    let points_per_unit =
        globals.clip_per_unit.x * globals.viewport_px.x * 0.5 / globals.pixels_per_point;
    let periods = ring * points_per_unit / max(globals.outline_period, 1.0);
    var out: OutlineOutput;
    out.position = vec4<f32>(placed.clip, 0.0, 1.0);
    out.along = select(turns.x, turns.y, placed.at_b) * max(round(periods), 1.0);
    out.short = select(0.0, 1.0, periods < 1.0);
    return out;
}

@fragment
fn fs_outline(in: OutlineOutput) -> @location(0) vec4<f32> {
    let dash = globals.outline_dash;
    if dash >= 1.0 {
        return globals.outline_color;
    }
    if in.short > 0.5 {
        return vec4<f32>(0.0);
    }
    // Endene av en strek er ett skjermpunkt myke.
    let soft = 1.0 / max(globals.outline_period, 1.0);
    let t = fract(in.along - globals.outline_phase);
    let lit = smoothstep(0.0, soft, t) * (1.0 - smoothstep(dash - soft, dash, t));
    return globals.outline_color * lit;
}
