// The dragon of the logo, faster than sound: the ground rushes by below, the wind is left
// behind in streaks, a light runs around the triangle and now and then the barrier breaks.
const HORIZON = .7014;
const EYE = vec2f(.6680, .4270);
const NOSE = vec2f(.8250, .4900);
/// Seconds between one sonic boom and the next.
const BOOM = 26.;
const CYAN = vec3f(.02, .58, 1.);
const PINK = vec3f(1., .06, .88);

// The floor of light, coming towards us. Lines keep their width near and far.
fn grid(uv: vec2f) -> vec3f {
    let t = max((uv.y - HORIZON) / (1. - HORIZON), 0.);
    let z = 1. / (t + .03);
    let row = z * 1.5 + d.t * 2.4;
    let row_px = max(1.5 * z * z / ((1. - HORIZON) * d.size.y), .0001);
    let across = (uv.x - .5) * z * 5.;
    let across_px = z * 5. / d.size.x;
    let far = smoothstep(.0, .22, t);
    let a = 1. - smoothstep(row_px * .8, row_px * 2.2, abs(fract(row) - .5));
    let b = 1. - smoothstep(across_px * .8, across_px * 2.2, abs(fract(across) - .5));
    let halo = exp(-abs(fract(row) - .5) * 9.) + exp(-abs(fract(across) - .5) * 9.);
    let floor_color = vec3f(.10, .004, .17) * pow(1. - t, 5.) + vec3f(.0024, .0015, .011);
    let light = mix(PINK, CYAN, .5 + .5 * sin(row * .35 + uv.x * 3.));
    return floor_color + light * far * (max(a, b) * .62 + halo * .035);
}

// The wind: streaks that stay behind.
fn streaks(uv: vec2f, rows: f32, speed: f32) -> f32 {
    let row = floor(uv.y * rows);
    let h = hash2(vec2f(row, rows));
    let x = uv.x * .5 + d.t * speed * (.5 + h) + h * 17.;
    let turn = hash2(vec2f(row, floor(x)));
    if turn < .72 { return 0.; }
    let along = fract(x);
    let shape = smoothstep(0., .02, along) * smoothstep(.10 + .22 * turn, 0., along);
    let thick = 1. - smoothstep(.05, .22, abs(fract(uv.y * rows) - .5));
    return shape * thick;
}

// A head of light and the tail it leaves.
fn comet(x: f32) -> f32 {
    return smoothstep(0., .025, x) * exp(-x * 11.);
}

fn scene(p: vec2f, px: vec2f) -> vec3f {
    var uv = framing(p, 1.03, .007);

    // The boom: a ring that bends what it crosses.
    let since = (d.t + 14.) % BOOM;
    let ray = (uv - NOSE) * vec2f(1.778, 1.);
    let radius = length(ray);
    let edge = (radius - since * 1.15) / (.012 + since * .014);
    let ring = exp(-edge * edge) * smoothstep(1.9, .2, since);
    uv -= ray / max(radius, .001) * ring * .012;

    let m = mask(uv);
    var c = base(uv);
    if uv.y > HORIZON && m.r < 1. {
        c = mix(grid(uv), c, m.r);
    }

    // The wind goes behind the dragon and the mountains.
    if m.a > 0. {
        let wind = streaks(uv, 46., .55) * .55 + streaks(uv + vec2f(0., .013), 83., .9) * .4;
        c += mix(CYAN, PINK, uv.y * 1.3) * wind * m.a * .75;
    }

    // A light that runs around the triangle.
    if m.g > 0. {
        let around = atan2(uv.y - .38, (uv.x - .5) * 1.778) / 6.2832;
        let run = comet(fract(around - d.t * .11)) + comet(fract(around - d.t * .11 + .5));
        c = c * (1. - m.g * .22) + m.g * run * vec3f(.75, .7, .9);
    }

    // Energy through the scales, from the nose to the neck, and a gleam over them.
    let shine = smoothstep(.25, .8, luma(c)) * m.r;
    if m.r > 0. {
        let flow = noise(vec2f(uv.x * 9. + d.t * 1.5, uv.y * 14. - uv.x * 5.));
        c *= 1. + m.r * (flow - .5) * .5;
        let sweep = (uv.x + uv.y * .45 - 1.35 + fract(d.t / 9.) * 2.2) * 9.;
        c += vec3f(.55, .9, 1.) * exp(-sweep * sweep) * shine * .55;
    }

    // The eye, which burns.
    let e = (uv - EYE) * vec2f(1.778, 1.);
    let burn = .55 + .45 * sin(d.t * 1.7) * noise(vec2f(d.t * 1.3, 3.));
    c += PINK * burn * (exp(-dot(e, e) / .0011) * .55 + exp(-abs(e.y) * 260. - abs(e.x) * 11.) * .5);

    c += (CYAN * .7 + .08) * ring * .22;
    c += vec3f(.03, .05, .12) * smoothstep(.35, 0., since) * smoothstep(0., .04, since);
    return c;
}
