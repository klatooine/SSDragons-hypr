// The island: the sea ripples, the palms sway, the clouds go by and a golden one flies past.
// Then night falls, the stars come out, the windows light up and it comes back the other way.
/// Seconds of each round, and when things happen in it.
const ROUND = 110.;
const BY_DAY = 14.;
const DARK = 58.;
const BY_NIGHT = 68.;
const LIGHT = 100.;
/// What the cloud takes to cross the sky.
const CROSSING = 15.;
const ASPECT = vec2f(1.6, 1.);
/// Where the sea begins, in the picture.
const HORIZON = .64;

// The flying cloud is made of balls: where each one is, how big, and how near.
const BODY = 9;
const PUFFS = array<vec4f, 9>(
    vec4f(.78, .10, .36, .10), vec4f(.42, -.22, .46, .05), vec4f(-.02, -.34, .52, .0),
    vec4f(-.48, -.18, .44, .05), vec4f(.50, .18, .40, .28), vec4f(.10, .16, .46, .34),
    vec4f(-.34, .20, .40, .26), vec4f(-.80, .08, .32, .05), vec4f(.20, -.10, .44, .30));
const TAIL = 13;

// Only what is sky there too: the palms and the house stay where they are.
fn clouds(uv: vec2f, still: vec3f) -> vec3f {
    return mix(still, base(uv), smoothstep(.8, 1., mask(uv).b));
}

// Around a window, in the shape of the window.
fn window_light(uv: vec2f, at: vec2f, half_: vec2f, soft: f32) -> f32 {
    let l = max(abs(uv - at) - half_, vec2f(0.)) * ASPECT;
    return exp(-dot(l, l) / (soft * soft));
}

// Adds one ball. The nearest ones weigh the most, so that they melt into each other.
fn puff(p: vec2f, at: vec2f, r: f32, near: f32, sum: ptr<function, vec4f>, edge: ptr<function, f32>) {
    let l = (p - at) / r;
    let q = dot(l, l);
    *edge = max(*edge, smoothstep(1., .78, q));
    if q >= 1. { return; }
    let z = sqrt(1. - q);
    *sum += vec4f(l, z, 1.) * exp((near + z * r) * 15.) * smoothstep(0., .35, z);
}

// The golden cloud, seen from its middle and heading to the right. In w, how much of it there is.
fn golden(p_: vec2f, t: f32) -> vec4f {
    // The edge is never still.
    let p = p_ + (vec2f(noise(p_ * 5. + vec2f(t * .9, 0.)), noise(p_ * 5. + vec2f(7., t * .8))) - .5) * .13
        + (vec2f(noise(p_ * 17. + vec2f(t * 1.3, 3.)), noise(p_ * 17. + vec2f(11., t * 1.1))) - .5) * .045;
    var sum = vec4f(0., 0., .0001, 0.);
    var edge = 0.;
    for (var i = 0; i < BODY; i++) {
        let b = PUFFS[i];
        puff(p, b.xy + vec2f(0., .025 * sin(t * 1.7 + f32(i) * 2.)), b.z, b.w, &sum, &edge);
    }
    for (var i = 0; i < TAIL; i++) {
        let u = f32(i) / f32(TAIL);
        puff(p, vec2f(-1.02 - u * 1.9, .12 + .10 * u + .13 * u * sin(u * 7. - t * 3.)), .27 * (1. - u) + .025, 0., &sum, &edge);
    }
    if edge <= 0. { return vec4f(0.); }
    let n = normalize(sum.xyz);
    let sun = clamp(dot(n, normalize(vec3f(-.35, -.75, .55))), 0., 1.);
    let c = mix(vec3f(.78, .27, .02), vec3f(1., .66, .07), smoothstep(.0, .5, sun));
    return vec4f(mix(c, vec3f(1., .93, .48), smoothstep(.55, 1., sun)), edge);
}

// What is seen of it from here: first its color, and then the gold dust it leaves behind.
fn flight(uv: vec2f, s: f32, back: bool, height: f32, size: f32, dust: ptr<function, f32>) -> vec4f {
    if s < 0. || s > CROSSING + 6. { return vec4f(0.); }
    let x = select(uv.x, 1. - uv.x, back);
    let head = -.15 + 1.42 * s / CROSSING;
    let wave = .035 * sin(s * .9);
    let p = (vec2f(x, uv.y) - vec2f(head, height + wave)) * ASPECT / size;
    // The dust hangs where the cloud was.
    let behind = head - x;
    if behind > .02 && behind < .5 {
        let was = height + .035 * sin((s - behind * CROSSING / 1.42) * .9) + behind * .06;
        let band = exp(-pow((uv.y - was) / (size * .32), 2.)) * smoothstep(.5, .05, behind);
        let q = vec2f(x * ASPECT.x, uv.y) * 95.;
        let cell = floor(q);
        let h = hash2(cell);
        let l = fract(q) - vec2f(h, hash2(cell.yx)) * .6 - .2;
        *dust = band * (step(.72, h) * exp(-dot(l, l) * 55.) * (.5 + .5 * sin(d.t * 5. + h * 80.)) + .10);
    }
    // Its nose goes up and down with the wave.
    let tilt = -.12 * cos(s * .9);
    let q = vec2f(p.x - p.y * tilt, p.y + p.x * tilt);
    if q.x < -3.3 || q.x > 1.5 || abs(q.y) > 1.2 { return vec4f(0.); }
    return golden(q, d.t);
}

