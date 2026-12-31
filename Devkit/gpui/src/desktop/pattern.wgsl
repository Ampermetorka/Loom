
@group(0) @binding(2) var picture: texture_2d<f32>;
@group(0) @binding(3) var smooth_edges: sampler;

fn ink(pos: vec2f) -> vec4f {
    let tile = P.ats[0];
    let at = (pos - tile.xy) / tile.zw;
    if (at.x < 0.0 || at.x >= P.ats[1].x || at.y < 0.0 || at.y >= 1.0) {
        return vec4f(0.0);
    }
    let texel = textureSampleLevel(picture, smooth_edges, vec2f(fract(at.x), at.y), 0.0);
    return vec4f(texel.rgb / max(texel.a, 1e-6), texel.a * P.ats[1].y);
}

@fragment fn pattern_frag(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let color = ink(pos.xy);
    if (color.a == 0.0) {
        return vec4f(0.0);
    }
    return blended(pos.xy, color);
}

@fragment fn ground_frag(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let place = P.ats[2];
    let margin = 0.5 / vec2f(textureDimensions(frame));
    let at = clamp((pos.xy - place.xy) / place.zw, margin, 1.0 - margin);
    let below = textureSampleLevel(frame, smooth_edges, at, 0.0).rgb;
    return over(vec4f(ceil(below * 255.0 - 0.5) / 255.0, 1.0), ink(pos.xy), cover(pos.xy));
}
