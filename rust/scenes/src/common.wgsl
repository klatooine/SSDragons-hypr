// What every scene has at hand. Each theme only writes its own
// `scene(uv, px)`, which returns the color of a point of the screen.
struct Data {
    size: vec2f,       // size of the screen in pixels
    source_: vec2f,    // corner where drawing starts
    base: vec2f,      // size of the base picture
    t: f32,           // seconds since it started
    seed: f32,        // different every time, between 0 and 1
    to_srgb: f32,      // 1 if the target does not convert to sRGB by itself
    opacity: f32,       // from 0 to 1, to fade in
    pad: vec2f,
}
@group(0) @binding(0) var<uniform> d: Data;
@group(0) @binding(1) var tx_base: texture_2d<f32>;
@group(0) @binding(2) var tx_mask: texture_2d<f32>;
@group(0) @binding(3) var samp: sampler;

fn hash1(p: f32) -> f32 {
    let q = fract(p * .1031);
    let r = q * (q + 33.33);
    return fract(r * (r + r));
}
fn hash2(p: vec2f) -> f32 {
    var q = fract(vec3f(p.xyx) * .1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}
fn noise(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3. - 2. * f);
    return mix(mix(hash2(i), hash2(i + vec2f(1., 0.)), u.x), mix(hash2(i + vec2f(0., 1.)), hash2(i + vec2f(1., 1.)), u.x), u.y);
}
fn base(uv: vec2f) -> vec3f { return textureSampleLevel(tx_base, samp, uv, 0.).rgb; }
fn mask(uv: vec2f) -> vec4f { return textureSampleLevel(tx_mask, samp, uv, 0.); }
fn luma(c: vec3f) -> f32 { return dot(c, vec3f(.2126, .7152, .0722)); }

// From the screen to the picture, filling it whole and swaying very slowly.
fn framing(p: vec2f, zoom: f32, drift: f32) -> vec2f {
    let k = max(d.size.x / d.base.x, d.size.y / d.base.y) * zoom;
    let shift_ = vec2f(sin(d.t * .053 + d.seed * 6.), cos(d.t * .041 + d.seed * 9.)) * drift;
    return (p * d.size - d.size * .5) / (k * d.base) + .5 + shift_;
}

@vertex
fn vertex_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return vec4f(f32(i & 1u) * 4. - 1., f32(i >> 1u) * 4. - 1., 0., 1.);
}
@fragment
fn fragment_main(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let px = pos.xy - d.source_;
    var c = max(scene(px / d.size, px), vec3f(0.));
    // Very fine grain: keeps dark gradients from showing steps.
    c += (hash2(px + fract(d.t) * 61.) - .5) / 400.;
    if d.to_srgb > .5 {
        c = select(1.055 * pow(max(c, vec3f(0.)), vec3f(1. / 2.4)) - .055, c * 12.92, c <= vec3f(.0031308));
    }
    return vec4f(max(c, vec3f(0.)) * d.opacity, d.opacity);
}
