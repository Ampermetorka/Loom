@group(0) @binding(6) var<uniform> overlay_tint: array<vec4f, 13>;

@fragment fn tinted_rim_frag(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let pt = canvas_point(pos);
    let shape = vec4f(scene_sdf(pt, false));
    let tint = tint_amount(pt, shape.x, overlay_tint);
    let rim = rim_amount(pt, shape);
    return overlay_color(textureLoad(tex, vec2i(pos.xy), 0), rim, tint, overlay_tint);
}
