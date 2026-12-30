struct TiltShiftOut { float4 position [[position]]; float2 uv; };

constant float loom3dTiltLevelSigma[7] = { 0.0, 2.0, 4.47, 9.17, 18.44, 36.93, 73.9 };

vertex TiltShiftOut loom3dTiltShiftVertex(uint vid [[vertex_id]]) {
    TiltShiftOut o;
    float2 p = float2(vid == 1 ? 3.0 : -1.0, vid == 2 ? 3.0 : -1.0);
    o.position = float4(p, 0.0, 1.0);
    o.uv = float2(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return o;
}

static float loom3dTiltLevel(float y, float4 shape) {
    float focus = shape.x, band = shape.y;
    float offset = y - focus;
    float distance = offset < 0.0 ? (-offset - band) / max(focus - band, 1e-4) : (offset - band) / max(1.0 - focus - band, 1e-4);
    float sigma = shape.z * smoothstep(0.0, 1.0, distance);
    float level = 0.0;
    for (int k = 0; k < 6; k++) {
        float lo = loom3dTiltLevelSigma[k], hi = loom3dTiltLevelSigma[k + 1];
        if (sigma > lo) { level = float(k) + saturate((sigma * sigma - lo * lo) / (hi * hi - lo * lo)); }
    }
    return min(level, shape.w);
}

fragment float4 loom3dTiltShiftDown(TiltShiftOut in [[stage_in]], texture2d<float> source [[texture(0)]], sampler linear [[sampler(0)]]) {
    float2 texel = 1.0 / float2(source.get_width(), source.get_height());
    const float3 weights = float3(6.0, 20.0, 6.0) / 32.0;
    float4 sum = float4(0.0);
    for (int y = 0; y < 3; y++) {
        for (int x = 0; x < 3; x++) {
            float2 offset = float2(float(x - 1), float(y - 1)) * (5.0 / 3.0) * texel;
            sum += source.sample(linear, in.uv + offset) * (weights[x] * weights[y]);
        }
    }
    return sum;
}

fragment float4 loom3dTiltShiftUp(TiltShiftOut in [[stage_in]], texture2d<float> coarse [[texture(0)]], sampler linear [[sampler(0)]], constant float4 *params [[buffer(0)]]) {
    float2 texel = 1.0 / float2(coarse.get_width(), coarse.get_height());
    const float3 weights = float3(0.25, 0.5, 0.25);
    float3 sum = float3(0.0);
    for (int y = 0; y < 3; y++) {
        for (int x = 0; x < 3; x++) {
            sum += coarse.sample(linear, in.uv + float2(float(x - 1), float(y - 1)) * texel).rgb * (weights[x] * weights[y]);
        }
    }
    float weight = saturate(loom3dTiltLevel(in.uv.y, params[0]) - params[1].x);
    float noise = fract(52.9829189 * fract(dot(in.position.xy, float2(0.06711056, 0.00583715))));
    return float4(sum + (noise - 0.5) * params[1].y / 255.0, weight);
}
