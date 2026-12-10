// Passe 2 du flou gaussien séparable (voir `blur.wgsl`) : flou en y sur l'image prémultipliée
// RGBA16F, puis dé-prémultiplication vers RGBA8 (image non prémultipliée pour Vello).

struct Params {
    sigma: f32,
    radius: i32,
    _pad: vec2<f32>,
}

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var dst: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(2) var<uniform> p: Params;

fn weight(i: i32) -> f32 {
    if (p.radius == 0) {
        return 1.0;
    }
    let x = f32(i);
    return exp(-x * x / (2.0 * p.sigma * p.sigma));
}

@compute @workgroup_size(16, 16)
fn vertical(@builtin(global_invocation_id) id: vec3<u32>) {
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
        let y = at.y + i;
        if (y >= 0 && y < size.y) {
            acc += textureLoad(src, vec2<i32>(at.x, y), 0) * w;
        }
    }
    let c = acc / total;
    var rgb = vec3<f32>(0.0);
    if (c.a > 1e-5) {
        rgb = c.rgb / c.a;
    }
    textureStore(dst, at, vec4<f32>(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)), c.a));
}
