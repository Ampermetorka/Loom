@group(0) @binding(6) var<uniform> overlay_tint: array<vec4f, 13>;

@group(0) @binding(7) var original: texture_2d<f32>;
@group(0) @binding(8) var<uniform> opacity: vec4f;

@fragment fn tinted_rim_frag(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let pt = canvas_point(pos);
    let shape = vec4f(scene_sdf(pt, false));
    let tint = tint_amount(pt, shape.x, overlay_tint);
    let rim = rim_amount(pt, shape);
    let at = vec2i(pos.xy);
    let result = overlay_color(textureLoad(tex, at, 0), rim, tint, overlay_tint);
    return mix(textureLoad(original, at - vec2i(opacity.xy), 0), unpack4x8unorm(pack4x8unorm(result)), opacity.z);
}
