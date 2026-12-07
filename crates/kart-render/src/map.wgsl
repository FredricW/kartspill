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
    _pad: f32,
};

@group(0) @binding(0) var<uniform> globals: Globals;
// Én piksel per flate. Spilltilstanden skrives hit, geometrien røres ikke.
// Terrenglagene tegnes med de samme skyggerne og en egen tekstur med én
// piksel per lag. Fargene der har alfa ganget inn.
@group(0) @binding(1) var feature_colors: texture_2d<f32>;

fn to_clip(position: vec2<f32>) -> vec2<f32> {
    return (position - globals.center) * globals.clip_per_unit;
}

struct FillOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) color: vec4<f32>,
};

@vertex
fn vs_fill(@location(0) position: vec2<f32>, @location(1) feature: u32) -> FillOutput {
    var out: FillOutput;
    out.position = vec4<f32>(to_clip(position), 0.0, 1.0);
    out.color = textureLoad(feature_colors, vec2<i32>(i32(feature), 0), 0);
    return out;
}

@fragment
fn fs_fill(in: FillOutput) -> @location(0) vec4<f32> {
    return in.color;
}

struct LineOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) color: vec4<f32>,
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
    out.position = vec4<f32>(position_px / half_viewport, 0.0, 1.0);
    out.color = color;
    return out;
}

@fragment
fn fs_line(in: LineOutput) -> @location(0) vec4<f32> {
    return in.color;
}
