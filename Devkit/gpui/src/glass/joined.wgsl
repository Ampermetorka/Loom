
@group(0) @binding(6) var beneath: texture_2d<f32>;
@group(0) @binding(7) var<uniform> tint_values: array<vec4f, 13>;

fn frame_color(color: vec4f) -> vec4f {
    return round(saturate(color) * 255.0) / 255.0;
}

fn joined(pos: vec4f, color: vec4f, rim: f32, tint: f32, values: array<vec4f, 13>) -> vec4f {
    if (rim == 0.0 && tint <= 0.0) { return color; }
    let src = saturate(color);
    var below = vec4f(0.0);
    if (src.a < 1.0) { below = textureLoad(beneath, vec2i(pos.xy), 0); }
    return joined_color(src, below, rim, tint, values);
}

fn joined_color(src: vec4f, below: vec4f, rim: f32, tint: f32, values: array<vec4f, 13>) -> vec4f {
    var result = frame_color(src + below * (1.0 - src.a));
    if (tint > 0.0) {
        result = frame_color(vibrant(tint, result, values, values[8].y > 0.0));
    }
    if (rim != 0.0) { result = enc4p(vibrant(rim, lin4p(result), V, false)); }
    if (src.a == 1.0 || below.a == 1.0) { return result; }
    let a = saturate((result.a - below.a) / (1.0 - below.a));
    return vec4f(result.rgb - below.rgb * (1.0 - a), a);
}

@fragment fn lens_field(@builtin(position) local: vec4f) -> @location(0) vec4f {
    let pt = canvas_point(local + vec4f(Q.xy, 0.0, 0.0));
    let s = scene_sdf(pt, false);
    let width = max(H(fwidth(f32(s.x))), H(EPS));
    let light = glass_lighting(pt, s);
    return vec4f(H4(width, light.yzw));
}

@fragment fn glass_rim_frag(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let pt = canvas_point(pos);
    let s = scene_sdf(pt, false);
    var tint = 0.0;
    if (any(tint_values[6].yzw != vec3f(0.0))) {
        tint = tint_amount(pt, f32(s.x), tint_values);
    }
    let layer = joined(pos, vec4f(glass_color(pos, s)), rim_amount(pt, vec4f(s)), tint, tint_values);
    return layer * (1.0 - tint_values[12].w);
}
