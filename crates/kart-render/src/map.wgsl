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
    // Hvor sterkt relieffet skygger kartet. 0 gir et kart uten skygger.
    relief_strength: f32,
    // Hjørnet til høydeteksturen i kartenheter, og én delt på størrelsen.
    relief_origin: vec2<f32>,
    relief_per_unit: vec2<f32>,
    // Retningen mot sola, med x mot høyre, y nedover på kartet og z opp.
    sun: vec3<f32>,
    // Hvor mye brattere bakken er i skyggene enn i virkeligheten.
    relief_steep: f32,
    // Nivået i høydeteksturen skyggene leses fra, og nivået hjørnene i det
    // hevede kartet leser høyden fra. Kameraet leser det samme.
    relief_level: f32,
    lift_level: f32,
    // Sinus og cosinus til vinkelen kartet er vippet bakover.
    tilt: vec2<f32>,
    // Avstanden fra øyet til midten av kartet, i fysiske piksler.
    eye: f32,
    // Fysiske piksler per meter over havet på det hevede kartet.
    lift: f32,
    // Bildet kartet tegnes i før det heves, er større enn visningen. Dette er
    // hvor mange ganger større det er.
    overscan: vec2<f32>,
    // Hvor mye liene mot sola lysner, mot hvor mye de i skyggen mørkner.
    relief_glow: f32,
    // Bredden på de fineste rutene i høydeteksturen, i kartenheter.
    relief_cell: f32,
    // De finere lagene: én delt på størrelsen til teksturen i kartenheter, og
    // hvor fort laget tones ut fra kanten av vinduet. Så selve vinduet, i
    // kartenheter fra hjørnet av høydene.
    near_scale: array<vec4<f32>, 3>,
    near_window: array<vec4<f32>, 3>,
    // Fargen på snøen, og hvor godt den dekker.
    snow: vec4<f32>,
    // Bredden på rutene i det fineste laget, i kartenheter. Lien får renner
    // som er for smale for høydene, og bredden på dem regnes herfra.
    finest: f32,
    // Hvor dype rennene er, hvor mørk en slagskygge er, og hvor mye dalene
    // mørkner og ryggene lysner.
    gullies: f32,
    shadow: f32,
    depth: f32,
    // Hvor mye det som ligger lengst unna, forsvinner i disen.
    haze: f32,
    // Hvor mye fjellet mørkner fra lavlandet og opp mot snøen.
    rock: f32,
    // Fargen på havet der det er grunnest og dypest, med alfa ganget inn.
    sea_shallow: vec4<f32>,
    sea_deep: vec4<f32>,
    // Hjørnet til teksturen med dybdene i kartenheter, og én delt på størrelsen.
    sea_origin: vec2<f32>,
    sea_per_unit: vec2<f32>,
    // Hvor tydelig formene på havbunnen er, og hvor sterkt havet glitrer.
    sea_fade_origin: vec2<f32>,
    sea_fade_per_unit: vec2<f32>,
    sea_relief: f32,
    sea_glitter: f32,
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

// Høyden over havet i meter.
@group(2) @binding(0) var relief: texture_2d<f32>;
@group(2) @binding(1) var relief_sampler: sampler;
// Det som skiller hvert finere lag fra de grovere, rundt det spilleren ser.
// Flisene ligger i ring, så teksturene leses om og om igjen.
@group(2) @binding(2) var near_0: texture_2d<f32>;
@group(2) @binding(3) var near_1: texture_2d<f32>;
@group(2) @binding(4) var near_2: texture_2d<f32>;
@group(2) @binding(5) var near_sampler: sampler;
// Høyden snøen begynner på i meter, over hele kartet.
@group(2) @binding(6) var snow_line: texture_2d<f32>;

// Lyset over det som er på skjermen, fra `fs_light`: skyggen i rødt, lyset i
// grønt, snøen i blått og det bare fjellet i alfa. Flatene og terrenglagene leser det samme bildet.
@group(2) @binding(0) var light: texture_2d<f32>;
@group(2) @binding(1) var light_sampler: sampler;

