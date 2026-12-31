// The dragon made of embers: it breathes, the lava runs, the smoke curls and the sparks
// go up without end.
fn sparks(p: vec2f, k: f32, speed: f32, n: f32) -> f32 {
    let q = vec2f(p.x * d.size.x / d.size.y + (noise(vec2f(p.y * 3. + d.t * .3, n * 9.)) - .5) * .16, p.y * .72 + d.t * speed) * k;
    let cell = floor(q);
    let h = hash2(cell + n * 37.);
    if h < .8 { return 0.; }
    let at = vec2f(h, hash2(cell.yx + n * 11.)) * .6 + .2;
    let l = (fract(q) - at) * vec2f(1., .6);
    let alive = .35 + .65 * sin(d.t * (2. + 5. * h) + h * 90.);
    return max(alive, 0.) * exp(-dot(l, l) / .0009);
}

// Only what is smoke there too: the dragon has to stay where it is.
fn smoke(uv: vec2f, still: vec3f) -> vec3f {
    return mix(still, base(uv), smoothstep(.75, 1., mask(uv).b));
}

fn scene(p: vec2f, px: vec2f) -> vec3f {
    var uv = framing(p, 1.035, .008);
    // The air trembles over the heat.
    let hot = smoothstep(.45, .95, uv.y) * .0016 + .0004;
    uv += hot * vec2f(noise(vec2f(uv.x * 40., uv.y * 60. + d.t * 2.4)) - .5, noise(vec2f(uv.x * 50. + 9., uv.y * 40. + d.t * 2.)) - .5);
    let m = mask(uv);
    var c = base(uv);

    // Smoke: two copies that rise and take turns.
    if m.b > .02 {
        let f0 = fract(d.t / 14.);
        let f1 = fract(d.t / 14. + .5);
        let v = vec2f((noise(uv * vec2f(5., 4.) + d.t * .04) - .5) * .09, .06);
        let s = mix(smoke(uv + v * (f1 - .5), c), smoke(uv + v * (f0 - .5), c), 1. - abs(2. * f0 - 1.));
        c = mix(c, min(s, vec3f(.55, .16, .06)), m.b * .9);
    }

    // Lava: spots of light that go down with it, slower far away.
    if m.r > .02 {
        let z = 1. / (uv.y - .62);
        let q = vec2f((uv.x - .5) * z * 1.6, z * 1.4 + d.t * .10);
        let run = noise(q * 2.2) * .7 + noise(q * 5.3 + 3.) * .4;
        c *= mix(1., .45 + run * 1.05, m.r);
    }
    // All of it glows and fades together, like a breath.
    let breath = .5 + .5 * sin(d.t * .8);

    // The dragon: the heat goes through it from the neck to the mouth.
    if m.g > .02 {
        let coal = noise(vec2f(uv.x * 17. - d.t * .5, uv.y * 15. + d.t * .22)) * .7 + noise(vec2f(uv.x * 46. - d.t * .9, uv.y * 42.)) * .35;
        let wave = exp(-pow((fract(uv.x * .9 - d.t / 5.2) - .5) * 5., 2.));
        c *= mix(1., .42 + coal * .85 + wave * .35 + breath * .14, m.g);
    }
    c *= .95 + .09 * breath;

    let up_ = smoothstep(-.1, .75, p.y);
    let fly = sparks(p, 15., .10, 1.) + sparks(p, 26., .075, 2.) * .7 + sparks(p, 11., .15, 3.) * .8;
    return c + fly * mix(vec3f(1., .22, .05), vec3f(1., .26, .03), up_) * (.35 + .7 * up_);
}
