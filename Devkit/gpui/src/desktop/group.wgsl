struct Params {
    area: vec4f,
    look: vec4f,
}

@group(0) @binding(0) var frame: texture_2d<f32>;
@group(0) @binding(1) var<uniform> P: Params;
@group(0) @binding(1) var<uniform> fade: array<vec4f, 34>;
@group(0) @binding(2) var first: texture_2d<f32>;
@group(0) @binding(3) var second: texture_2d<f32>;

@vertex fn group_vert(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return vec4f(f32(i & 1u) * 4.0 - 1.0, 1.0 - f32(i >> 1u) * 4.0, 0.0, 1.0);
}

fn drawn(pos: vec4f) -> vec4f {
    return textureLoad(frame, vec2i(pos.xy), 0);
}

fn kept(image: texture_2d<f32>, pos: vec4f) -> vec4f {
    return textureLoad(image, vec2i(pos.xy - P.area.xy), 0);
}

@vertex fn keep_vert(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let corner = vec2f(f32(i & 1u), f32(i >> 1u)) * P.area.zw / P.look.xy;
    return vec4f(corner * vec2f(2., -2.) + vec2f(-1., 1.), 0., 1.);
}

@fragment fn keep_frag(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    return textureLoad(frame, vec2i(pos.xy + P.area.xy), 0);
}

@fragment fn clear_frag() -> @location(0) vec4f {
    return vec4f(0.0);
}

@fragment fn mask_frag(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    return mix(kept(first, pos), kept(second, pos), drawn(pos).a);
}

fn round_alpha(pos: vec4f) -> f32 {
    let half_size = P.area.zw * 0.5;
    let d = abs(pos.xy - P.look.zw - half_size) - half_size + P.look.x;
    if any(d > vec2f(P.look.x)) { return 0.0; }
    let distance = length(max(d, vec2f(0.0))) + min(max(d.x, d.y), 0.0) - P.look.x;
    var edge = 1.0;
    if P.look.y != 0.0 && all(d > vec2f(0.0)) {
        let normal = normalize(d);
        edge = normal.x + normal.y;
    }
    return round(saturate(0.5 - distance / edge) * 255.0) / 255.0;
}

fn below_alpha(below: vec4f, alpha: f32) -> vec4f {
    return vec4f(below.rgb, 1.0) * (1.0 - alpha);
}

@fragment fn round_frag(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    return mix(kept(first, pos), drawn(pos), round_alpha(pos));
}

@fragment fn round_below_frag(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    return below_alpha(kept(frame, pos), round_alpha(pos));
}

fn fade_alpha(pos: vec4f) -> f32 {
    if pos.y < fade[1].x || pos.y >= fade[1].y { return 0.0; }
    let origin = fade[0].x;
    let width = fade[0].z;
    var lo = 2u;
    var hi = 2u + u32(fade[0].w);
    while hi > lo + 1u {
        let mid = (lo + hi) >> 1u;
        if pos.x < origin + width * fade[mid].x { hi = mid; } else { lo = mid; }
    }
    let a = fade[lo].xy;
    let b = fade[hi].xy;
    if fade[1].z == 0.0 && min(a.y, b.y) >= 1.0 { return 1.0; }
    let center = origin + width * 0.5;
    var t: f32;
    if fade[1].z != 0.0 {
        t = (0.5 + (pos.x - center) / width - a.x) / (b.x - a.x);
    } else {
        let left = center + (a.x - 0.5) * width;
        let right = center + (b.x - 0.5) * width;
        let axis = vec2f(1., -left) / (right - left);
        t = pos.x * axis.x + axis.y;
    }
    let cell = vec2u(pos.xy) & vec2u(3u);
    let z = cell.x ^ cell.y;
    let rank = ((z & 1u) << 3u) | ((cell.y & 1u) << 2u) | (z & 2u) | ((cell.y & 2u) >> 1u);
    let dither = (f32(rank) + 0.5) * 0.125 - 1.;
    let alpha = mix(a.y, b.y, saturate(t)) + dither * (1.5 / 255.);
    return round(saturate(alpha) * 255.) / 255.;
}

@fragment fn fade_frag(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let below = textureLoad(first, vec2i(pos.xy - fade[0].xy), 0);
    return mix(below, drawn(pos), fade_alpha(pos));
}

@fragment fn fade_below_frag(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    return below_alpha(textureLoad(frame, vec2i(pos.xy - fade[0].xy), 0), fade_alpha(pos));
}

@fragment fn over_frag(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let top = drawn(pos) * P.look.x;
    return top + kept(first, pos) * (1.0 - top.a);
}

@fragment fn cross_frag(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let top = mix(kept(second, pos), drawn(pos), P.look.x);
    return top + kept(first, pos) * (1.0 - top.a);
}

@fragment fn erase_frag(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    return kept(first, pos) * (1.0 - drawn(pos).a);
}

@fragment fn outside_frag(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    return drawn(pos) * (1.0 - kept(first, pos).a);
}

@fragment fn page_frag(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let uv = vec2i(floor(pos.xy - P.area.xy));
    if (any(uv < vec2i(0)) || any(uv >= vec2i(textureDimensions(frame)))) {
        return vec4f(0.0);
    }
    return textureLoad(frame, uv, 0) * P.look.x;
}

@fragment fn panel_frag(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    var top = vec4f(0.0);
    if (all(pos.xy >= P.area.xy) && all(pos.xy < P.area.zw)) {
        top = textureLoad(first, vec2i(pos.xy - P.look.xy), 0) * P.look.z;
        if (top.a >= 1.0) {
            return top;
        }
    }
    let base = drawn(pos).rgb * P.look.w;
    return vec4f(top.rgb + base * (1.0 - top.a), 1.0);
}