// Havet: hvor dypt det er i rødt, og hvor mye dypere det blir mot høyre og
// nedover på kartet i grønt og blått. Alfa er null inne på land. Se `Sea` i kart-core.
@group(2) @binding(0) var sea: texture_2d<f32>;
@group(2) @binding(1) var sea_sampler: sampler;

// Hvor mye av hver farge skyggen tar. Den tar minst av det blå, som himmelen
// lyser opp i en virkelig skygge. På snø er skyggen enda blåere.
const SHADE: vec3<f32> = vec3<f32>(1.0, 0.94, 0.8);
const SNOW_SHADE: vec3<f32> = vec3<f32>(1.0, 0.84, 0.56);
const DARKEST: f32 = 0.75;
// Hvor mye av hver farge det bare fjellet tar.
const ROCK: vec3<f32> = vec3<f32>(1.0, 1.0, 0.78);

// Hvor mye av et finere lag som er med på et sted. `at` er i kartenheter fra
// hjørnet av høydene. Laget tones ut mot kanten av vinduet.
fn near_share(at: vec2<f32>, layer: i32, share: f32) -> f32 {
    let window = globals.near_window[layer];
    let inside = min(at - window.xy, window.zw - at);
    return share * clamp(min(inside.x, inside.y) * globals.near_scale[layer].z, 0.0, 1.0);
}

// Høyden over havet i meter på et nivå, som `Heights::at` i kart-core. Et
// negativt nivå bruker de finere lagene.
fn height_at(map: vec2<f32>, level: f32) -> f32 {
    let at = map - globals.relief_origin;
    var height = textureSampleLevel(relief, relief_sampler, at * globals.relief_per_unit, max(level, 0.0)).r;
    if level < 0.0 {
        height += near_share(at, 0, min(-level, 1.0))
            * textureSampleLevel(near_0, near_sampler, at * globals.near_scale[0].xy, 0.0).r;
    }
    if level < -1.0 {
        height += near_share(at, 1, min(-level - 1.0, 1.0))
            * textureSampleLevel(near_1, near_sampler, at * globals.near_scale[1].xy, 0.0).r;
    }
    if level < -2.0 {
        height += near_share(at, 2, min(-level - 2.0, 1.0))
            * textureSampleLevel(near_2, near_sampler, at * globals.near_scale[2].xy, 0.0).r;
    }
    return height;
}

// Hvor mye høyden øker mot høyre og nedover på kartet, i meter per kartenhet,
// målt over rutene på et nivå.
fn slope_at(at: vec2<f32>, level: f32) -> vec2<f32> {
    let reach = globals.relief_cell * exp2(level);
    let x = vec2<f32>(reach, 0.0);
    let y = vec2<f32>(0.0, reach);
    return vec2<f32>(
        height_at(at + x, level) - height_at(at - x, level),
        height_at(at + y, level) - height_at(at - y, level),
    ) / (2.0 * reach);
}

// Lyset og snøen på et sted, fra bildet `fs_light` tegnet. `lit` er stedet i
// det, i klippekoordinater. En flat slette beholder fargen sin, en li mot sola
// blir lysere og en li i skyggen mørkere.
//
// Alt her er en vekt og et tillegg på fargen. Da blir det likt om et
// gjennomsiktig lag lyses opp før eller etter at det er lagt på kartet.
fn sunlit(color: vec4<f32>, lit: vec3<f32>) -> vec4<f32> {
    if globals.relief_strength <= 0.0 || color.a <= 0.0 {
        return color;
    }
    let uv = lit.xy / lit.z * vec2<f32>(0.5, -0.5) + 0.5;
    let here = textureSampleLevel(light, light_sampler, uv, 0.0);
    let covered = here.b * globals.snow.a;
    // Fjellet under snøen er bart og mørkere enn lavlandet.
    let bare = color.rgb * (1.0 - globals.rock * here.a * ROCK);
    let ground = mix(bare, globals.snow.rgb * color.a, covered);
    let shaded = vec4<f32>(ground * (1.0 - here.r * mix(SHADE, SNOW_SHADE, covered)), color.a);
    // Lyset gjør fargen sterkere, og bare litt hvitere. Da synes det også på
    // de mørke fargene.
    let lifted = min(shaded * vec4<f32>(vec3<f32>(1.0 + 1.6 * here.g), 1.0), vec4<f32>(color.a));
    return mix(lifted, vec4<f32>(color.a), 0.2 * here.g);
}

