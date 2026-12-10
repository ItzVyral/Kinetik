// Passes d'effets sur un calque rendu hors écran (RGBA8 sRGB, alpha droit → même format), dans
// l'ordre de la pile d'effets : copie, Tint, seuil (Glow), flou directionnel, Turbulent Displace.

struct Params {
    kind: u32,
    octaves: u32,
    seed: u32,
    _p: u32,
    a: vec4<f32>,
    b: vec4<f32>,
    c: vec4<f32>,
}

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var dst: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(2) var<uniform> p: Params;

const COPY: u32 = 0u;
const TINT: u32 = 1u;
const THRESHOLD: u32 = 2u;
const DIRECTIONAL: u32 = 3u;
const DISPLACE: u32 = 4u;

fn premul(c: vec4<f32>) -> vec4<f32> {
    return vec4<f32>(c.rgb * c.a, c.a);
}

fn unpremul(c: vec4<f32>) -> vec4<f32> {
    if (c.a <= 0.0) {
        return vec4<f32>(0.0);
    }
    return vec4<f32>(c.rgb / c.a, c.a);
}

// Texel prémultiplié, transparent hors de l'image.
fn texel(q: vec2<i32>) -> vec4<f32> {
    let size = vec2<i32>(textureDimensions(src));
    if (q.x < 0 || q.y < 0 || q.x >= size.x || q.y >= size.y) {
        return vec4<f32>(0.0);
    }
    return premul(textureLoad(src, q, 0));
}

// Échantillon bilinéaire prémultiplié au point `x` (centres des pixels en +0,5).
fn bilinear(x: vec2<f32>) -> vec4<f32> {
    let f = x - 0.5;
    let i = vec2<i32>(floor(f));
    let t = f - floor(f);
    let a = mix(texel(i), texel(i + vec2<i32>(1, 0)), t.x);
    let b = mix(texel(i + vec2<i32>(0, 1)), texel(i + vec2<i32>(1, 1)), t.x);
    return mix(a, b, t.y);
}

fn luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.299, 0.587, 0.114));
}

// Bruit de gradient 2D (Perlin) et sa somme fractale.
fn hash2(q: vec2<i32>, seed: u32) -> vec2<f32> {
    var h = u32(q.x) * 1597334677u ^ u32(q.y) * 3812015801u ^ seed * 2654435769u;
    h = (h ^ (h >> 16u)) * 2246822519u;
    h = h ^ (h >> 13u);
    let a = f32(h & 0xffffu) / 65536.0 * 6.2831853;
    return vec2<f32>(cos(a), sin(a));
}

fn perlin(x: vec2<f32>, seed: u32) -> f32 {
    let i = vec2<i32>(floor(x));
    let f = x - floor(x);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let g00 = dot(hash2(i, seed), f);
    let g10 = dot(hash2(i + vec2<i32>(1, 0), seed), f - vec2<f32>(1.0, 0.0));
    let g01 = dot(hash2(i + vec2<i32>(0, 1), seed), f - vec2<f32>(0.0, 1.0));
    let g11 = dot(hash2(i + vec2<i32>(1, 1), seed), f - vec2<f32>(1.0, 1.0));
    return mix(mix(g00, g10, u.x), mix(g01, g11, u.x), u.y) * 1.414;
}

fn fbm(x: vec2<f32>, octaves: u32, seed: u32) -> f32 {
    var sum = 0.0;
    var amp = 1.0;
    var total = 0.0;
    var q = x;
    for (var o = 0u; o < max(octaves, 1u); o++) {
        sum += perlin(q, seed + o * 101u) * amp;
        total += amp;
        amp *= 0.5;
        q *= 2.0;
    }
    return sum / total;
}

@compute @workgroup_size(16, 16)
fn apply(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = vec2<i32>(textureDimensions(src));
    let at = vec2<i32>(id.xy);
    if (at.x >= size.x || at.y >= size.y) {
        return;
    }
    let x = vec2<f32>(at) + 0.5;
    var out = textureLoad(src, at, 0);
    switch p.kind {
        case 1u: {
            // a : noir (rgb), b : blanc (rgb), c.x : quantité.
            let l = luma(out.rgb);
            let tinted = mix(p.a.rgb, p.b.rgb, l);
            out = vec4<f32>(mix(out.rgb, tinted, p.c.x), out.a);
        }
        case 2u: {
            // a.x : seuil 0–1 ; transition douce de 5 %.
            let f = smoothstep(p.a.x - 0.05, p.a.x + 0.05, luma(out.rgb));
            out = vec4<f32>(out.rgb, out.a * f);
        }
        case 3u: {
            // a.xy : direction unitaire (px), a.z : σ.
            let sigma = max(p.a.z, 1e-3);
            let r = i32(ceil(3.0 * sigma));
            var acc = vec4<f32>(0.0);
            var total = 0.0;
            for (var i = -r; i <= r; i++) {
                let d = f32(i);
                let w = exp(-d * d / (2.0 * sigma * sigma));
                acc += bilinear(x + p.a.xy * d) * w;
                total += w;
            }
            out = unpremul(acc / total);
        }
        case 4u: {
            // a.x : quantité (px), a.y : taille du motif (px), a.zw : origine de la zone dans
            // le repère du motif, b.xy : décalage, b.z : évolution (tours), c.x : échelle.
            let q = (x + p.a.zw) / max(p.a.y, 1e-3) + p.b.xy + vec2<f32>(p.b.z * 1.7, p.b.z);
            let d = vec2<f32>(fbm(q, p.octaves, p.seed), fbm(q + vec2<f32>(19.1, 7.3), p.octaves, p.seed + 7u));
            out = unpremul(bilinear(x + d * p.a.x));
        }
        default: {}
    }
    textureStore(dst, at, out);
}
