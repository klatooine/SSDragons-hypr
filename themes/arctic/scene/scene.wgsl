// A night by the frozen lake: the aurora sways, the stars twinkle, it snows without
// a hurry and there is someone at home.
const WINDOW = vec2f(.2, .656);

fn curtain(uv: vec2f) -> vec3f {
    // Everything it moves is sideways and wider the higher it is.
    let way = noise(vec2f(uv.x * 5. + d.t * .05, d.t * .13)) - .5;
    let swing = way * .035 + sin(uv.y * 9. + d.t * .21) * .004;
    let c = base(vec2f(uv.x + swing, uv.y + (noise(vec2f(uv.x * 3. - d.t * .04, 7.)) - .5) * .02));
    // Waves of light that run along it.
    let run = noise(vec2f(uv.x * 11. - d.t * .32, d.t * .11)) * .75 + noise(vec2f(uv.x * 34. + d.t * .5, d.t * .2)) * .45;
    return c * (.45 + run * 1.05);
}

fn snow(p: vec2f, k: f32, speed: f32, n: f32) -> f32 {
    let q = vec2f(p.x * d.size.x / d.size.y + sin(d.t * .23 + n + p.y * 3.) * .03 + d.t * .008, p.y - d.t * speed) * k;
    let cell = floor(q);
    let h = hash2(cell + n * 37.);
    if h < .72 { return 0.; }
    let at = vec2f(h, hash2(cell.yx + n * 11.)) * .6 + .2;
    return smoothstep(.05 + .05 * h, .0, distance(fract(q), at));
}

fn scene(p: vec2f, px: vec2f) -> vec3f {
    let uv = framing(p, 1.03, .006);
    let m = mask(uv);
    var c = base(uv);

    if m.r > .02 {
        c = mix(c, curtain(uv), m.r * smoothstep(.0, .25, m.g + .1));
        let cell = floor(uv * vec2f(150., 94.));
        let s = hash2(cell + 7.);
        if s > .97 {
            let at = (cell + .3 + .4 * vec2f(hash2(cell), hash2(cell.yx))) / vec2f(150., 94.);
            let l = length((uv - at) * vec2f(1.6, 1.));
            c += vec3f(.8, .92, 1.) * exp(-l * l / 8e-7) * pow(.5 + .5 * sin(d.t * (1. + 2. * hash1(s * 977.)) + s * 400.), 3.) * m.r;
        }
    }

    // The ice gives back the light, a little late.
    if m.b > .5 {
        let far = smoothstep(.665, 1., uv.y);
        let wave = noise(vec2f(uv.x * 30. + d.t * .12, uv.y * 120. - d.t * .35)) - .5;
        let run = noise(vec2f(uv.x * 9. - d.t * .32, d.t * .11));
        c = base(uv + vec2f(wave * .006 * far, 0.)) * (.78 + run * .45);
    }

    // The fire of the house, seen through its window and on the ice.
    let q = (uv - WINDOW) * vec2f(1.6, 1.);
    let fire = .6 + .5 * noise(vec2f(d.t * 2.1, 3.)) + .25 * noise(vec2f(d.t * 6.3, 9.));
    c += vec3f(1., .5, .16) * exp(-dot(q, q) / .0016) * (fire - .85) * .5;
    // And its smoke.
    let up_ = WINDOW + vec2f(.0195, -.052) - uv;
    if up_.y > 0. && up_.y < .22 {
        let x = up_.x + up_.y * .28 + (noise(vec2f(up_.y * 16. - d.t * .35, 2.)) - .5) * up_.y * .35;
        let puff = noise(vec2f(x * 60., up_.y * 38. - d.t * .8));
        c = mix(c, vec3f(.10, .17, .24), exp(-x * x / (1e-5 + up_.y * up_.y * .018)) * puff * smoothstep(.22, .02, up_.y) * smoothstep(0., .01, up_.y) * .75);
    }

    let flakes = snow(p, 46., .035, 1.) * .35 + snow(p, 29., .055, 2.) * .45 + snow(p, 17., .085, 3.) * .4;
    return c + flakes * vec3f(.62, .78, .9) * .8;
}