fn to_fade(position: vec2<f32>) -> vec2<f32> {
    return (position - globals.fade_origin) * globals.fade_per_unit;
}

// Der kartet er delvis borte får fargen litt
// støy, mindre enn ett trinn i en fargekanal. Uten den avrundes de jevne
// overgangene til synlige striper.
// `pixel` er pikselen som tegnes.
fn faded(color: vec4<f32>, at: vec2<f32>, pixel: vec2<f32>) -> vec4<f32> {
    var gone = textureSampleLevel(fade_amount, fade_sampler, at, 0.0).r;
    if globals.tilt.x > 0.0 {
        gone = max(gone, over_horizon(at / globals.fade_per_unit + globals.fade_origin));
    }
    return dithered(color, gone, pixel);
}

fn dithered(color: vec4<f32>, gone: f32, pixel: vec2<f32>) -> vec4<f32> {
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

// Stedet på kloden for et punkt på kartet, i fysiske piksler fra midten av
// visningen: x mot høyre, y oppover på kartet og z opp fra det. Kartet krummer
// bort fra midten som på en klode sett rett ovenfra. Regnestykket for x og y
// er det samme som i `Camera::map_to_screen`.
fn on_globe(position: vec2<f32>) -> vec3<f32> {
    let offset = position - globals.center;
    let angle = length(offset) * globals.curve;
    var bulge = 1.0;
    var drop = 0.0;
    if angle > LIMIT {
        bulge = (sin(LIMIT) + (angle - LIMIT) * cos(LIMIT)) / angle;
        drop = 1.0 - cos(LIMIT) + (angle - LIMIT) * sin(LIMIT);
    } else if angle >= 1e-3 {
        bulge = sin(angle) / angle;
        drop = 1.0 - cos(angle);
    }
    let pixels = globals.clip_per_unit * globals.viewport_px * 0.5;
    var z = 0.0;
    if globals.curve > 0.0 {
        z = -drop * pixels.x / globals.curve;
    }
    return vec3<f32>(offset * bulge * pixels, z);
}

// Hvor et sted fra `on_globe` havner i bildet når kartet er vippet, i fysiske
// piksler fra midten, og hvor langt unna øyet det ligger. 1 er midten.
fn seen(place: vec3<f32>) -> vec3<f32> {
    let away = 1.0 + (place.y * globals.tilt.x - place.z * globals.tilt.y) / globals.eye;
    return vec3<f32>(place.x, place.y * globals.tilt.y + place.z * globals.tilt.x, away);
}

// Klippekoordinatene til et punkt på kartet.
fn to_clip(position: vec2<f32>) -> vec4<f32> {
    let place = on_globe(position);
    if globals.tilt.x <= 0.0 {
        return vec4<f32>(place.xy / (globals.viewport_px * 0.5), 0.0, 1.0);
    }
    let at = seen(place);
    return vec4<f32>(at.xy / (globals.viewport_px * 0.5), at.z * 0.5, at.z);
}

// Om et sted er gjemt bak kloden når kartet er vippet. Overgangen er myk, så
// kartet toner ut mot horisonten.
fn over_horizon(position: vec2<f32>) -> f32 {
    if globals.curve <= 0.0 {
        return 0.0;
    }
    let radius = globals.clip_per_unit.x * globals.viewport_px.x * 0.5 / globals.curve;
    let place = on_globe(position);
    let up = (place + vec3<f32>(0.0, 0.0, radius)) / radius;
    let eye = vec3<f32>(0.0, -globals.tilt.x, globals.tilt.y) * globals.eye;
    return 1.0 - smoothstep(0.0, 0.12, dot(up, normalize(eye - place)));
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
    // Stedet i bildet med lyset, i klippekoordinater. En brikke som er på vei
    // på plass, har med seg lyset den skal ha der.
    @location(7) sun: vec3<f32>,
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
    out.position = to_clip(placed);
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
    out.sun = to_clip(position).xyw;
    return out;
}

@fragment
fn fs_fill(in: FillOutput) -> @location(0) vec4<f32> {
    let takes = in.lit * undimmed(in.fade);
    let flat = sunlit(flooded(in.color, in.before, in.flood, in.at), in.sun);
    let color = glinted(flat, in.at, takes);
    return faded(color * in.shown, in.fade, in.position.xy);
}

// Fjerner havet under en flate før den tegnes. Ellers skinner det gjennom
// landet der kartet tones ut.
@fragment
fn fs_erase(in: FillOutput) -> @location(0) vec4<f32> {
    return vec4<f32>(0.0, 0.0, 0.0, in.shown);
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
const NEAR: f32 = 0.05;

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
    var a4 = to_clip(segment.xy);
    var b4 = to_clip(segment.zw);
    // Et stykke som går bak øyet når kartet er vippet, kuttes foran det.
    if a4.w < NEAR && b4.w < NEAR {
        a4 = vec4<f32>(4.0, 4.0, 0.0, 1.0);
        b4 = a4;
    } else if a4.w < NEAR {
        a4 = mix(b4, a4, (b4.w - NEAR) / (b4.w - a4.w));
    } else if b4.w < NEAR {
        b4 = mix(a4, b4, (a4.w - NEAR) / (a4.w - b4.w));
    }
    let a = a4.xy / a4.w;
    let b = b4.xy / b4.w;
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

// Det hevede kartet. Først tegnes hele kartet vippet, men flatt, til et bilde
// som er litt større enn visningen. Så legges bildet over et rutenett som
// dekker det, der hvert hjørne heves til høyden bakken har på stedet. Rutene
// er like store på skjermen, så det som ligger nært får flest hjørner.

@group(3) @binding(0) var image: texture_2d<f32>;
@group(3) @binding(1) var image_sampler: sampler;

struct RaisedOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    // Hvor langt unna øyet stedet ligger. 1 er midten av kartet.
    @location(1) away: f32,
};

// Stedet på kartet under en piksel i det flate bildet. `pixel` er i fysiske
// piksler fra midten, med y oppover.
struct Ground {
    hit: bool,
    // Kartpunktet, stedet på kloden og retningen rett opp fra det.
    map: vec2<f32>,
    place: vec3<f32>,
    up: vec3<f32>,
};

fn ground_at(pixel: vec2<f32>) -> Ground {
    let s = globals.tilt.x;
    let c = globals.tilt.y;
    // Strålen går fra øyet gjennom pikselen, og regnes fra pikselen. Øyet er
    // nesten uendelig langt unna når kartet ses rett ovenfra, og tallene
    // derfra ville vært for grove.
    let from_eye = vec3<f32>(0.0, -s, c) * globals.eye;
    let start = vec3<f32>(pixel.x, pixel.y * c, pixel.y * s);
    let ray = normalize(start - from_eye);
    let pixels = globals.clip_per_unit * globals.viewport_px * 0.5;
    var out: Ground;
    out.up = vec3<f32>(0.0, 0.0, 1.0);
    out.hit = ray.z < 0.0;
    var offset = vec2<f32>(0.0);
    if globals.curve > 0.0 {
        let radius = pixels.x / globals.curve;
        let b = -dot(start + vec3<f32>(0.0, 0.0, radius), ray);
        let k = dot(start, start) + 2.0 * radius * start.z;
        let inside = b * b - k;
        out.hit = inside > 0.0 && b > 0.0;
        if out.hit {
            out.place = start + ray * (k / (b + sqrt(inside)));
            out.up = (out.place + vec3<f32>(0.0, 0.0, radius)) / radius;
            let sine = length(out.place.xy) / radius;
            var flat = 1.0;
            if sine > 1e-3 {
                flat = asin(min(sine, 1.0)) / sine;
            }
            offset = out.place.xy * flat;
        }
    } else if out.hit {
        out.place = start - ray * (start.z / ray.z);
        offset = out.place.xy;
    }
    out.map = globals.center + offset / pixels;
    return out;
}

@vertex
fn vs_raised(@location(0) corner: vec2<f32>) -> RaisedOutput {
    let half = globals.viewport_px * 0.5;
    let pixel = (corner * 2.0 - 1.0) * half;
    let ground = ground_at(pixel);
    var out: RaisedOutput;
    out.uv = vec2<f32>(corner.x, 1.0 - corner.y);
    if !ground.hit {
        // Over horisonten er bildet tomt.
        out.position = vec4<f32>(pixel / half * globals.overscan, 1.0, 1.0);
        return out;
    }
    let height = height_at(ground.map, globals.lift_level);
    let at = seen(ground.place + ground.up * height * globals.lift);
    // Dybden går fra 0 ved NEAR til 1 ved FAR.
    let depth = (at.z - NEAR) * FAR / (FAR - NEAR);
    out.position = vec4<f32>(at.xy / half * globals.overscan, depth, at.z);
    out.away = at.z;
    return out;
}

const FAR: f32 = 20.0;
// Så langt unna øyet begynner disen, og så langt unna er den tettest. 1 er
// midten av kartet.
const HAZE_FROM: f32 = 1.05;
const HAZE_TO: f32 = 1.7;

// Det som ligger langt unna, blekner mot bakgrunnen, som i virkelig luft.
@fragment
fn fs_raised(in: RaisedOutput) -> @location(0) vec4<f32> {
    let haze = globals.haze * smoothstep(HAZE_FROM, HAZE_TO, in.away);
    return textureSample(image, image_sampler, in.uv) * (1.0 - haze);
}

// Lyset over kartet. Det regnes ut én gang for hver piksel før kartet tegnes,
// for hvert terrenglag dekker de samme pikslene om igjen.

struct LightOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) pixel: vec2<f32>,
};

