// The alley in the rain: the water ripples, steam rises, a sign fails now and then,
// the holograms shiver, ships pass far away and the eye of the dragon beats.
const EYE = vec2f(.3632, .3312);

fn inner(uv: vec2f, a: vec2f, b: vec2f) -> f32 {
    let s = smoothstep(a - .002, a + .002, uv) * smoothstep(b + .002, b - .002, uv);
    return s.x * s.y;
}

fn rain(p: vec2f, scale: f32, speed: f32, n: f32) -> f32 {
    let q = vec2f(p.x * d.size.x / d.size.y + p.y * .085, p.y) * vec2f(scale, scale * .055);
    let column_ = floor(q.x);
    let y = q.y - d.t * speed * (.8 + .4 * hash1(column_ + n)) + hash1(column_ * 1.7 + n) * 20.;
    let droplet = hash2(vec2f(column_, floor(y) + n * 31.));
    if droplet < .72 { return 0.; }
    let x = abs(fract(q.x) - .5);
    return smoothstep(.16, .02, x) * smoothstep(0., .75, fract(y)) * smoothstep(1., .93, fract(y));
}

fn scene(p: vec2f, px: vec2f) -> vec3f {
    var uv = framing(p, 1.035, .009);
    let m0 = mask(uv);

    // Interference in the holograms: bands that jump for an instant.
    let holo = max(inner(uv, vec2f(.822, .165), vec2f(.93, .5)), max(inner(uv, vec2f(.544, .185), vec2f(.592, .36)), inner(uv, vec2f(.77, .155), vec2f(.818, .36))));
    if holo > 0. {
        let jump = step(.86, hash1(floor(d.t * 9.) + floor(uv.x * 9.) * 17.)) * step(.55, fract(d.t / 6.));
        let band = hash2(vec2f(floor(uv.y * 90.), floor(d.t * 12.))) - .5;
        uv.x += holo * jump * band * .016;
    }

    // The wet floor.
    if m0.r > .01 {
        let depth = smoothstep(.82, 1., uv.y) + .15;
        let o = noise(vec2f(uv.x * 46. + d.t * .5, uv.y * 210. - d.t * 2.1)) - .5;
        let e = noise(vec2f(uv.x * 90. - d.t * .8, uv.y * 330. + d.t * 1.6)) - .5;
        uv += m0.r * depth * vec2f(o * .0065, (o + e) * .0075);
    }
    var c = base(uv);
    let m = mask(uv);

    // Steam rising endlessly: two copies that take turns.
    if m.b > .02 {
        let f0 = fract(d.t / 7.);
        let f1 = fract(d.t / 7. + .5);
        let v = vec2f(.012 * sin(uv.y * 30. + d.t * .6), .05);
        let s = mix(base(uv + v * (f1 - .5)), base(uv + v * (f0 - .5)), 1. - abs(2. * f0 - 1.));
        let cloud = noise(vec2f(uv.x * 26. + sin(d.t * .3), uv.y * 17. + d.t * .75)) * noise(vec2f(uv.x * 60., uv.y * 41. + d.t * 1.3));
        c = mix(c, s, m.b);
        c += m.b * cloud * vec3f(.23, .25, .42) * .55;
    }

    // Signs with a worn-out tube.
    let place_ = vec2i(clamp(uv, vec2f(0.), vec2f(.999)) * vec2f(textureDimensions(tx_mask)));
    let sign = round(textureLoad(tx_mask, place_, 0).g * 255. / 20.);
    if sign > .5 {
        let burst = step(.8, hash1(sign * 13. + floor(d.t / 3.7 + sign * .37)));
        let spark = step(.45, hash1(floor(d.t * 17.) + sign * 71.));
        c *= 1. - .82 * burst * spark;
        c *= 1. + .1 * sin(d.t * 2. + sign * 2.3);
    }

    // Lines running down the holograms.
    if holo > 0. {
        let line = .5 + .5 * sin((uv.y * 520. + d.t * 5.));
        let sweep = exp(-pow((fract(uv.y * 1.6 - d.t * .11) - .5) * 16., 2.));
        c *= 1. + holo * (line * .16 - .08 + sweep * .55 + .1 * sin(d.t * 1.3));
    }

    // Ships far away, hidden by the buildings.
    for (var i = 0; i < 5 && m.a > 0.; i++) {
        let n = f32(i);
        let va = select(-1., 1., i % 2 == 0);
        let x = .38 + .46 * fract(va * d.t * (.011 + .007 * hash1(n + 1.)) + hash1(n * 5.) + d.seed);
        let y = .07 + .30 * hash1(n * 2.3 + 1.) + .004 * sin(d.t * .4 + n);
        let q = (uv - vec2f(x, y)) * vec2f(1.778 * va, 1.);
        let beacon = exp(-dot(q, q) / 2.6e-6);
        let trail = smoothstep(-.035, 0., q.x) * step(q.x, 0.) * exp(-abs(q.y) / .0007);
        c += m.a * (beacon * vec3f(1., .95, .85) * 2.2 + trail * vec3f(1., .16, .3) * .8);
    }

    // The heart of the dragon, two beats and a pause.
    let l = length((uv - EYE) * vec2f(1.778, 1.));
    let f = fract(d.t / 2.6) * 2.6;
    let beat = exp(-pow((f - .3) * 6., 2.)) + .7 * exp(-pow((f - .72) * 6., 2.));
    c += vec3f(1., .05, .04) * beat * (exp(-l * l / 1.6e-5) * 1.6 + exp(-l / .02) * .3);

    // A flash of lightning now and then, only in the sky and on the wet floor.
    let turn = floor(d.t / 19.);
    let g = fract(d.t / 19.) * 19. - 9. - 6. * hash1(turn + d.seed * 40.);
    let lightning = step(0., g) * (exp(-g * 9.) + .8 * step(.16, g) * exp(-(g - .16) * 5.));
    c += lightning * (m.a * vec3f(.34, .38, .75) + m.r * c * 1.2 + c * .25);

    // Rain shows mostly against the light.
    let bright = luma(textureSampleLevel(tx_base, samp, uv, 4.).rgb);
    let water = rain(p, 62., 2.6, 1.) * .55 + rain(p, 105., 2.1, 2.) * .4 + rain(p, 170., 1.7, 3.) * .28;
    c += water * (vec3f(.034, .038, .062) + bright * vec3f(.75, .8, 1.) * .55);
    return c;
}
