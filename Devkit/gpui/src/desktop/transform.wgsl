struct Params {
    pose: vec4f,
    rect: vec4f,
    corner: vec4f,
}
@group(0) @binding(0) var layer: texture_2d<f32>;
@group(0) @binding(1) var<uniform> P: Params;
@group(0) @binding(2) var linear: sampler;

@vertex fn transform_vert(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return vec4f(f32(i & 1u) * 4.0 - 1.0, 1.0 - f32(i >> 1u) * 4.0, 0.0, 1.0);
}

@fragment fn transform_frag(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let uv = (pos.xy - P.pose.xy) / (P.pose.zw * vec2f(textureDimensions(layer)));
    var alpha = P.corner.y;
    if (P.rect.z > 0.0) {
        let half_size = P.rect.zw * 0.5;
        let radius = min(P.corner.x, min(half_size.x, half_size.y));
        let d = abs(pos.xy - P.rect.xy - half_size) - half_size + radius;
        let distance = length(max(d, vec2f(0.0))) + min(max(d.x, d.y), 0.0) - radius;
        alpha *= clamp(0.5 - distance, 0.0, 1.0);
    }
    return textureSampleLevel(layer, linear, uv, 0.0) * alpha;
}