// Én trekant som dekker hele bildet.
@vertex
fn vs_light(@builtin(vertex_index) index: u32) -> LightOutput {
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u)) * 2.0 - 1.0;
    var out: LightOutput;
    out.position = vec4<f32>(corner, 0.0, 1.0);
    out.pixel = corner * globals.viewport_px * 0.5;
    return out;
}

// To tilfeldige tall fra 0 til 1 for en rute.
fn scattered(cell: vec2<i32>) -> vec2<f32> {
    var n = bitcast<vec2<u32>>(cell) * vec2<u32>(1597334677u, 3812015801u);
    let mixed = (n.x ^ n.y) * 1597334677u;
    n = vec2<u32>(mixed, mixed * 3812015801u) >> vec2<u32>(8u);
    return vec2<f32>(n) / 16777216.0;
}

// Renner og rygger som følger fallet. `side` går på tvers av det, og `at` er
// stedet målt i bredden av en renne. Gir høyden fra -1 til 1, og hvor mye den
// endrer seg langs `side`. Hver rute har sine renner ut fra et punkt nær
// midten, og de fire nærmeste rutene glir over i hverandre.
fn gullies(at: vec2<f32>, side: vec2<f32>) -> vec2<f32> {
    let corner = floor(at - 0.5);
    let inside = at - 0.5 - corner;
    var sum = vec2<f32>(0.0);
    var weights = 1e-3;
    for (var index = 0; index < 4; index++) {
        let cell = vec2<i32>(index & 1, index >> 1u);
        let away = inside - vec2<f32>(cell);
        let near = max(1.0 - dot(away, away), 0.0);
        let weight = near * near;
        let turn = (dot(away, side) + scattered(vec2<i32>(corner) + cell).x) * 6.2831853;
        sum += vec2<f32>(cos(turn), -sin(turn)) * weight;
        weights += weight;
    }
    return sum / weights;
}

