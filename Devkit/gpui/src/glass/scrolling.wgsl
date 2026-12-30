@group(0) @binding(2) var<uniform> capture: array<vec4f, 3>;

fn frame_uv(point: vec2f, dimensions: vec2u, region: vec4f) -> vec2f {
    let size = vec2f(dimensions);
    return clamp(point, max(region.xy, vec2f(0.)) + 0.5, min(region.zw, size) - 0.5) / size;
}

@fragment fn scroll_blur(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let limit = capture[0].zw - 1.;
    let center = pos.xy * 8. + capture[1].yz - 0.5;
    var color = H4(H(0.));
    for (var j = -3; j <= 3; j++) {
        for (var i = -3; i <= 3; i++) {
            let p = abs(center + vec2f(f32(i), f32(j)) * 3.75);
            let index = max(vec2f(0.), min(p, 2. * limit - p));
            let uv = frame_uv((capture[0].xy + index + 0.5) * capture[1].x, textureDimensions(tex), capture[2]);
            color += H4(textureSampleLevel(tex, smp, uv, 0.));
        }
    }
    return vec4f(color / H(49.));
}

@fragment fn glass_surface(@builtin(position) local: vec4f) -> @location(0) vec4f {
    let layer = floor(local.y / Q.w);
    let pos = local + vec4f(Q.x, Q.y - layer * Q.w, 0., 0.);
    let pt = canvas_point(pos);
    let s = scene_sdf(pt, false);
    if (layer < 1.) {
        let dm = F4(U_displacement_mat);
        let n = vec2f(s.yz);
        var normal = H2(H(dot(n, dm.xy)), H(dot(n, dm.zw)));
        if (F(U_shape_xform + 2) > 0.0) { normal = H2(vec2f(normal) * F2(U_shape_xform + 2)); }
        let off = bevel(HF(U_inner_refraction_amount), HF(U_inner_refraction_inv_height), -s.x);
        return vec4f(vec2f(off * normal), rim_amount(pt, vec4f(s)), tint_amount(pt, f32(s.x), tint_values));
    }
    return vec4f(H4(s.x, glass_lighting(pt, s).yzw));
}

@fragment fn scroll_glass(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let xy = vec2i(pos.xy - floor(Q.xy * 0.5) * 2.);
    let row = vec2i(0, i32(textureDimensions(sdfTex).y) / 2);
    let light = H4(textureLoad(sdfTex, xy + row, 0));
    let field = textureLoad(sdfTex, xy, 0);
    let d = light.x;
    let fw = max(H(fwidth(f32(d))), H(EPS));
    let alpha = H(saturate(f32(-d / fw) + 0.5));
    let ring = light.z;
    let hl = light.w;
    if (alpha == H(0.) && light.y < H(EPS) && ring < H(EPS) && hl < H(EPS)) {
        return joined(pos, vec4f(0.), field.z, field.w, tint_values);
    }
    let shadow = H4(bias(U_shadow_cm0), HF(U_shadow_face_opacity)) * light.y;
    var body = H4(H(0.));
    if (alpha > H(0.)) {
        let size = vec2f(textureDimensions(tex)) * 8.;
        let uv = (canvas_point(pos) - F2(U_capture_origin)) * F(U_points_to_texels) / size;
        let at = pos.xy + field.xy * size * (F(U_device_scale) / F(U_points_to_texels));
        let raw = textureSampleLevel(beneath, smp, frame_uv(at, textureDimensions(beneath), Q), 0.);
        let fill = unpremul(sample(uv, 0.));
        let base = unpremul(H4(lin4p(raw)));
        body = glass_fill(mix(base, fill, H3(H(0.12))), fill);
        let edge = HF(U_refraction_opacity) * H(ramp(f32(d), F(U_refraction_threshold0), F(U_refraction_threshold1)));
        body = H4(mix(body.rgb, fill, H3(edge)), body.a);
        let face = HF(U_face_opacity);
        if (face > H(0.)) { body = H4(mix(body.rgb, face_matrix(body.rgb), H3(face)), body.a); }
    }
    var col = mix(shadow, body, H4(alpha));
    col = col * (H(1.) - ring) + H4(H(0.), H(0.), H(0.), ring);
    var under = H3(H(0.));
    if (hl > H(EPS) && col.a < H(1.)) { under = unpremul(H4(lin4p(textureLoad(beneath, vec2i(pos.xy), 0)))); }
    let result = finish_glass(col, hl, d, under);
    return joined(pos, vec4f(result), field.z, field.w, tint_values);
}
