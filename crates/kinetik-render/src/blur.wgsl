// Flou gaussien séparable d'un calque rendu hors écran.
// Passe 1 (`horizontal`) : RGBA8 non prémultiplié (sortie de Vello) → prémultiplié, flou en x,
// RGBA16F. Passe 2 (`vertical`) : flou en y, dé-prémultiplié, RGBA8 (entrée d'image de Vello).
// Hors de la zone, le calque est transparent.

struct Params {
    sigma: f32,
    radius: i32,
    _pad: vec2<f32>,
}

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var dst: texture_storage_2d<rgba16float, write>;
@group(0) @binding(2) var<uniform> p: Params;

fn weight(i: i32) -> f32 {
    if (p.radius == 0) {
        return 1.0;
    }
    let x = f32(i);
    return exp(-x * x / (2.0 * p.sigma * p.sigma));
}

@compute @workgroup_size(16, 16)
fn horizontal(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = vec2<i32>(textureDimensions(src));
    let at = vec2<i32>(id.xy);
    if (at.x >= size.x || at.y >= size.y) {
        return;
    }
    var acc = vec4<f32>(0.0);
    var total = 0.0;
    for (var i = -p.radius; i <= p.radius; i++) {
        let w = weight(i);
        total += w;
        let x = at.x + i;
        if (x >= 0 && x < size.x) {
            let c = textureLoad(src, vec2<i32>(x, at.y), 0);
            acc += vec4<f32>(c.rgb * c.a, c.a) * w;
        }
    }
    textureStore(dst, at, acc / total);
}
