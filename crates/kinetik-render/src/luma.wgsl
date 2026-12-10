// Cache de luminance (track matte Luma, Stencil/Silhouette Luma) : la luminance du calque rendu
// (Rec. 601, sur les valeurs sRGB, prémultipliée par l'alpha : transparent = noir) devient
// l'alpha d'une image blanche, inversée si demandé.

struct Params {
    inverted: u32,
    _p0: u32,
    _p1: u32,
    _p2: u32,
}

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var dst: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(2) var<uniform> p: Params;

@compute @workgroup_size(16, 16)
fn luma(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = vec2<i32>(textureDimensions(src));
    let at = vec2<i32>(id.xy);
    if (at.x >= size.x || at.y >= size.y) {
        return;
    }
    let c = textureLoad(src, at, 0);
    var v = dot(c.rgb, vec3<f32>(0.299, 0.587, 0.114)) * c.a;
    if (p.inverted == 1u) {
        v = 1.0 - v;
    }
    textureStore(dst, at, vec4<f32>(1.0, 1.0, 1.0, v));
}
