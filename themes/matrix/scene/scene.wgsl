// Code rain over a green horizon, near and far. Every so often the falling letters leave
// the dragon written, which holds for a while and falls apart with the next wave.
// The horizon and the depths come from "Digital Rain", by bjarneo.
const CYCLE = 34.;
const HORIZON = .6;

// `soft` is how out of focus it is: 0 is sharp.
fn glyph(which: f32, f: vec2f, soft: f32) -> f32 {
    let i = floor(which * 64.);
    let at = (vec2f(i % 8., floor(i / 8.)) + clamp(f, vec2f(.02), vec2f(.98))) / 8.;
    return textureSampleLevel(tx_base, samp, at, soft).r;
}

// One layer of rain: the light of the trail, that of the head and the letter.
fn layer_(px: vec2f, height: f32, n: f32, share: f32, soft: f32) -> vec3f {
    let cell = vec2f(height * .62, height);
    let g = floor(px / cell);
    let rows = d.size.y / height;
    var lights = vec2f(0.);
    for (var k = 0; k < 2; k++) {
        let s = hash2(vec2f(g.x, n * 19. + f32(k) * 7.));
        if hash1(s * 517. + n) > share { continue; }
        let tail = 9. + 22. * hash1(s * 311. + n);
        let cycle = rows + tail + 30. * hash1(s * 91.);
        let head = floor((d.t + 40.) * (5. + 11. * s) + s * 971.) % cycle;
        let behind = head - g.y;
        if behind >= 0. && behind < tail {
            lights.x = max(lights.x, pow(1. - behind / tail, 1.6));
            lights.y = max(lights.y, step(behind, .5));
        }
    }
    if lights.x + lights.y <= 0. { return vec3f(0.); }
    // Letters change now and then, some more than others.
    let pace = .4 + 7. * pow(hash2(g + n * 3.), 6.);
    let which = hash2(g * vec2f(1.3, 2.1) + floor(d.t * pace + hash2(g.yx) * 9.) * 5.7 + n);
    return vec3f(lights, glyph(which, fract(px / cell), soft));
}

const GREEN = vec3f(.004, .82, .05);
const PALE = vec3f(.62, 1., .62);

fn scene(p: vec2f, px: vec2f) -> vec3f {
    let height = max(d.size.y / 54., 12.);
    let near = layer_(px, height, 1., .62, 0.);
    let close = layer_(px + vec2f(height * .9, 0.), height * 2.3, 3., .12, 3.6);
    // Under the horizon there is only what it reflects.
    let below = smoothstep(HORIZON, HORIZON + .3, p.y);
    var c = vec3f(.0022, .0004, .0010);
    if below < 1. {
        let far = layer_(px + vec2f(height * .3, 0.), height * .6, 2., .5, 0.);
        c += far.z * far.x * GREEN * .13 * (1. - below);
    }
    c += close.z * (close.x * GREEN * .10 + close.y * PALE * .16);

    // The horizon breathes, and lights the air around it.
    let away = abs(p.y - HORIZON) * d.size.y / max(d.size.y / 1080., .6);
    let uneven = .55 + .45 * noise(vec2f(p.x * 5. + d.t * .12, d.t * .1));
    let breath = .85 + .15 * sin(d.t * .7);
    c += GREEN * (exp(-away * .9) * .55 + exp(-away * .055) * .07 + exp(-away * .011) * .018) * uneven * breath;
    if p.y >= HORIZON && below < 1. {
        let wet = noise(vec2f(px.x / height * 3.1, p.y * 2. - d.t * .25));
        c += GREEN * pow(wet, 5.) * .06 * (1. - below);
    }

    // The dragon, written column by column.
    let f = fract((d.t + 4.) / CYCLE) * CYCLE;
    let cell = floor(px / vec2f(height * .62, height));
    let drop_ = hash1(cell.x * 3.1 + floor((d.t + 4.) / CYCLE)) * 5.;
    let arrive = 6. + drop_ + cell.y * .055;
    let out = 25. + drop_ * .8 + cell.y * .05;
    let visible = smoothstep(arrive, arrive + .25, f) * smoothstep(out + 1.6, out, f);
    let fresh = exp(-max(f - arrive, 0.) * 2.2) * step(arrive, f);
    let width = min(d.size.x * .78, d.size.y * 1.25);
    let at = (px - d.size * .5) / vec2f(width, width * .625) + .5;
    var drawing = 0.;
    if all(at > vec2f(0.)) && all(at < vec2f(1.)) { drawing = textureSampleLevel(tx_mask, samp, at, 0.).r; }
    drawing = pow(smoothstep(.16, .95, drawing), 1.7);
    let stroke_ = drawing * visible;

    // While it is written, the rain behind it quiets down.
    let gap = visible * step(0., min(min(at.x, 1. - at.x), min(at.y, 1. - at.y))) * smoothstep(.62, .3, length((at - .5) * vec2f(1., 1.05)));
    c += near.z * (near.x * (1. - .8 * gap) * GREEN * .8 + near.y * PALE) * (1. - .75 * below);
    // It needs a letter in every place, also where no rain falls.
    if stroke_ > .004 {
        let which = hash2(cell * vec2f(1.7, 2.3) + floor(d.t * (.3 + 2. * hash2(cell))) * 3.1);
        let letter = glyph(which, fract(px / vec2f(height * .62, height)), 0.);
        c += letter * stroke_ * mix(GREEN, PALE, max(fresh, drawing * drawing * .6)) * 1.5;
        // The glow, so that it also reads between one letter and the next.
        c += stroke_ * GREEN * .22 * (.8 + .2 * sin(d.t * 2.));
    }

    let border = p - .5;
    return c * (1.08 - dot(border, border) * 1.1);
}
