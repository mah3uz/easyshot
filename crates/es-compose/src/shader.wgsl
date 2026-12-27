struct Smear {
    along: vec2f,
    radial: f32,
    taps: f32,
    center: vec2f,
    reach: vec2f,
}

struct Layer {
    canvas: vec2f,
    opacity: f32,
    radius: f32,
    bounds: vec4f,
    center: vec2f,
    half: vec2f,
    sigma: f32,
    drop: f32,
    shade: f32,
    unused: f32,
    crop_from: vec2f,
    crop_size: vec2f,
    keep: vec4f,
    luma_size: vec2f,
    chroma_size: vec2f,
    spread: vec2f,
    taps: vec2f,
    smear: Smear,
    red: vec4f,
    green: vec4f,
    blue: vec4f,
}

@group(0) @binding(0) var page: texture_2d<f32>;
@group(0) @binding(1) var<uniform> layer: Layer;
@group(0) @binding(2) var luma: texture_2d<f32>;
@group(0) @binding(3) var chroma: texture_2d<f32>;
@group(0) @binding(4) var smooth_sampler: sampler;

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4f(p * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_background(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    return vec4f(textureLoad(page, vec2i(pos.xy), 0).rgb, 1.0);
}

@vertex
fn vs_layer(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let corner = vec2f(f32(i & 1u), f32(i >> 1u));
    let p = mix(layer.bounds.xy, layer.bounds.zw, corner) / layer.canvas * 2.0 - 1.0;
    return vec4f(p.x, -p.y, 0.0, 1.0);
}

fn cover(p: vec2f, half: vec2f, r: f32) -> f32 {
    let q = abs(p) - half + r;
    let d = length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - r;
    return clamp(0.5 - d, 0.0, 1.0);
}

fn erf(x: vec2f) -> vec2f {
    let a = abs(x);
    let s = 1.0 + (0.278393 + (0.230389 + (0.000972 + 0.078108 * a) * a) * a) * a;
    let s2 = s * s;
    return sign(x) * (1.0 - 1.0 / (s2 * s2));
}

fn cast_shadow(p: vec2f) -> f32 {
    let sigma = layer.sigma;
    let r = layer.radius;
    let low = max(p.y - layer.half.y, -3.0 * sigma);
    let high = min(p.y + layer.half.y, 3.0 * sigma);
    if high <= low {
        return 0.0;
    }
    let step = (high - low) / 8.0;
    var sum = 0.0;
    for (var i = 0; i < 8; i++) {
        let y = low + (f32(i) + 0.5) * step;
        let d = min(layer.half.y - r - abs(p.y - y), 0.0);
        let reach = layer.half.x - r + sqrt(max(0.0, r * r - d * d));
        let e = erf((p.x + vec2f(-reach, reach)) * (0.70710678 / sigma));
        sum += 0.5 * (e.y - e.x) * exp(-y * y / (2.0 * sigma * sigma));
    }
    return sum * step / (2.5066283 * sigma);
}

fn yuv_at(at: vec2f) -> vec3f {
    let p = clamp(at, layer.keep.xy, layer.keep.zw);
    let y = textureSampleLevel(luma, smooth_sampler, p / layer.luma_size, 0.0).r;
    // Chroma sits on the left one of its two luma columns, and between its two rows.
    let c = (p * 0.5 + vec2f(0.25, 0.0)) / layer.chroma_size;
    return vec3f(y, textureSampleLevel(chroma, smooth_sampler, c, 0.0).rg);
}

fn smear_step(i: i32, taps: f32) -> f32 {
    return (f32(i) + 0.5) / taps - 0.5;
}

fn smear_along(smear: Smear, pos: vec2f) -> vec2f {
    return smear.along + smear.radial * (pos - smear.center);
}

fn smeared_yuv(p: vec2f) -> vec3f {
    let along = smear_along(layer.smear, p + layer.center);
    let scale = layer.crop_size / (2.0 * layer.half);
    let middle = layer.crop_from + layer.crop_size * 0.5 + p * scale;
    var sum = vec3f(0.0);
    var total = 0.0;
    for (var i = 0; i < i32(layer.smear.taps); i++) {
        // Each tap takes another spot of the pixel, so a smaller picture is filtered as well.
        let spot = fract(f32(i) * vec2f(0.7548777, 0.5698403)) - 0.5;
        let at = middle + along * scale * smear_step(i, layer.smear.taps) + spot * layer.spread;
        if all(at >= layer.keep.xy - 0.5) && all(at <= layer.keep.zw + 0.5) {
            sum += yuv_at(at);
            total += 1.0;
        }
    }
    if total == 0.0 {
        return yuv_at(middle);
    }
    return sum / total;
}

fn sharp_yuv(p: vec2f) -> vec3f {
    let at = layer.crop_from + (p / (2.0 * layer.half) + 0.5) * layer.crop_size;
    let count = vec2i(layer.taps);
    var sum = vec3f(0.0);
    for (var y = 0; y < count.y; y++) {
        for (var x = 0; x < count.x; x++) {
            let offset = (vec2f(vec2i(x, y)) + 0.5) / layer.taps - 0.5;
            sum += yuv_at(at + offset * layer.spread);
        }
    }
    return sum / (layer.taps.x * layer.taps.y);
}

fn video(p: vec2f) -> vec3f {
    var yuv = vec4f(0.0, 0.0, 0.0, 1.0);
    if layer.smear.taps > 0.0 {
        yuv = vec4f(smeared_yuv(p), 1.0);
    } else {
        yuv = vec4f(sharp_yuv(p), 1.0);
    }
    let rgb = vec3f(dot(layer.red, yuv), dot(layer.green, yuv), dot(layer.blue, yuv));
    return clamp(rgb, vec3f(0.0), vec3f(1.0));
}

@fragment
fn fs_layer(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let p = pos.xy - layer.center;
    let card = cover(p, layer.half, layer.radius);
    var shadow = 0.0;
    if card < 1.0 && layer.shade > 0.0 {
        // The screenshot renderer cuts the shadow away one pixel past the card.
        let grown = select(0.0, layer.radius + 1.0, layer.radius > 0.0);
        let cut = cover(p, layer.half + 1.0, grown);
        if cut < 1.0 {
            shadow = cast_shadow(p - vec2f(0.0, layer.drop)) * layer.shade * (1.0 - cut);
        }
    }
    var color = vec3f(0.0);
    if card > 0.0 {
        color = video(p) * card;
    }
    return vec4f(color, card + shadow * (1.0 - card)) * layer.opacity;
}

struct Sprite {
    canvas: vec2f,
    opacity: f32,
    solid: f32,
    corner: vec2f,
    texels: f32,
    clip_radius: f32,
    clip_center: vec2f,
    clip_half: vec2f,
    smear: Smear,
}

@group(0) @binding(5) var<uniform> sprite: Sprite;
@group(0) @binding(6) var sheet: texture_2d<f32>;

@vertex
fn vs_sprite(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let corner = vec2f(f32(i & 1u), f32(i >> 1u));
    let size = vec2f(textureDimensions(sheet)) / sprite.texels;
    let reach = 1.0 + sprite.smear.reach;
    let p = (sprite.corner - reach + corner * (size + 2.0 * reach)) / sprite.canvas * 2.0 - 1.0;
    return vec4f(p.x, -p.y, 0.0, 1.0);
}

fn catmull_rom(t: f32) -> vec4f {
    let u = 1.0 - t;
    return 0.5 * vec4f(
        -t * u * u,
        2.0 + t * t * (3.0 * t - 5.0),
        2.0 + u * u * (3.0 * u - 5.0),
        -u * t * t,
    );
}

fn sheet_at(texel: vec2i) -> vec4f {
    if all(texel >= vec2i(0)) && all(texel < vec2i(textureDimensions(sheet))) {
        return textureLoad(sheet, texel, 0);
    }
    return vec4f(0.0);
}

fn sharp_sheet(at: vec2f) -> vec4f {
    let base = floor(at);
    let across = catmull_rom(at.x - base.x);
    let down = catmull_rom(at.y - base.y);
    var color = vec4f(0.0);
    for (var y = 0; y < 4; y++) {
        for (var x = 0; x < 4; x++) {
            color += sheet_at(vec2i(base) + vec2i(x, y) - 1) * across[x] * down[y];
        }
    }
    return color;
}

fn smeared_sheet(at: vec2f, along: vec2f) -> vec4f {
    var color = vec4f(0.0);
    for (var i = 0; i < i32(sprite.smear.taps); i++) {
        let spot = at + along * smear_step(i, sprite.smear.taps);
        let base = vec2i(floor(spot));
        let part = fract(spot);
        let top = mix(sheet_at(base), sheet_at(base + vec2i(1, 0)), part.x);
        let bottom = mix(sheet_at(base + vec2i(0, 1)), sheet_at(base + vec2i(1, 1)), part.x);
        color += mix(top, bottom, part.y);
    }
    return color / sprite.smear.taps;
}

@fragment
fn fs_sprite(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let at = (pos.xy - sprite.corner) * sprite.texels - 0.5;
    var color: vec4f;
    if sprite.smear.taps > 0.0 {
        color = smeared_sheet(at, smear_along(sprite.smear, pos.xy) * sprite.texels);
    } else {
        color = sharp_sheet(at);
    }
    let alpha = max(clamp(color.a, 0.0, 1.0), sprite.solid);
    let clip = cover(pos.xy - sprite.clip_center, sprite.clip_half, sprite.clip_radius);
    return vec4f(clamp(color.rgb, vec3f(0.0), vec3f(alpha)), alpha) * sprite.opacity * clip;
}

const WEIGHTS = vec3f(0.2126, 0.7152, 0.0722);

@fragment
fn fs_luma(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let y = dot(textureLoad(page, vec2i(pos.xy), 0).rgb, WEIGHTS);
    return vec4f((16.0 + 219.0 * y) / 255.0, 0.0, 0.0, 1.0);
}

@fragment
fn fs_chroma(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let last = vec2i(textureDimensions(page)) - 1;
    let at = vec2i(pos.xy) * 2;
    var rgb = vec3f(0.0);
    for (var dy = 0; dy < 2; dy++) {
        for (var dx = -1; dx < 2; dx++) {
            let texel = textureLoad(page, clamp(at + vec2i(dx, dy), vec2i(0), last), 0).rgb;
            rgb += texel * select(0.125, 0.25, dx == 0);
        }
    }
    let y = dot(rgb, WEIGHTS);
    let c = vec2f((rgb.b - y) / 1.8556, (rgb.r - y) / 1.5748);
    return vec4f((128.0 + 224.0 * c) / 255.0, 0.0, 1.0);
}
