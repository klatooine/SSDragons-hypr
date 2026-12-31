// Three in the morning in the rain: it falls near and far, the street moves what it
// reflects, a sign is about to fail and the fog comes and goes.
fn rain(p: vec2f, k: f32, speed: f32, n: f32) -> f32 {
    // A little wind, that changes.
    let lean = .07 + .03 * sin(d.t * .13 + n);
    let q = vec2f((p.x * d.size.x / d.size.y + p.y * lean) * k, p.y * k * .07 + d.t * -speed);
    let column = floor(q.x);
    let h = hash1(column * 7.3 + n * 31.);
    let y = q.y + h * 17.;
    let g = hash2(vec2f(column, floor(y) + n * 13.));
    if g < .62 { return 0.; }
    let f = fract(y);
    let long_ = .25 + .4 * g;
    let streak = smoothstep(0., .12, f) * smoothstep(long_, long_ * .5, f);
    let thin = exp(-pow((fract(q.x) - .5) * 5., 2.));
    return streak * thin;
}

fn scene(p: vec2f, px: vec2f) -> vec3f {
    var uv = framing(p, 1.05, .006);
    let floor_ = mask(uv).g;
    // Drops shake the reflections, more the closer they are.
    if floor_ > .01 {
        let near = clamp((uv.y - .66) / .34, 0., 1.);
        let q = vec2f(uv.x * 60., (uv.y - .6) * 260. / (.4 + near));
        let wave = noise(q + vec2f(0., d.t * 2.6)) - .5 + (noise(q * 2.1 - vec2f(d.t * 1.7, d.t * 3.1)) - .5) * .6;
        uv += vec2f(wave * .0022, wave * .0035) * floor_ * (.4 + near);
    }
    let m = mask(uv);
    var c = base(uv);

    // The red signs fail now and then; the shop hums.
    let beat = floor(d.t * 14.);
    let failing = step(.72, noise(vec2f(d.t * .35, 3.))) * step(.45, hash1(beat));
    c *= mix(1., 1.35 - 1.05 * failing, m.r);
    c *= mix(1., 1.02 + .05 * sin(d.t * 1.3) + .02 * sin(d.t * 23.), m.b);

    // Fog that drifts, lit by what is behind it.
    let around = textureSampleLevel(tx_base, samp, uv, 4.).rgb;
    let fog = noise(vec2f(p.x * 2.4 - d.t * .03, p.y * 3. + d.t * .012)) * .6 + noise(vec2f(p.x * 6. - d.t * .06, p.y * 7.)) * .4;
    c = mix(c, around * 1.15 + vec3f(.002, .006, .007), fog * .34 * smoothstep(1., .35, p.y));

    // The rain takes its light from the place it falls in front of.
    let lit = around * 1.1 + vec3f(.010, .018, .020);
    let far = rain(p, 150., 6., 1.) * .35 + rain(p, 95., 4.6, 2.) * .5;
    let close = rain(p, 42., 3.2, 3.) * .45;
    c += lit * (far + close);

    // Rings where the drops hit the street.
    if floor_ > .5 {
        let z = .25 + (p.y - .6) * 2.4;
        let q = vec2f(p.x * d.size.x / d.size.y, p.y * 3.2) * 16. / z;
        let g = floor(q);
        let h = hash2(g);
        let life = fract(d.t * (.7 + h * .6) + h * 9.);
        let at = vec2f(hash2(g + 5. + floor(d.t * (.7 + h * .6) + h * 9.)), hash2(g + 9.)) * .5 + .25;
        let ring = exp(-pow((distance(fract(q), at) - life * .3) * 26., 2.));
        c += lit * ring * (1. - life) * .55 * step(.35, h);
    }
    let far_ = length((p - .5) * vec2f(1.05, 1.));
    return c * (1. - .4 * smoothstep(.45, .85, far_));
}