fn scene(p: vec2f, px: vec2f) -> vec3f {
    var uv = framing(p, 1.03, .007);
    let s = fract(d.t / ROUND + d.seed * .5) * ROUND;

    // The palms, more in the gusts.
    let gust = .4 + .6 * noise(vec2f(d.t * .3, 4.));
    let sway = sin(d.t * 1.1 + uv.x * 9.) + .45 * sin(d.t * 2.7 + uv.x * 60. + uv.y * 45.);
    uv += mask(uv).r * gust * sway * vec2f(.0017, .0008);
    // The turtle swims and the boat rocks, each at its own pace.
    let afloat = mask(uv).a;
    let near = step(.72, uv.y);
    let beat = d.t * mix(1.7, 1.05, near);
    uv += afloat * mix(.35, 1., near) * vec2f(.0022 * sin(beat * .5) + .0010 * sin(beat + uv.x * 60.) * near, .0034 * sin(beat + uv.x * 14.));
    let m = mask(uv);

    // The sea: small waves, longer the nearer they are.
    let deep = clamp((uv.y - HORIZON) / (1. - HORIZON), 0., 1.);
    let q = vec2f(uv.x * 26., uv.y * mix(260., 75., sqrt(deep)));
    let wave = noise(q + vec2f(d.t * .5, -d.t * .9)) + noise(q * 2.1 + vec2f(-d.t * .7, -d.t * 1.3)) * .5 - .75;
    uv += m.g * wave * vec2f(.0035, .0045) * (.15 + deep);
    var c = base(uv);

    // The clouds: two copies that go with the wind and take turns.
    if m.b > .02 {
        let f0 = fract(d.t / 30.);
        let f1 = fract(d.t / 30. + .5);
        let v = vec2f(-.022, .002);
        c = mix(c, mix(clouds(uv + v * (f1 - .5), c), clouds(uv + v * (f0 - .5), c), 1. - abs(2. * f0 - 1.)), m.b);
    }

    // Sparkles on the sea.
    let glint = smoothstep(.72, .98, noise(q * vec2f(2.4, 1.7) + vec2f(d.t * .4, -d.t * 1.1))) * m.g;
    c += glint * vec3f(.9, .95, 1.) * (.10 + .22 * deep);

    // Night falls, with its stars. What is white by day is not at night.
    let night = smoothstep(DARK, DARK + 7., s) * smoothstep(LIGHT + 7., LIGHT, s);
    let day = c;
    let gray = luma(c);
    if night > 0. {
        // What is blue below the horizon: closer to the shore than the mask.
        let sea = max(smoothstep(.0, .16, c.b - c.r) * smoothstep(HORIZON - .002, HORIZON + .002, uv.y), m.g);
        let sky = mix(vec3f(.006, .012, .045), vec3f(.035, .050, .125), smoothstep(.0, HORIZON, uv.y)) + vec3f(.055, .065, .11) * smoothstep(.45, 1., gray) * (.5 + uv.y);
        c = mix(mix(c, vec3f(gray), .45) * vec3f(.10, .15, .27) * (1. - .55 * sea), sky, m.b);
        let q = uv * ASPECT * 46.;
        let cell = floor(q);
        let h = hash2(cell + 3.);
        let l = fract(q) - vec2f(hash2(cell.yx + 9.), h) * .7 - .15;
        let star = step(.70, h) * exp(-dot(l, l) * mix(900., 260., smoothstep(.9, 1., h))) * (.6 + .4 * sin(d.t * (1. + 2. * h) + h * 70.));
        c += vec3f(.75, .85, 1.) * star * m.b * smoothstep(.9, .35, gray) * smoothstep(HORIZON, .4, uv.y);
    }

    // Somebody is home.
    let round_ = length((uv - vec2f(.5820, .4780)) * ASPECT);
    let panes = window_light(uv, vec2f(.5344, .5962), vec2f(.0085, .0250), .0016)
        + window_light(uv, vec2f(.6276, .5962), vec2f(.0098, .0268), .0016)
        + smoothstep(.0185, .0165, round_);
    let around = window_light(uv, vec2f(.5344, .5962), vec2f(.0085, .0250), .05)
        + window_light(uv, vec2f(.6276, .5962), vec2f(.0098, .0268), .05) + exp(-round_ * round_ * 500.) * .7;
    c += (1. - m.b) * (1. - m.g) * vec3f(1., .56, .18) * (min(panes, 1.) * (.45 + gray * .8) + around * gray * .30);
    c = mix(day, c, night);

    // The golden cloud: behind the palms, and its light on the sea.
    let late = s > DARK;
    var dust = 0.;
    let g = flight(uv, s - select(BY_DAY, BY_NIGHT, late), late, select(.20, .25, late), select(.072, .060, late), &dust);
    let gold = g.rgb * mix(1., .62, night);
    c = mix(c, vec3f(1., .72, .12), min(dust * 1.6, 1.) * m.b * .85);
    return mix(c, gold, g.a * m.b);
}
