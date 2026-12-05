// Kopierer det ferdige kartbildet inn i renderpasset med én trekant som
// dekker hele viewporten.

@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var image_sampler: sampler;

struct CopyOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_copy(@builtin(vertex_index) corner: u32) -> CopyOutput {
    let uv = vec2<f32>(f32((corner << 1u) & 2u), f32(corner & 2u));
    var out: CopyOutput;
    out.position = vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
    out.uv = vec2<f32>(uv.x, 1.0 - uv.y);
    return out;
}

@fragment
fn fs_copy(in: CopyOutput) -> @location(0) vec4<f32> {
    return textureSample(image, image_sampler, in.uv);
}