// Myk støy fra 0 til 1.
fn patches(at: vec2<f32>) -> f32 {
    let corner = vec2<i32>(floor(at));
    let t = fract(at);
    let s = t * t * (3.0 - 2.0 * t);
    let top = mix(scattered(corner).x, scattered(corner + vec2<i32>(1, 0)).x, s.x);
    let bottom = mix(scattered(corner + vec2<i32>(0, 1)).x, scattered(corner + vec2<i32>(1, 1)).x, s.x);
    return mix(top, bottom, s.y);
}

// Dybden og hellingen på et sted. Rutene er mye bredere enn en piksel, så de
// jevnes ut med en kubisk kurve. Fire lesninger mellom rutene gir det samme som
// seksten i dem.
fn sea_at(map: vec2<f32>) -> vec4<f32> {
    let size = vec2<f32>(textureDimensions(sea));
    let at = (map - globals.sea_origin) * globals.sea_per_unit * size - 0.5;
    let first = floor(at);
    let t = at - first;
    let w0 = (1.0 - t) * (1.0 - t) * (1.0 - t) / 6.0;
    let w1 = (4.0 - 6.0 * t * t + 3.0 * t * t * t) / 6.0;
    let w3 = t * t * t / 6.0;
    let w2 = 1.0 - w0 - w1 - w3;
    let left = w0 + w1;
    let right = w2 + w3;
    let a = (first - 0.5 + w1 / left) / size;
    let b = (first + 1.5 + w3 / right) / size;
    return (textureSampleLevel(sea, sea_sampler, a, 0.0) * left.x
        + textureSampleLevel(sea, sea_sampler, vec2<f32>(b.x, a.y), 0.0) * right.x) * left.y
        + (textureSampleLevel(sea, sea_sampler, vec2<f32>(a.x, b.y), 0.0) * left.x
        + textureSampleLevel(sea, sea_sampler, b, 0.0) * right.x) * right.y;
}

