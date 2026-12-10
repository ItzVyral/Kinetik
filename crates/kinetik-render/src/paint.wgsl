// Dégradé exact d'un remplissage en perspective (calque 3D).
// Entrée : couverture anticrénelée de la forme rendue par Vello (alpha). Pour chaque pixel, la
// matrice projective remonte du centre du pixel à l'espace du pinceau ; le dégradé y est évalué
// (arrêts sRGB, interpolation en alpha prémultiplié comme peniko/CSS) puis multiplié par la
// couverture. Sortie : RGBA8 non prémultiplié (entrée d'image de Vello).

struct Stop {
    offset: f32,
    _p0: f32,
    _p1: f32,
    _p2: f32,
    // sRGB prémultiplié.
    color: vec4<f32>,
}

struct Params {
    // Lignes de la matrice 3×3 pixel → pinceau (w inutilisé).
    m0: vec4<f32>,
    m1: vec4<f32>,
    m2: vec4<f32>,
    // 0 : linéaire (a.xy → a.zw) ; 1 : radial (centre a.xy, rayon a.z).
    kind: u32,
    // 0 : Pad, 1 : Repeat, 2 : Reflect.
    extend: u32,
    count: u32,
    _pad: u32,
    a: vec4<f32>,
    stops: array<Stop>,
}

@group(0) @binding(0) var cov: texture_2d<f32>;
@group(0) @binding(1) var dst: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(2) var<storage, read> p: Params;

fn extend(t: f32) -> f32 {
    if (p.extend == 1u) {
        return fract(t);
    }
    if (p.extend == 2u) {
        let u = fract(t * 0.5) * 2.0;
        return select(u, 2.0 - u, u > 1.0);
    }
    return clamp(t, 0.0, 1.0);
}

fn ramp(t: f32) -> vec4<f32> {
    let n = p.count;
    if (n == 0u) {
        return vec4<f32>(0.0);
    }
    if (t <= p.stops[0].offset) {
        return p.stops[0].color;
    }
    for (var i = 1u; i < n; i++) {
        let b = p.stops[i];
        if (t <= b.offset) {
            let a = p.stops[i - 1u];
            let span = b.offset - a.offset;
            let u = select(1.0, (t - a.offset) / span, span > 0.0);
            return mix(a.color, b.color, u);
        }
    }
    return p.stops[n - 1u].color;
}

@compute @workgroup_size(16, 16)
fn paint(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = vec2<i32>(textureDimensions(cov));
    let at = vec2<i32>(id.xy);
    if (at.x >= size.x || at.y >= size.y) {
        return;
    }
    let c = textureLoad(cov, at, 0).a;
    if (c <= 0.0) {
        textureStore(dst, at, vec4<f32>(0.0));
        return;
    }
    let px = vec3<f32>(vec2<f32>(at) + 0.5, 1.0);
    let h = vec3<f32>(dot(p.m0.xyz, px), dot(p.m1.xyz, px), dot(p.m2.xyz, px));
    let q = h.xy / h.z;
    var t: f32;
    if (p.kind == 1u) {
        t = length(q - p.a.xy) / max(p.a.z, 1e-6);
    } else {
        let d = p.a.zw - p.a.xy;
        t = dot(q - p.a.xy, d) / max(dot(d, d), 1e-12);
    }
    let col = ramp(extend(t));
    let alpha = col.a * c;
    let rgb = select(vec3<f32>(0.0), col.rgb / col.a, col.a > 0.0);
    textureStore(dst, at, vec4<f32>(rgb, alpha));
}
