struct Mask {
    canvas: vec2f,
    grid_from: vec2f,
    cell: vec2f,
    cells: vec2f,
    keep: vec4f,
    rect: vec4f,
    clip_center: vec2f,
    clip_half: vec2f,
    clip_radius: f32,
    spread: f32,
}

@group(0) @binding(7) var<uniform> mask: Mask;
@group(0) @binding(8) var source: texture_2d<f32>;

fn inside_the_card(texel: vec2i) -> vec2i {
    let p = clamp(vec2f(texel) + 0.5, mask.keep.xy + 0.5, mask.keep.zw - 0.5) - mask.clip_center;
    let r = mask.clip_radius;
    let corner = abs(p) - mask.clip_half + r;
    let away = length(corner);
    if min(corner.x, corner.y) <= 0.0 || away <= r - 1.0 {
        return vec2i(floor(p + mask.clip_center));
    }
    let pulled = mask.clip_half - r + corner * max(r - 1.0, 0.0) / away;
    return vec2i(floor(sign(p) * pulled + mask.clip_center));
}

@fragment
fn fs_shrink(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let cell = floor(pos.xy);
    let first = vec2i(ceil(mask.grid_from + cell * mask.cell - 0.5));
    let end = max(vec2i(ceil(mask.grid_from + (cell + 1.0) * mask.cell - 0.5)), first + 1);
    var sum = vec3f(0.0);
    for (var y = first.y; y < end.y; y++) {
        for (var x = first.x; x < end.x; x++) {
            sum += textureLoad(source, inside_the_card(vec2i(x, y)), 0).rgb;
        }
    }
    let count = vec2f(end - first);
    return vec4f(sum / (count.x * count.y), 1.0);
}

fn blurred(pos: vec2f, along: vec2i) -> vec4f {
    let last = vec2i(mask.cells) - 1;
    let reach = i32(ceil(mask.spread * 3.0));
    var sum = vec3f(0.0);
    var total = 0.0;
    for (var i = -reach; i <= reach; i++) {
        let weight = exp(-f32(i * i) / (2.0 * mask.spread * mask.spread));
        let texel = clamp(vec2i(pos) + along * i, vec2i(0), last);
        sum += textureLoad(source, texel, 0).rgb * weight;
        total += weight;
    }
    return vec4f(sum / total, 1.0);
}

@fragment
fn fs_blur_across(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    return blurred(pos.xy, vec2i(1, 0));
}

@fragment
fn fs_blur_down(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    return blurred(pos.xy, vec2i(0, 1));
}

fn quad(i: u32, low: vec2f, high: vec2f, canvas: vec2f) -> vec4f {
    let p = mix(low, high, vec2f(f32(i & 1u), f32(i >> 1u))) / canvas * 2.0 - 1.0;
    return vec4f(p.x, -p.y, 0.0, 1.0);
}

@vertex
fn vs_mask(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return quad(i, mask.rect.xy - 2.0, mask.rect.zw + 2.0, mask.canvas);
}

@fragment
fn fs_mask(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let outside = max(mask.rect.xy - pos.xy, pos.xy - mask.rect.zw);
    let touched = clamp(1.5 - max(outside.x, outside.y), 0.0, 1.0);
    let card = cover(pos.xy - mask.clip_center, mask.clip_half, mask.clip_radius);
    let at = (pos.xy - mask.grid_from) / mask.cell;
    var color: vec3f;
    if mask.spread > 0.0 {
        let inside = clamp(at, vec2f(0.5), mask.cells - 0.5) / vec2f(textureDimensions(source));
        color = textureSampleLevel(source, smooth_sampler, inside, 0.0).rgb;
    } else {
        color = textureLoad(source, clamp(vec2i(floor(at)), vec2i(0), vec2i(mask.cells) - 1), 0).rgb;
    }
    return vec4f(color, 1.0) * touched * card;
}

const MOST_BOXES = 64u;

struct Highlight {
    canvas: vec2f,
    dim: f32,
    count: f32,
    clip_center: vec2f,
    clip_half: vec2f,
    clip_radius: f32,
    boxes: array<vec4f, MOST_BOXES>,
}

@group(0) @binding(9) var<uniform> highlight: Highlight;

@vertex
fn vs_highlight(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let reach = highlight.clip_half + 1.0;
    let center = highlight.clip_center;
    return quad(i, center - reach, center + reach, highlight.canvas);
}

@fragment
fn fs_highlight(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    var dark = highlight.dim;
    for (var i = 0u; i < u32(highlight.count); i++) {
        let box = highlight.boxes[i];
        dark *= 1.0 - cover(pos.xy - (box.xy + box.zw) * 0.5, (box.zw - box.xy) * 0.5, 0.0);
    }
    let card = cover(pos.xy - highlight.clip_center, highlight.clip_half, highlight.clip_radius);
    return vec4f(0.0, 0.0, 0.0, dark * card);
}

struct Ripple {
    canvas: vec2f,
    center: vec2f,
    color: vec4f,
    clip_center: vec2f,
    clip_half: vec2f,
    clip_radius: f32,
    radius: f32,
}

@group(0) @binding(10) var<uniform> ripple: Ripple;

@vertex
fn vs_ripple(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let reach = ripple.radius + 1.0;
    return quad(i, ripple.center - reach, ripple.center + reach, ripple.canvas);
}

@fragment
fn fs_ripple(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let inwards = ripple.radius - distance(pos.xy, ripple.center);
    let disc = clamp(inwards + 0.5, 0.0, 1.0);
    let width = ripple.radius * 0.16;
    let ring = 1.0 - smoothstep(width * 0.6, width + 1.0, inwards);
    let card = cover(pos.xy - ripple.clip_center, ripple.clip_half, ripple.clip_radius);
    let alpha = disc * mix(0.3, 1.0, ring) * ripple.color.a * card;
    return vec4f(ripple.color.rgb, 1.0) * alpha;
}