// Glitteret på havet: korte blink på bølgene. Bølgene ligger fast på kartet, og
// hvor på skjermen de er avgjør om de blinker. Da glitrer havet når kartet
// flytter seg, og ligger stille ellers. `pixel` er bredden av en piksel i
// kartenheter.
const WAVES: f32 = 24.0;

fn glitter(at: vec2<f32>, on_screen: vec2<f32>, pixel: f32) -> f32 {
    // Bølgene holder omtrent samme avstand på skjermen. Mellom to størrelser
    // glir den ene over i den andre.
    let scale = log2(pixel * WAVES * globals.pixels_per_point);
    var sum = 0.0;
    for (var octave = 0; octave < 2; octave++) {
        let level = floor(scale) + f32(octave);
        let width = exp2(level);
        let share = 1.0 - abs(scale - level);
        let from_corner = (at - globals.sea_origin) / width;
        let cell = floor(from_corner);
        // Glitteret ligger i flekker, som der vinden krusner havet.
        let ruffled = smoothstep(0.4, 0.7, patches(from_corner / 5.0));
        let luck = scattered(vec2<i32>(cell));
        let more = scattered(vec2<i32>(cell) + vec2<i32>(7919, 104729));
        let away = (from_corner - cell - 0.25 - 0.5 * luck) * vec2<f32>(1.0, 4.0);
        let size = 0.1 + 0.16 * more.y * more.y;
        let shape = 1.0 - smoothstep(0.3 * size, size, length(away));
        let turn = more.x + dot(on_screen, vec2<f32>(2.3, 3.7));
        let blink = max(cos(turn * 6.2831853), 0.0);
        sum += ruffled * shape * blink * blink * clamp(share, 0.0, 1.0);
    }
    return sum;
}

// Fargen på havet uten lys. Den endrer seg mest på grunnene, der det er mest å
// se.
fn sea_color(depth: f32) -> vec4<f32> {
    return mix(globals.sea_shallow, globals.sea_deep, (1.0 - exp(-3.2 * depth)) / 0.959);
}

// Så brede er rutene med dybder, i skjermpunkter, når formene på bunnen begynner
// å tones ut.
const SMOOTH: f32 = 12.0;
// Hvor mye av hver farge skyggene på bunnen tar.
const SEA_SHADE: vec3<f32> = vec3<f32>(1.0, 0.8, 0.6);

// Hvor mye bunnen lyses opp eller skygges, fra samme kant som fjellene. På nært
// hold er rutene så brede at formene bare ville sett ut som flekker.
fn bottom_light(here: vec4<f32>, pixel: f32) -> f32 {
    let slope = (here.yz * 255.0 - 128.0) / 127.0;
    let cell = 1.0 / (globals.sea_per_unit.x * f32(textureDimensions(sea).x));
    let sharp = clamp(SMOOTH * globals.pixels_per_point * pixel / cell, 0.3, 1.0);
    return clamp(dot(slope, globals.sun.xy) * globals.sea_relief * sharp, -0.6, 0.6);
}

