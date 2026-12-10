// Motion blur : somme linéaire prémultipliée → RGBA8 sRGB, alpha droit (voir accum.wgsl).

struct Params {
    width: u32,
    height: u32,
    weight: f32,
    first: u32,
}

@group(0) @binding(0) var<storage, read> acc: array<vec4<f32>>;
@group(0) @binding(1) var dst: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(2) var<uniform> p: Params;

fn to_srgb(c: vec3<f32>) -> vec3<f32> {
    let lo = c * 12.92;
    let hi = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3<f32>(0.0031308));
}

@compute @workgroup_size(16, 16)
fn resolve(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= p.width || id.y >= p.height) {
        return;
    }
    let v = acc[id.y * p.width + id.x];
    let a = clamp(v.a, 0.0, 1.0);
    let rgb = select(vec3<f32>(0.0), to_srgb(clamp(v.rgb / v.a, vec3<f32>(0.0), vec3<f32>(1.0))), v.a > 0.0);
    textureStore(dst, vec2<i32>(id.xy), vec4<f32>(rgb, a));
}
