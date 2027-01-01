
@group(0) @binding(6) var beneath: texture_2d<f32>;
@group(0) @binding(7) var<uniform> tint_values: array<vec4f, 13>;

fn joined(pos: vec4f, color: vec4f, rim: f32, tint: f32, values: array<vec4f, 13>) -> vec4f {
    if (rim == 0.0 && tint <= 0.0) { return color; }
    let src = saturate(color);
    var below = vec4f(0.0);
    if (src.a < 1.0) { below = textureLoad(beneath, vec2i(pos.xy), 0); }
    return joined_color(src, below, rim, tint, values);
}

fn joined_color(src: vec4f, below: vec4f, rim: f32, tint: f32, values: array<vec4f, 13>) -> vec4f {
    let result = overlay_color(frame_color(src + below * (1.0 - src.a)), rim, tint, values);
    if (src.a == 1.0 || below.a == 1.0) { return result; }
    let a = saturate((result.a - below.a) / (1.0 - below.a));
    return vec4f(result.rgb - below.rgb * (1.0 - a), a);
}

@fragment fn lens_field(@builtin(position) local: vec4f) -> @location(0) vec4f {
    let layer = floor(local.y / Q.w);
    let pt = canvas_point(local + vec4f(Q.x, Q.y - layer * Q.w, 0.0, 0.0));
    let s = scene_sdf(pt, false);
    if (layer > 0.0) { return vec4f(s); }
    let width = max(H(fwidth(f32(s.x))), H(EPS));
    let light = glass_lighting(pt, s);
    return vec4f(H4(width, light.yzw));
}

fn glass_rim(pos: vec4f, is_kept: bool) -> vec4f {
    let pt = canvas_point(pos);
    var s: H4;
    if (is_kept) { s = H4(textureLoad(sdfTex, kept_at(pos) + vec2i(0, i32(Q.w)), 0)); } else { s = scene_sdf(pt, false); }
    var tint = 0.0;
    if (any(tint_values[6].yzw != vec3f(0.0))) {
        tint = tint_amount(pt, f32(s.x), tint_values);
    }
    let layer = joined(pos, vec4f(glass_color(pos, s, is_kept)), rim_amount(pt, vec4f(s)), tint, tint_values);
    return layer * (1.0 - tint_values[12].w);
}

@fragment fn glass_rim_frag(@builtin(position) pos: vec4f) -> @location(0) vec4f { return glass_rim(pos, false); }
@fragment fn lit_rim_frag(@builtin(position) pos: vec4f) -> @location(0) vec4f { return glass_rim(pos, HALF_PRECISION); }