// Havet ligger under hele kartet. Landet tegnes oppå, så kysten blir skarp.
@fragment
fn fs_sea(in: LightOutput) -> @location(0) vec4<f32> {
    let ground = ground_at(in.pixel);
    if !ground.hit {
        return vec4<f32>(0.0);
    }
    let here = sea_at(ground.map);
    var color = sea_color(here.x);
    let away = 1.0 + (ground.place.y * globals.tilt.x) / globals.eye;
    let pixel = 2.0 * away / (globals.clip_per_unit.x * globals.viewport_px.x);
    let sun = bottom_light(here, pixel);
    let lit = color.rgb * (1.0 + sun * select(SEA_SHADE, vec3<f32>(1.0), sun > 0.0));
    color = vec4<f32>(min(lit, vec3<f32>(color.a)), color.a);
    if globals.sea_glitter > 0.0 {
        let light = glitter(ground.map, in.pixel / globals.viewport_px, pixel);
        color = mix(color, vec4<f32>(color.a), light * globals.sea_glitter);
    }
    // `fade_amount` er her styrken til havet, som når lenger ut enn kartet.
    let far = (ground.map - globals.sea_fade_origin) * globals.sea_fade_per_unit;
    let gone = max(
        textureSampleLevel(fade_amount, fade_sampler, far, 0.0).r,
        over_horizon(ground.map),
    );
    return dithered(color * inked(ground.map) * here.a, gone, in.position.xy);
}

// Hvor mye av havfargen som legges oppå havene det spørres om.
const VEIL: f32 = 0.2;

// Formene på havbunnen, som skygger og lys oppå havene det spørres om.
@fragment
fn fs_seabed(in: LightOutput) -> @location(0) vec4<f32> {
    let ground = ground_at(in.pixel);
    if !ground.hit {
        return vec4<f32>(0.0);
    }
    let here = sea_at(ground.map);
    let away = 1.0 + (ground.place.y * globals.tilt.x) / globals.eye;
    let sun = bottom_light(here, 2.0 * away / (globals.clip_per_unit.x * globals.viewport_px.x));
    let dark = max(-sun, 0.0) * 0.8;
    let bright = max(sun, 0.0) * 0.6;
    let lit = vec4<f32>(vec3<f32>(bright), bright + dark * (1.0 - bright));
    // Et slør i havfargen, så dyphavet skiller seg fra grunnene.
    let shade = lit + sea_color(here.x) * VEIL * (1.0 - lit.a);
    return faded(shade * inked(ground.map) * here.a, to_fade(ground.map), in.position.xy);
}

// Så mange steder mot sola letes det etter fjell som skygger, og så mye lenger
// er hvert skritt enn det forrige.
const STEPS: i32 = 6;
const STRIDE: f32 = 2.0;
// Så høyt sola står når skyggene faller, som stigning. Den er lavere enn den
// som lyser på liene, så skyggene blir lange nok til å synes.
const LOW_SUN: f32 = 0.62;

