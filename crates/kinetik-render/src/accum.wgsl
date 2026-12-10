// Motion blur : moyenne des sous-images en float linéaire (06-motion-blur-rendu.md §1).
// `accumulate` : sous-image RGBA8 (sRGB, alpha droit, sortie de Vello) → somme pondérée en
// linéaire prémultiplié. `resolve` : somme → RGBA8 sRGB, alpha droit.

struct Params {
    width: u32,
    height: u32,
    weight: f32,
    // 1 : première sous-image (la somme est remplacée).
    first: u32,
}

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var<storage, read_write> acc: array<vec4<f32>>;
@group(0) @binding(2) var<uniform> p: Params;

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    let lo = c / 12.92;
    let hi = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

@compute @workgroup_size(16, 16)
fn accumulate(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= p.width || id.y >= p.height) {
        return;
    }
    let c = textureLoad(src, vec2<i32>(id.xy), 0);
    let v = vec4<f32>(to_linear(c.rgb) * c.a, c.a) * p.weight;
    let i = id.y * p.width + id.x;
    if (p.first == 1u) {
        acc[i] = v;
    } else {
        acc[i] = acc[i] + v;
    }
}
