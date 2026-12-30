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

fn shade_surface(d: H, light: H4, rim: f32, tint: f32, brightness: H) -> H4 {

    let alpha = light.x;
    let ring = light.z;
    let hl = light.w;
    let shadow = H4(bias(U_shadow_cm0), HF(U_shadow_face_opacity)) * light.y;
    let under = H3(brightness);
    let face = mix(under, face_matrix(under), H3(HF(U_face_opacity)));
    var col = mix(shadow, H4(face, H(1.)), H4(alpha));
    col = col * (H(1.) - ring) + H4(H(0.), H(0.), H(0.), ring);
    let color = vec4f(finish_glass(col, hl, d, under));
    let below = vec4f(vec3f(under), 1.);
    if (rim == 0. && tint <= 0.) { return H4(color); }
    return H4(joined_color(saturate(color), below, rim, tint, tint_values));
}

@fragment fn glass_surface(@builtin(position) local: vec4f) -> @location(0) vec4f {
    let layer = floor(local.y / Q.w);
    let pos = local + vec4f(Q.x, Q.y - layer * Q.w, 0., 0.);
    let pt = canvas_point(pos);
    let s = scene_sdf(pt, false);
    let light = glass_lighting(pt, s);
    let rim = rim_amount(pt, vec4f(s));
    let tint = tint_amount(pt, f32(s.x), tint_values);
    let black = shade_surface(s.x, light, rim, tint, H(0.));
    if (layer > 0.) { return vec4f(black); }
    let white = shade_surface(s.x, light, rim, tint, H(1.));
    let gain = dot(white.rgb - black.rgb, H3(H(0.33333333)));
    let edge = HF(U_refraction_opacity) * H(ramp(f32(s.x), F(U_refraction_threshold0), F(U_refraction_threshold1)));
    let dm = F4(U_displacement_mat);
    let n = vec2f(s.yz);
    var normal = H2(H(dot(n, dm.xy)), H(dot(n, dm.zw)));
    if (F(U_shape_xform + 2) > 0.0) { normal = H2(vec2f(normal) * F2(U_shape_xform + 2)); }
    let off = bevel(HF(U_inner_refraction_amount), HF(U_inner_refraction_inv_height), -s.x);
    let coverage_or_edge = select(-f32(light.x), 1. + f32(edge), light.x == H(1.));
    return vec4f(vec2f(off * normal), coverage_or_edge, f32(gain));
}

@fragment fn scroll_glass(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let xy = vec2i(pos.xy - floor(Q.xy * 0.5) * 2.);
    let row = vec2i(0, i32(textureDimensions(sdfTex).y) / 2);
    let black = H4(textureLoad(sdfTex, xy + row, 0));
    let field = textureLoad(sdfTex, xy, 0);

    if (field.w < EPS) { return vec4f(black); }
    let size = vec2f(textureDimensions(tex)) * 8.;
    let uv = (canvas_point(pos) - F2(U_capture_origin)) * F(U_points_to_texels) / size;
    let at = pos.xy + field.xy * size * (F(U_device_scale) / F(U_points_to_texels));
    let raw = textureSampleLevel(beneath, smp, frame_uv(at, textureDimensions(beneath), Q), 0.);
    let fill = unpremul(sample(uv, 0.));
    let base = unpremul(H4(lin4p(raw)));
    let body = glass_fill(mix(base, fill, H3(H(0.12))), fill);
    let edge = select(HF(U_refraction_opacity), H(field.z - 1.), field.z >= 1.);
    let rgb = mix(body.rgb, fill, H3(edge));
    let mixed = select(rgb, H3(sqrt(vec3f(rgb))), linear_light());
    var response = mixed;
    if (field.z <= 0.) {
        let input = textureLoad(beneath, vec2i(pos.xy), 0);
        response = mix(H3(input.rgb), mixed, H3(H(-field.z)));
    }
    return vec4f(H4(black.rgb + response * H(field.w), black.a));
}