@fragment
fn fs_light(in: LightOutput) -> @location(0) vec4<f32> {
    let ground = ground_at(in.pixel);
    if !ground.hit {
        return vec4<f32>(0.0);
    }
    let at = ground.map;
    let level = globals.relief_level;
    // Ingenting tegnes på havet og der kartet er tonet helt ut.
    if height_at(at, level + 3.0) <= 0.0
        || textureSampleLevel(fade_amount, fade_sampler, to_fade(at), 0.0).r >= 1.0 {
        return vec4<f32>(0.0);
    }
    let cell = globals.relief_cell * exp2(level);
    // De store formene sammen med de små: uten dem ser fjellene ut som en
    // jevn rynkete flate, og ikke som massiver med daler mellom.
    var fine = slope_at(at, level);
    let broad = slope_at(at, level + 2.0);
    let height = height_at(at, level);

    // Rennene. Høydene viser ikke noe så smalt, så de tegnes bare når spilleren
    // er så nær at det ellers ville vært tomt der, og bare i lier.
    var carved = 0.0;
    let away = 1.0 + (ground.place.y * globals.tilt.x) / globals.eye;
    let pixel = 2.0 * away / (globals.clip_per_unit.x * globals.viewport_px.x);
    let steep = length(fine);
    if globals.gullies > 0.0 && steep * globals.relief_steep > 0.08 {
        let from_corner = at - globals.relief_origin;
        let cut = steep * globals.gullies * smoothstep(0.08, 0.4, steep * globals.relief_steep);
        var width = globals.finest * 6.0;
        var strength = 1.0;
        for (var octave = 0; octave < 2; octave++) {
            let seen = strength * smoothstep(8.0, 24.0, width / pixel);
            if seen <= 0.0 {
                break;
            }
            let side = normalize(vec2<f32>(-fine.y, fine.x));
            let found = gullies(from_corner / width, side);
            fine += side * found.y * cut * seen;
            carved += found.x * seen;
            width *= 0.5;
            strength *= 0.55;
        }
    }

    let slope = (fine * 0.6 + broad * 0.8) * globals.relief_steep;
    let normal = normalize(vec3<f32>(-slope, 1.0));
    var sun = dot(normal, globals.sun) - globals.sun.z;

    // Slagskyggene. Lenger unna leses høydene fra et grovere nivå, så skyggen
    // er skarp ved fjellet og myk ytterst.
    if globals.shadow > 0.0 {
        let toward = normalize(globals.sun.xy);
        var reach = cell * 1.5;
        var hidden = 0.0;
        for (var step = 0; step < STEPS; step++) {
            let other = height_at(at + toward * reach, level + log2(reach / cell) * 0.6);
            let over = (other - height) * globals.relief_steep / reach - LOW_SUN;
            hidden = max(hidden, over);
            reach *= STRIDE;
        }
        let shadow = smoothstep(0.0, 0.35, hidden);
        sun = mix(sun, min(sun, 0.0) - globals.shadow, shadow);
    }

    // Dalene får mindre av himmelen enn ryggene. Et sted er en dal når det
    // ligger lavere enn gjennomsnittet rundt.
    let near_mean = height_at(at, level + 2.0) - height;
    let far_mean = height_at(at, level + 4.0) - height;
    let sunk = (near_mean / 4.0 + far_mean / 16.0) * globals.relief_steep / cell;
    sun -= globals.depth * clamp(sunk - 0.05 * carved * globals.gullies, -0.6, 0.8);

    // Skyggen flater ut mot DARKEST, så en stupbratt li fortsatt har farge og
    // former i seg.
    let dark = DARKEST * (1.0 - exp(min(sun, 0.0) * globals.relief_strength / DARKEST));
    let bright = clamp(sun * globals.relief_strength * globals.relief_glow, 0.0, 1.0);

    // Snøen ligger over snøgrensen, men ikke i de bratteste veggene. Toppene
    // og ryggene får snø før viddene, så fargene på brettet synes mellom dem.
    // Kanten er ujevn.
    let on_map = (at - globals.relief_origin) * globals.relief_per_unit;
    let line = textureSampleLevel(snow_line, relief_sampler, on_map, 0.0).r;
    let around = height_at(at, max(level, log2(globals.finest * 40.0 / globals.relief_cell)));
    let above = height - line + clamp((height - around) * 0.9, -0.25 * line, 0.2 * line);
    let spread = 40.0 + 0.07 * line;
    let cliff = smoothstep(0.8, 1.6, length(fine) * globals.relief_steep);
    var edge = above / spread;
    // Langt fra kanten har ujevnheten ikke noe å si.
    if abs(edge) < 2.5 {
        let from_corner = at - globals.relief_origin;
        for (var size = 4.0; size < 60.0; size *= 3.4) {
            let width = globals.finest * size;
            edge += (patches(from_corner / width) - 0.5) * 1.2
                * smoothstep(3.0, 8.0, width / pixel);
        }
        edge -= carved * 0.25;
    }
    let snow = smoothstep(-0.5, 0.7, edge) * (1.0 - 0.8 * cliff);
    let rock = max(smoothstep(0.2, 0.95, height / max(line, 1.0)), cliff);
    return vec4<f32>(dark, bright, snow, rock);
}
