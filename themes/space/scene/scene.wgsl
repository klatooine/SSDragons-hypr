// The cabin of somebody on duty: the galaxy turns behind the window, the radars sweep,
// the screens type, the lights of the panels blink and now and then a shooting star goes by.
const CENTER = vec2f(.8505, .3185);
// The galaxy is seen almost from its edge: how it leans, and how flat it looks.
const LEAN = vec2f(.8988, -.4384);
const FLAT = .36;

fn rotate_(uv: vec2f, a: f32) -> vec2f {
    let p = (uv - CENTER) * vec2f(1.778, 1.);
    let q = vec2f(dot(p, LEAN), dot(p, vec2f(-LEAN.y, LEAN.x)) / FLAT);
    let r = length(q);
    // Only the galaxy turns; the sky around it stays.
    let g = a * 1.1 * exp(-r / .12) * smoothstep(.32, .2, r);
    let w = vec2f(q.x * cos(g) - q.y * sin(g), (q.x * sin(g) + q.y * cos(g)) * FLAT);
    return CENTER + (w.x * LEAN + w.y * vec2f(-LEAN.y, LEAN.x)) / vec2f(1.778, 1.);
}

fn galaxy(uv: vec2f, still: vec3f) -> vec3f {
    // Two copies that turn out of step and take turns: the spin never ends.
    let f0 = fract(d.t / 26.);
    let f1 = fract(d.t / 26. + .5);
    let u0 = rotate_(uv, f0 - .5);
    let u1 = rotate_(uv, f1 - .5);
    let c0 = mix(still, base(u0), smoothstep(.5, .95, mask(u0).r));
    let c1 = mix(still, base(u1), smoothstep(.5, .95, mask(u1).r));
    var c = mix(c1, c0, smoothstep(0., 1., 1. - abs(2. * f0 - 1.)));

    let drg_core = length((uv - CENTER) * vec2f(1.778, 1.));
    c *= 1. + exp(-drg_core / .07) * (.35 + .2 * sin(d.t * .7));

    // Stars twinkling where the sky is dark.
    let cell = floor(uv * vec2f(170., 96.));
    let s = hash2(cell + 7.);
    if s > .955 {
        let at = (cell + .3 + .4 * vec2f(hash2(cell), hash2(cell.yx))) / vec2f(170., 96.);
        let l = length((uv - at) * vec2f(1.778, 1.));
        let pulse = pow(.5 + .5 * sin(d.t * (1. + 2.5 * hash1(s * 977.)) + s * 400.), 3.);
        c += vec3f(.8, .92, 1.) * exp(-l * l / 9e-7) * pulse * 1.6 * smoothstep(.35, .05, luma(c));
    }

    // A shooting star every fifteen seconds, each time somewhere else.
    let turn = floor(d.t / 15.);
    let f = fract(d.t / 15.) * 15.;
    if f < 1.3 {
        let a = vec2f(.76 + .14 * hash1(turn + d.seed * 50.), .1 + .14 * hash1(turn * 3.1 + 2.));
        let v = normalize(vec2f(-1., .42 + .3 * hash1(turn + 5.)));
        let p = (uv - a) * vec2f(1.778, 1.);
        let head = f * .42;
        let x = dot(p, v);
        let y = abs(dot(p, vec2f(-v.y, v.x)));
        let queue = smoothstep(head - .16, head, x) * step(x, head);
        c += vec3f(.85, .95, 1.) * queue * exp(-y / .0011) * 1.8 * smoothstep(1.3, .7, f);
    }
    return c;
}

// The light of a radar going round: bright at the hand, fading behind it.
fn radar(uv: vec2f, at: vec2f, size: f32, speed: f32) -> f32 {
    let p = (uv - at) * vec2f(1.778, 1.);
    if dot(p, p) > size * size { return 0.; }
    let behind = fract((atan2(p.y, p.x) - d.t * speed) / 6.2832);
    return pow(behind, 9.) * smoothstep(size, size * .92, length(p));
}

fn scene(p: vec2f, px: vec2f) -> vec3f {
    let uv = framing(p, 1.035, .009);
    let still = base(uv);
    let m = mask(uv);
    var c = still;
    if m.r > .01 { c = mix(still, galaxy(uv, still), m.r); }

    // The lights of the panels: most stay on, some blink.
    if m.g > .01 {
        let lamp = hash2(floor(uv * vec2f(96., 54.)) + 3.);
        let blink = step(.6, lamp) * step(.5, fract(d.t * (.25 + .5 * fract(lamp * 37.)) + lamp * 9.));
        c *= 1. + m.g * (.25 - .8 * blink);
    }

    // The screens flicker in rows, as if they were typing.
    if m.b > 0. {
        let row_ = hash2(vec2f(floor(uv.y * 190.), floor(uv.x * 34.) + floor(d.t * (2. + 3. * hash1(floor(uv.x * 34.))))));
        c *= 1. + m.b * mix(-.35, .55, row_);
    }

    let sweep = radar(uv, vec2f(.336, .24), .05, 1.4) + radar(uv, vec2f(.1354, .4), .052, .9) + radar(uv, vec2f(.338, .4), .046, 1.9);
    c += sweep * vec3f(.03, .1, .08);

    // Their light on the pillow and the bed trembles a little.
    let bed = smoothstep(.62, .72, uv.y) * smoothstep(.62, .3, uv.x);
    c *= 1. + bed * .1 * (noise(vec2f(d.t * 1.3, 4.)) - .5);

    // Specks of dust floating in the light.
    var dust = 0.;
    for (var i = 0; i < 14; i++) {
        let n = f32(i);
        let y = fract(hash1(n * 7.3) - d.t * (.006 + .008 * hash1(n + 3.)));
        let x = hash1(n * 3.7) * .62 + .02 * sin(d.t * .3 + n);
        let q = (uv - vec2f(x, .35 + y * .6)) * vec2f(1.778, 1.);
        // Further than this nothing of it is left to see.
        let l = dot(q, q);
        if l < 1.2e-4 { dust += exp(-l / (2e-6 + 5e-6 * hash1(n))) * sin(y * 3.1416); }
    }
    return c + dust * vec3f(.7, 1., .88) * .12;
}
