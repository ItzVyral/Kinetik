// Modes de fusion qui lisent l'arrière-plan et que Vello n'a pas (Linear Burn, Vivid Light…).
// Entrées : arrière-plan et calque rendus à part (RGBA8 sRGB, alpha droit). Composition du W3C
// (Compositing and Blending, § 5.8) : Cs' = (1 − αb)·Cs + αb·B(Cb, Cs), puis source-over.
// Sortie : RGBA8 non prémultiplié, qui remplace l'arrière-plan et le calque dans la scène.

struct Params {
    mode: u32,
    seed: u32,
    _p0: u32,
    _p1: u32,
}

@group(0) @binding(0) var backdrop: texture_2d<f32>;
@group(0) @binding(1) var source: texture_2d<f32>;
@group(0) @binding(2) var dst: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(3) var<uniform> p: Params;

const LINEAR_BURN: u32 = 0u;
const LINEAR_DODGE: u32 = 1u;
const VIVID_LIGHT: u32 = 2u;
const LINEAR_LIGHT: u32 = 3u;
const PIN_LIGHT: u32 = 4u;
const HARD_MIX: u32 = 5u;
const SUBTRACT: u32 = 6u;
const DIVIDE: u32 = 7u;
const DARKER_COLOR: u32 = 8u;
const LIGHTER_COLOR: u32 = 9u;
const DISSOLVE: u32 = 10u;

fn burn(b: f32, s: f32) -> f32 {
    if (b >= 1.0) { return 1.0; }
    if (s <= 0.0) { return 0.0; }
    return 1.0 - min(1.0, (1.0 - b) / s);
}

fn dodge(b: f32, s: f32) -> f32 {
    if (b <= 0.0) { return 0.0; }
    if (s >= 1.0) { return 1.0; }
    return min(1.0, b / (1.0 - s));
}

fn vivid(b: f32, s: f32) -> f32 {
    if (s <= 0.5) { return burn(b, 2.0 * s); }
    return dodge(b, 2.0 * s - 1.0);
}

fn channel(mode: u32, b: f32, s: f32) -> f32 {
    switch mode {
        case 0u: { return max(0.0, b + s - 1.0); }
        case 1u: { return min(1.0, b + s); }
        case 2u: { return vivid(b, s); }
        case 3u: { return clamp(b + 2.0 * s - 1.0, 0.0, 1.0); }
        case 4u: {
            if (s <= 0.5) { return min(b, 2.0 * s); }
            return max(b, 2.0 * s - 1.0);
        }
        case 5u: { return select(0.0, 1.0, vivid(b, s) >= 0.5); }
        case 6u: { return max(0.0, b - s); }
        case 7u: {
            if (s <= 0.0) { return select(0.0, 1.0, b > 0.0); }
            return min(1.0, b / s);
        }
        default: { return s; }
    }
}

fn luminance(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.3, 0.59, 0.11));
}

fn hash(x: u32, y: u32, seed: u32) -> f32 {
    var h = x * 374761393u + y * 668265263u + seed * 2246822519u;
    h = (h ^ (h >> 13u)) * 1274126177u;
    h = h ^ (h >> 16u);
    return f32(h & 0xffffffu) / 16777216.0;
}

@compute @workgroup_size(16, 16)
fn blend(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = vec2<i32>(textureDimensions(backdrop));
    let at = vec2<i32>(id.xy);
    if (at.x >= size.x || at.y >= size.y) {
        return;
    }
    let b = textureLoad(backdrop, at, 0);
    var s = textureLoad(source, at, 0);
    if (p.mode == DISSOLVE) {
        // Opaque là où le tirage est sous l'alpha, transparent ailleurs.
        s.a = select(0.0, 1.0, hash(id.x, id.y, p.seed) < s.a);
    }
    var mixed: vec3<f32>;
    if (p.mode == DARKER_COLOR) {
        mixed = select(s.rgb, b.rgb, luminance(b.rgb) < luminance(s.rgb));
    } else if (p.mode == LIGHTER_COLOR) {
        mixed = select(s.rgb, b.rgb, luminance(b.rgb) > luminance(s.rgb));
    } else if (p.mode == DISSOLVE) {
        mixed = s.rgb;
    } else {
        mixed = vec3<f32>(
            channel(p.mode, b.r, s.r),
            channel(p.mode, b.g, s.g),
            channel(p.mode, b.b, s.b),
        );
    }
    let cs = (1.0 - b.a) * s.rgb + b.a * mixed;
    let a = s.a + b.a * (1.0 - s.a);
    let premul = s.a * cs + (1.0 - s.a) * b.a * b.rgb;
    let rgb = select(vec3<f32>(0.0), premul / a, a > 0.0);
    textureStore(dst, at, vec4<f32>(rgb, a));
}
