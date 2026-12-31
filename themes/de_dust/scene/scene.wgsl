// The town at dusk: the lamps tremble, the wind lifts dust and shakes the cloth, the light
// of the antenna turns on and off, and in the crate below the dragon somebody left something.
const LAMP_NEAR = vec2f(.9105, .3540);
const LAMP_FAR = vec2f(.6945, .4665);
const ANTENNA = vec2f(.3625, .0790);
const EYE = vec2f(.1912, .4440);
const BOMB = vec2f(.0935, .7720);
/// Seconds: the bomb is armed, it beeps faster and faster, and somebody defuses it in time.
const ROUND = 60.;
const ARMED = 20.;
const DEFUSED = 52.;

fn glow(uv: vec2f, at: vec2f, size: f32) -> f32 {
    let l = (uv - at) * vec2f(1.796, 1.);
    return exp(-dot(l, l) / (size * size));
}

fn flame(n: f32) -> f32 {
    return .88 + .2 * (noise(vec2f(d.t * 2.3, n)) - .5) + .1 * (noise(vec2f(d.t * 9., n + 7.)) - .5);
}

// Two layers that turn over themselves while the wind takes them to the right.
fn dust(uv: vec2f, k: f32, speed: f32) -> f32 {
    let q = vec2f(uv.x * 1.8 - d.t * speed, uv.y * 2.6) * k;
    let turn = noise(q * .9 + vec2f(0., d.t * .12));
    return smoothstep(.38, 1., noise(q + turn * 1.7) * .65 + noise(q * 2.3 - turn) * .45);
}

// Motes in front of the light.
fn motes(p: vec2f, k: f32, n: f32) -> f32 {
    let q = vec2f(p.x * d.size.x / d.size.y - d.t * .022 * n, p.y + d.t * .006 + .02 * sin(d.t * .3 + p.x * 9.)) * k;
    let cell = floor(q);
    let h = hash2(cell + n * 41.);
    if h < .74 { return 0.; }
    let at = vec2f(hash2(cell.yx + n * 5.), h) * .7 + .15;
    let l = fract(q) - at;
    return exp(-dot(l, l) / .0011) * (.4 + .6 * sin(d.t * (.5 + h) + h * 60.));
}

fn scene(p: vec2f, px: vec2f) -> vec3f {
    var uv = framing(p, 1.035, .008);
    // The cloth, in the wind: it moves more in the gusts.
    let gust = .35 + .65 * noise(vec2f(d.t * .35, 4.));
    let wave = sin(uv.x * 95. - d.t * 3.1) + .6 * sin(uv.x * 51. + uv.y * 70. - d.t * 2.2);
    uv += mask(uv).r * gust * wave * vec2f(.0007, .0026);
    let m = mask(uv);
    var c = base(uv);

    // The lamps, and what they light.
    let near = flame(1.);
    let far = flame(20.);
    let warm = vec3f(1., .62, .2);
    c *= 1. + (near - .88) * glow(uv, LAMP_NEAR, .42) * 1.5 + (far - .88) * glow(uv, LAMP_FAR, .16) * 1.5;
    c += warm * (near * glow(uv, LAMP_NEAR, .055) * .32 + far * glow(uv, LAMP_FAR, .035) * .26);

    // Stars that twinkle.
    let star = smoothstep(.5, .85, luma(c)) * m.a;
    if star > 0. { c *= 1. - star * .7 * noise(vec2f(d.t * 2.6, floor(uv.x * 60.) * 7. + floor(uv.y * 40.))); }

    // The antenna: on for a moment, out for another. The sky around it answers.
    let on = smoothstep(.0, .12, fract(d.t / 2.4)) * smoothstep(.62, .42, fract(d.t / 2.4));
    let red = glow(uv, ANTENNA, .045);
    c = mix(c, c * vec3f(.35, .55, .75), red * (1. - on));
    c += vec3f(1., .06, .05) * on * (glow(uv, ANTENNA, .012) * .9 + glow(uv, ANTENNA, .1) * .16);

    // Dust along the ground, gold near the lamps.
    if m.b > .01 {
        let cloud = dust(uv, 3.2, .05) * .7 + dust(uv + 5., 6.5, .085) * .45;
        let light = .16 + .55 * glow(uv, LAMP_NEAR + vec2f(-.06, .3), .36) + .3 * glow(uv, LAMP_FAR + vec2f(-.05, .18), .2);
        c += m.b * cloud * (.55 + gust) * light * vec3f(.62, .42, .25) * .62;
    }

    // Fresh paint: a gleam goes over the dragon now and then, and it looks at you.
    if m.g > 0. {
        let gleam = exp(-pow((uv.x + uv.y * .35 - fract(d.t / 11.) * 1.6 + .1) * 22., 2.));
        c += m.g * c * (gleam * .9 + .08 * sin(d.t * .9));
    }
    c += vec3f(1., .55, .08) * glow(uv, EYE, .011) * (.25 + .25 * sin(d.t * 1.4));

    // The bomb. Red and faster each time; then blue, and quiet.
    let s = fract(d.t / ROUND + d.seed) * ROUND;
    if s > ARMED {
        let u = (s - ARMED) / (DEFUSED - ARMED);
        let beats = (s - ARMED) * (.8 + 1.7 * u * u);
        let beep = step(s, DEFUSED) * smoothstep(.0, .05, fract(beats)) * smoothstep(.32, .12, fract(beats));
        let safe = smoothstep(DEFUSED, DEFUSED + .3, s) * smoothstep(ROUND, ROUND - 4., s);
        let led = mix(vec3f(1., .05, .03), vec3f(.2, .6, 1.), step(DEFUSED, s));
        c += led * max(beep, safe * .8) * (glow(uv, BOMB, .0045) * 1.6 + glow(uv, BOMB, .035) * .22 + glow(uv, BOMB, .13) * .09);
    }

    let fly = motes(p, 9., 1.) + motes(p, 15., 2.) * .7;
    if fly <= 0. { return c; }
    let lit = .06 + .5 * glow(uv, LAMP_NEAR, .33) + .25 * glow(uv, LAMP_FAR, .2);
    return c + fly * lit * vec3f(1., .72, .4) * .8;
}
