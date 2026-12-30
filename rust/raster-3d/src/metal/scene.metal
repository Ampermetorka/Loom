#include <metal_stdlib>
using namespace metal;
struct V { packed_float3 p; char4 n; uchar4 c; };
struct ModelV { float4 posU; float4 normV; float4 weights; ushort4 joints; uint2 pad; };
struct Inst { float4x4 m; uint color; uint params; uint boneOffset; uint boneCount; };
struct U {
    float4x4 viewProj; float4x4 lightViewProj; float4 camPos; float4 lightDir; float4 lightColor; float4 ambient;
    float4 fogColor; float4 fog; float4 pointPos[4]; float4 pointColor[4]; float4 clock; float4 ripples[4]; float4 shadow; float4 occluders[16]; float4 pushers[4]; float4 camRight; float4 camUp; float4 wind; float4 weather; float4 clouds; float4 cloudDrift; float4 phases;
};

constant float loom3dWrap = 4096.0;
constant float loom3dGustW1 = 6.2831853 * 847.0 / 4096.0;
constant float loom3dGustW2 = 6.2831853 * 1890.0 / 4096.0;

struct LoomPhase { uint whole; float part; };

static LoomPhase loom3dPhase(float wraps, float lo, float rate, float extra) {
    float scaled = loom3dWrap * rate;
    float n = floor(scaled);
    float wf = wraps * (scaled - n);
    float m = floor(wf);
    float x = (wf - m) + lo * rate + extra;
    float fx = floor(x);
    LoomPhase p;
    p.whole = uint(wraps) * uint(n) + uint(m) + uint(int(fx));
    p.part = x - fx;
    return p;
}

static uint loom3dHashCell(int2 c) {
    uint h = uint(c.x) * 0x8da6b343u + uint(c.y) * 0xd8163841u;
    h ^= h >> 15; h *= 0x2c1b3c6du; h ^= h >> 12; h *= 0x297a2d39u; h ^= h >> 15;
    return h;
}

static float loom3dValueNoise(float2 p) {
    float2 i = floor(p), f = fract(p);
    float2 s = f * f * (3.0 - 2.0 * f);
    int2 c = int2(i);
    float a = float(loom3dHashCell(c) & 0xffffu) / 65535.0;
    float b = float(loom3dHashCell(c + int2(1, 0)) & 0xffffu) / 65535.0;
    float d = float(loom3dHashCell(c + int2(0, 1)) & 0xffffu) / 65535.0;
    float e = float(loom3dHashCell(c + int2(1, 1)) & 0xffffu) / 65535.0;
    return mix(mix(a, b, s.x), mix(d, e, s.x), s.y);
}

static float loom3dCloud(float3 world, constant U &u) {
    if (u.clouds.x <= 0.0 || u.clouds.w <= 0.0) { return 1.0; }
    float2 p = (world.xz + u.cloudDrift.xy) / max(u.clouds.y, 0.5);
    float n = loom3dValueNoise(p) * 0.65 + loom3dValueNoise(p * 2.13 + 17.3) * 0.35;
    float edge = mix(0.02, 0.3, u.clouds.z);
    float mask = smoothstep(1.0 - u.clouds.x - edge, 1.0 - u.clouds.x + edge, n);
    return 1.0 - u.clouds.w * mask;
}

static float loom3dShadowAt(float3 world, float3 N, constant U &u, depth2d<float> shadowMap, sampler ss) {
    float4 lp = u.lightViewProj * float4(world + N * u.shadow.x * 1.5, 1.0);
    float3 p = lp.xyz / lp.w;
    float2 uv = float2(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    if (any(uv <= float2(0.0)) || any(uv >= float2(1.0)) || p.z >= 1.0) { return 1.0; }
    float z = p.z - u.shadow.y;
    float2 edge = min(uv, 1.0 - uv);
    float fade = saturate(min(edge.x, edge.y) * 24.0);
    float o = 0.75 / u.fog.w;
    float sum = shadowMap.sample_compare(ss, uv + float2(-o, -o), z) + shadowMap.sample_compare(ss, uv + float2(o, -o), z)
              + shadowMap.sample_compare(ss, uv + float2(-o, o), z) + shadowMap.sample_compare(ss, uv + float2(o, o), z);
    return mix(1.0, sum * 0.25, fade);
}

static float loom3dCapsuleOcclusion(float3 p, float3 n, constant U &u) {
    float keep = 1.0;
    int count = int(u.clock.w);
    for (int k = 0; k < count; k++) {
        float3 a = u.occluders[2 * k].xyz, b = u.occluders[2 * k + 1].xyz;
        float r = u.occluders[2 * k].w;
        float3 ba = b - a;
        float reach = length(ba) * 0.5 + r * 5.0;
        float3 m = p - (a + b) * 0.5;
        if (dot(m, m) > reach * reach) { continue; }
        float h = saturate(dot(p - a, ba) / max(dot(ba, ba), 1e-6));
        float3 d = a + ba * h - p;
        float l = length(d);
        if (l < 1e-4 || l > r * 6.0) { continue; }
        keep *= 1.0 - saturate(max(dot(n, d / l), 0.0) * min(r * r / (l * l), 1.0)) * 0.8;
    }
    return keep;
}

static float loom3dCapsuleShadow(float3 p, float3 dir, float reach, constant U &u) {
    float lightKeep = 1.0;
    int count = int(u.clock.w);
    for (int k = 0; k < count; k++) {
        float3 a = u.occluders[2 * k].xyz, b = u.occluders[2 * k + 1].xyz;
        float r = u.occluders[2 * k].w;
        float3 ba = b - a, oa = p - a;
        float span = length(ba) * 0.5 + r * 12.0;
        float3 m = p - (a + b) * 0.5;
        if (dot(m, m) > span * span) { continue; }
        float baba = dot(ba, ba), bard = dot(ba, dir), baoa = dot(ba, oa), rdoa = dot(dir, oa);
        float denom = baba - bard * bard;
        float s = denom > 1e-6 ? saturate((baoa - rdoa * bard) / denom) : 0.0;
        float3 oc = p - (a + ba * s);
        float bb = dot(oc, dir);
        float c = dot(oc, oc) - r * r;
        float h = bb * bb - c;
        float t = -bb - sqrt(max(h, 0.0));
        if (t <= 0.0 || t > reach) { continue; }
        float d = sqrt(max(0.0, r * r - h)) - r;
        lightKeep *= smoothstep(0.0, 1.0, 2.5 * 3.0 * d / t);
    }
    return lightKeep;
}
struct VO { float4 position [[position]]; float3 world; float3 normal; float4 color; float4 lightPos; uint params [[flat]]; };

static VO loom3dMake(V v, Inst i, constant U &u) {
    float4 w = i.m * float4(float3(v.p), 1.0);
    float3 c0 = i.m[0].xyz, c1 = i.m[1].xyz, c2 = i.m[2].xyz;
    float3 s2 = max(float3(dot(c0, c0), dot(c1, c1), dot(c2, c2)), float3(1e-8));
    float3 n = float3(v.n.xyz) / 127.0;
    VO o;
    o.position = u.viewProj * w;
    o.world = w.xyz;
    o.normal = float3x3(c0, c1, c2) * (n / s2);
    float4 vc = float4(v.c) / 255.0;
    float4 ic = unpack_unorm4x8_to_float(i.color);
    o.color = float4(vc.rgb * ic.rgb, vc.a);
    o.lightPos = u.lightViewProj * w;
    o.params = i.params;
    return o;
}

vertex VO loom3dVertex(uint vid [[vertex_id]], uint iid [[instance_id]], const device V *verts [[buffer(0)]], const device Inst *inst [[buffer(1)]], constant U &u [[buffer(2)]]) {
    Inst i = inst[iid];
    return loom3dMake(verts[vid], i, u);
}

struct VOM { float4 position [[position]]; float3 world; float3 normal; float4 color; float4 lightPos; uint params [[flat]]; float3 local; float3 localNormal; float3 localCamera [[flat]]; float3 modelX [[flat]]; float3 modelY [[flat]]; float3 modelZ [[flat]]; };

static float3x3 loom3dInverse(float3x3 m) {
    float3 a = m[0], b = m[1], c = m[2];
    float3 r0 = cross(b, c), r1 = cross(c, a), r2 = cross(a, b);
    float d = dot(a, r0);
    float k = abs(d) > 1e-12 ? 1.0 / d : 0.0;
    return transpose(float3x3(r0 * k, r1 * k, r2 * k));
}

vertex VOM loom3dMaterialVertex(uint vid [[vertex_id]], uint iid [[instance_id]], const device V *verts [[buffer(0)]], const device Inst *inst [[buffer(1)]], constant U &u [[buffer(2)]]) {
    Inst i = inst[iid];
    V v = verts[vid];
    VO b = loom3dMake(v, i, u);
    float3x3 linear = float3x3(i.m[0].xyz, i.m[1].xyz, i.m[2].xyz);
    VOM o;
    o.position = b.position; o.world = b.world; o.normal = b.normal; o.color = b.color; o.lightPos = b.lightPos; o.params = b.params;
    o.local = float3(v.p);
    o.localNormal = float3(v.n.xyz) / 127.0;
    o.localCamera = loom3dInverse(linear) * (u.camPos.xyz - i.m[3].xyz);
    o.modelX = linear[0]; o.modelY = linear[1]; o.modelZ = linear[2];
    return o;
}

vertex float4 loom3dShadowVertex(uint vid [[vertex_id]], uint iid [[instance_id]], const device V *verts [[buffer(0)]], const device Inst *inst [[buffer(1)]], constant U &u [[buffer(2)]]) {
    Inst i = inst[iid];
    if ((i.params & 4u) == 0u) { return float4(0.0, 0.0, -2.0, 1.0); }
    float3 p = float3(verts[vid].p);
    return u.lightViewProj * (i.m * float4(p, 1.0));
}

static float2 loom3dGloss(uint params) {
    return float2((params >> 8) & 255u, (params >> 16) & 255u) / 255.0;
}

static float3 loom3dShade(VO in, float3 base, float ao, float2 gloss, constant U &u, depth2d<float> shadowMap, sampler ss) {
    uint mat = in.params & 3u;
    float3 col;
    if (mat == 0u) {
        col = base;
    } else {
        float3 N = normalize(in.normal);
        float3 L = -u.lightDir.xyz;
        float ndl = max(dot(N, L), 0.0);
        float sh = 1.0;
        bool receives = u.lightDir.w > 0.5 && (in.params & 8u) != 0u;
        if (receives && ndl > 0.0) { sh = loom3dShadowAt(in.world, N, u, shadowMap, ss); }
        float ambientKeep = receives ? mix(u.shadow.w, 1.0, sh * smoothstep(0.0, 0.2, ndl)) : 1.0;
        float contact = u.clock.w > 0.5 ? loom3dCapsuleOcclusion(in.world, N, u) : 1.0;
        float hemi = 0.8 + 0.2 * N.y;
        float cloud = loom3dCloud(in.world, u);
        float3 lit = u.ambient.rgb * hemi * ao * ambientKeep * contact + u.lightColor.rgb * ndl * mix(1.0 - u.shadow.z, 1.0, sh) * mix(0.75, 1.0, ao) * cloud;
        int count = int(u.ambient.w);
        for (int k = 0; k < count; k++) {
            float3 d = u.pointPos[k].xyz - in.world;
            float dist = length(d);
            float att = saturate(1.0 - dist / u.pointPos[k].w);
            float diffuse = max(dot(N, d / max(dist, 1e-4)), 0.0) * att * att;
            if (diffuse > 0.0 && u.clock.w > 0.5 && (in.params & 8u) != 0u) { diffuse *= loom3dCapsuleShadow(in.world, d / max(dist, 1e-4), dist, u) * contact; }
            lit += u.pointColor[k].rgb * diffuse;
        }
        col = base * lit;
        if (mat == 2u) {
            float rough = gloss.x;
            float metal = gloss.y;
            float3 V = normalize(u.camPos.xyz - in.world);
            float3 H = normalize(V + L);
            float shin = exp2(10.0 * (1.0 - rough) + 1.0);
            float spec = pow(max(dot(N, H), 0.0), shin) * (shin + 8.0) / 25.0 * ndl * sh;
            float3 F0 = mix(float3(0.04), base, metal);
            float3 F = F0 + (1.0 - F0) * pow(1.0 - max(dot(N, V), 0.0), 5.0) * (1.0 - rough) * 0.5;
            col = base * (1.0 - metal) * lit + F * (spec * u.lightColor.rgb + u.ambient.rgb * 0.5 * ao);
        }
    }
    if (u.fog.z > 0.5) {
        float d = distance(u.camPos.xyz, in.world);
        float f = saturate((d - u.fog.x) / max(u.fog.y - u.fog.x, 1e-3));
        col = mix(col, u.fogColor.rgb, f);
    }
    if (u.weather.x > 0.0) {
        col = mix(col, u.fogColor.rgb, u.weather.x * 0.4 * exp(-max(in.world.y, 0.0) * 1.2));
    }
    return col;
}

static float3 loom3dShade(VO in, float3 base, float ao, constant U &u, depth2d<float> shadowMap, sampler ss) {
    return loom3dShade(in, base, ao, loom3dGloss(in.params), u, shadowMap, ss);
}

fragment float4 loom3dFragment(VO in [[stage_in]], constant U &u [[buffer(0)]], depth2d<float> shadowMap [[texture(0)]], sampler ss [[sampler(0)]]) {
    return float4(loom3dShade(in, in.color.rgb, in.color.a, u, shadowMap, ss), 1.0);
}

struct GOut { float4 color [[color(0)]]; float4 g [[color(1)]]; };

static float4 loom3dGBuffer(float3 world, float3 normal, uint params, constant U &u) {
    float d = distance(u.camPos.xyz, world);
    uint style = (params >> 28) & 7u;
    float3 n = normal * rsqrt(max(dot(normal, normal), 1e-8));
    uint set = ((params >> 26) & 3u) | ((params >> 29) & 4u);
    return float4(d / (d + 8.0), float(min(style, 7u)) / 7.0, float((set << 1) | (style == 3u ? 1u : 0u)) / 15.0, dot(n, float3(0.36, 0.8, 0.48)) * 0.5 + 0.5);
}

fragment GOut loom3dFragmentG(VO in [[stage_in]], constant U &u [[buffer(0)]], depth2d<float> shadowMap [[texture(0)]], sampler ss [[sampler(0)]]) {
    GOut o;
    o.color = float4(loom3dShade(in, in.color.rgb, in.color.a, u, shadowMap, ss), 1.0);
    o.g = loom3dGBuffer(in.world, in.normal, in.params, u);
    return o;
}

struct GlyphMat { float4 cellFillGrain; float4 countSparseInk; uint4 codes; float4 extra; float4 live; };

static float loom3dFogFactor(float3 world, constant U &u) {
    if (u.fog.z < 0.5) { return 0.0; }
    return saturate((distance(u.camPos.xyz, world) - u.fog.x) / max(u.fog.y - u.fog.x, 1e-3));
}

static float3 loom3dWeathered(float3 albedo, float ink, float3 n, constant U &u) {
    if (u.weather.y <= 0.0 && u.weather.w <= 0.0) { return albedo; }
    float up = saturate(normalize(n).y * 1.5 - 0.3);
    if (u.weather.y > 0.0) { albedo = mix(albedo, float3(0.92), u.weather.y * up * ink); }
    if (u.weather.w > 0.0) { albedo *= 1.0 - 0.28 * u.weather.w * (0.4 + 0.6 * up); }
    return albedo;
}

static float3 loom3dWetSheen(float3 lit, float3 world, float3 n, constant U &u) {
    if (u.weather.w <= 0.0) { return lit; }
    float3 N = normalize(n);
    float3 V = normalize(u.camPos.xyz - world);
    float spec = pow(max(dot(reflect(-V, N), -u.lightDir.xyz), 0.0), 40.0);
    float3 sheen = u.lightColor.rgb * spec * 0.3 * u.weather.w * saturate(N.y);
    float3 capped = min(sheen, lit * 0.3);
    float3 room = saturate(1.0 - lit);
    return lit + capped * room / max(room + capped, float3(1e-3));
}

static float3 loom3dInkFloor(float3 lit, float3 stroke, float ink, GlyphMat g, float3 world, constant U &u) {
    if (g.extra.y <= 0.0 || ink <= 0.0) { return lit; }
    float3 floorColor = mix(stroke * g.extra.y, u.fogColor.rgb, loom3dFogFactor(world, u));
    return max(lit, floorColor * ink);
}
constant float2 loom3dGlyphSlot = float2(40.0, 64.0);

static float loom3dGlyphInk(texture2d_array<float> atlas, sampler gs, float2 uv, uint code, uint weight, float2 dx, float2 dy) {
    uint page = code < 128u ? code - 33u + weight * 94u : 282u + code - 128u + weight * 64u;
    if (code <= 32u || code == 127u || weight > 2u || page >= atlas.get_array_size()) { return 0.0; }
    float a = atlas.sample(gs, uv, page, gradient2d(dx, dy)).r;
    float texels = max(length(dx * loom3dGlyphSlot), length(dy * loom3dGlyphSlot));
    float sharp = saturate((a - 0.45) * 1.6 / clamp(texels, 0.04, 1.0) + 0.5);
    return mix(sharp, saturate(a * 1.25), saturate(texels - 1.5));
}

static float loom3dGust(float3 world, constant U &u) {
    if (u.wind.z <= 0.0) { return 0.0; }
    float phase = dot(world.xz, u.wind.xy) * 0.8;
    return u.wind.z * u.weather.z * saturate(0.55 + 0.3 * sin(u.clock.x * loom3dGustW1 - phase) + 0.15 * sin(u.clock.x * loom3dGustW2 - phase * 1.7 + world.x * 0.3));
}

static uint loom3dGlyphPick(uint h, uint count) {
    return min(((h & 0xffffu) * count) >> 16, count - 1u);
}

static uint loom3dPick(uint h, uint slot, uint count) {
    uint x = h ^ (slot * 0x9e3779b9u);
    x ^= x >> 16; x *= 0x7feb352du; x ^= x >> 15;
    return loom3dGlyphPick(x, count);
}

static float loom3dGustWave(float3 world, constant U &u) {
    if (u.wind.z <= 0.0) { return 0.0; }
    float phase = dot(world.xz, u.wind.xy) * 0.8;
    float t = u.clock.x;
    return u.wind.z * u.weather.z * (-0.3 / loom3dGustW1 * cos(loom3dGustW1 * t - phase) - 0.15 / loom3dGustW2 * cos(loom3dGustW2 * t - phase * 1.7 + world.x * 0.3));
}

static float loom3dLightLevel(float3 world, float3 n, constant U &u, depth2d<float> shadowMap, sampler ss) {
    float3 N = normalize(n);
    float ndl = max(dot(N, -u.lightDir.xyz), 0.0);
    float sh = 1.0;
    if (u.lightDir.w > 0.5 && ndl > 0.0) {
        float4 lp = u.lightViewProj * float4(world + N * u.shadow.x * 1.5, 1.0);
        float3 p = lp.xyz / lp.w;
        float2 uv = float2(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
        if (all(uv > float2(0.0)) && all(uv < float2(1.0)) && p.z < 1.0) { sh = shadowMap.sample_compare(ss, uv, p.z - u.shadow.y); }
    }
    float luminance = dot(u.lightColor.rgb, float3(0.3, 0.5, 0.2));
    return 8.0 * ndl * sh * loom3dCloud(world, u) * min(luminance, 2.0) + 2.0 * dot(u.ambient.rgb, float3(0.3, 0.5, 0.2));
}

static float2 loom3dGlyphPlane(float3 lp, float3 ln, GlyphMat g) {
    float3 an = abs(ln);
    float2 plane;
    if (an.y >= an.x && an.y >= an.z) {
        plane = float2(lp.x, ln.y >= 0.0 ? lp.z : -lp.z);
    } else if (an.x >= an.z) {
        plane = float2(ln.x >= 0.0 ? -lp.z : lp.z, -lp.y);
    } else {
        plane = float2(ln.z >= 0.0 ? lp.x : -lp.x, -lp.y);
    }
    return plane / max(g.cellFillGrain.xy, float2(1e-3));
}

static float loom3dGlyphInkAt(float3 lp, float3 ln, GlyphMat g, texture2d_array<float> atlas, sampler gs) {
    float2 q = loom3dGlyphPlane(lp, ln, g);
    float2 dx = dfdx(q), dy = dfdy(q);
    float2 cell = floor(q);
    uint h = loom3dHashCell(int2(cell));
    if (float((h >> 16) & 255u) / 255.0 < g.countSparseInk.y) { return 0.0; }
    uint count = clamp(uint(g.countSparseInk.x), 1u, 16u);
    uint k = loom3dGlyphPick(h, count);
    return loom3dGlyphInk(atlas, gs, q - cell, (g.codes[k >> 2] >> ((k & 3u) * 8u)) & 255u, uint(g.countSparseInk.w) & 3u, dx, dy);
}

static float loom3dCardInk(float2 uv, uint card, GlyphMat g, texture2d_array<float> atlas, sampler gs) {
    uint count = clamp(uint(g.countSparseInk.x), 1u, 16u);
    uint k = loom3dGlyphPick(card, count);
    return loom3dGlyphInk(atlas, gs, uv, (g.codes[k >> 2] >> ((k & 3u) * 8u)) & 255u, uint(g.countSparseInk.w) & 3u, dfdx(uv), dfdy(uv));
}

static float3 loom3dGlyphAlbedo(float3 base, float3 lp, float3 ln, GlyphMat g, texture2d_array<float> atlas, sampler gs, thread float &inkOut, thread float3 &stroke, float3 world, float motion, float lightLevel, constant U &u) {
    float2 q = loom3dGlyphPlane(lp, ln, g);
    float2 dx = dfdx(q), dy = dfdy(q);
    float2 cell = floor(q);
    uint h = loom3dHashCell(int2(cell));
    uint count = clamp(uint(g.countSparseInk.x), 1u, 16u);
    uint weight = uint(g.countSparseInk.w) & 3u;
    uint k = loom3dGlyphPick(h, count);
    float ink = 0.0;
    if (float((h >> 16) & 255u) / 255.0 >= g.countSparseInk.y) {
        if (g.live.w > 0.5) {
            LoomPhase idle = loom3dPhase(u.phases.x, u.clock.x, g.live.x, float((h >> 8) & 255u) / 255.0);
            LoomPhase driven = loom3dPhase(u.phases.y, u.phases.z, g.live.z, g.live.z * loom3dGustWave(world, u) + g.live.y * motion + g.extra.z * lightLevel + float((h >> 12) & 255u) / 255.0);
            uint s = idle.whole + driven.whole * 7919u;
            uint now = loom3dPick(h, s, count);
            uint before = loom3dPick(h, s - 1u, count);
            float fade = clamp(g.live.x * 0.06, 0.0, 0.5);
            float t = idle.part;
            ink = loom3dGlyphInk(atlas, gs, q - cell, (g.codes[now >> 2] >> ((now & 3u) * 8u)) & 255u, weight, dx, dy);
            if (t < fade && before != now) {
                float old = loom3dGlyphInk(atlas, gs, q - cell, (g.codes[before >> 2] >> ((before & 3u) * 8u)) & 255u, weight, dx, dy);
                ink = mix(old, ink, t / fade);
            }
        } else {
            ink = loom3dGlyphInk(atlas, gs, q - cell, (g.codes[k >> 2] >> ((k & 3u) * 8u)) & 255u, weight, dx, dy);
        }
    }
    float grain = 1.0 + (float(h >> 24) / 255.0 - 0.5) * g.cellFillGrain.w;
    inkOut = ink;
    stroke = base * grain;
    return base * grain * mix(g.cellFillGrain.z, g.countSparseInk.z, ink);
}

static float loom3dStreak(float3 r, float3 l, float jitter) {
    float2 rh = r.xz, lh = l.xz;
    float lateral = dot(rh, rh) > 1e-6 && dot(lh, lh) > 1e-6 ? 1.0 - dot(normalize(rh), normalize(lh)) : 1.0;
    float vertical = r.y - l.y + jitter;
    return exp(-lateral / 0.0012) * exp(-(vertical * vertical) / 0.05);
}

static float3 loom3dWater(float3 world, float3 base, GlyphMat g, constant U &u, texture2d_array<float> atlas, sampler gs, depth2d<float> shadowMap, sampler ss) {
    float t = u.clock.x;
    uint weight = uint(g.countSparseInk.w) & 3u;
    float3 v = normalize(u.camPos.xyz - world);
    float sh = u.lightDir.w > 0.5 ? loom3dShadowAt(world, float3(0.0, 1.0, 0.0), u, shadowMap, ss) : 1.0;
    float ambientKeep = u.lightDir.w > 0.5 ? mix(u.shadow.w, 1.0, sh) : 1.0;
    float fresnel = pow(1.0 - saturate(v.y), 4.0);
    float3 col = (base * (u.ambient.rgb * 0.5 + 0.08) + u.fogColor.rgb * fresnel * 0.3) * ambientKeep;
    float2 drift = float2(u.phases.x * (loom3dWrap * 0.12) + t * 0.12, 0.0);
    float2 size = max(g.cellFillGrain.xy, float2(1e-3));
    float2 q = (world.xz + drift) / size;
    float2 dx = dfdx(q), dy = dfdy(q);
    float2 cell = floor(q);
    float2 centre = (cell + 0.5) * size - drift;
    float3 cw = float3(centre.x, world.y, centre.y);
    float3 cv = normalize(u.camPos.xyz - cw);
    float3 r = float3(-cv.x, cv.y, -cv.z);
    uint h = loom3dHashCell(int2(cell));
    float jitter = (float(h >> 24) / 255.0 - 0.5) * 0.06;
    float cloud = loom3dCloud(world, u);
    col *= mix(1.0, 0.7, 1.0 - cloud);
    float3 glow = u.lightColor.rgb * loom3dStreak(r, -u.lightDir.xyz, jitter) * sh * cloud;
    int count = int(u.ambient.w);
    for (int k = 0; k < count; k++) {
        float3 d = u.pointPos[k].xyz - cw;
        float dist = length(d);
        float att = saturate(1.0 - dist / (u.pointPos[k].w * 2.5));
        glow += u.pointColor[k].rgb * loom3dStreak(r, d / max(dist, 1e-4), jitter) * att;
    }
    float level = max(glow.r, max(glow.g, glow.b));
    uint glyphCount = clamp(uint(g.countSparseInk.x), 1u, 16u);
    uint k = min(((h & 0xffffu) * glyphCount) >> 16, glyphCount - 1u);
    if (g.live.w > 0.5) {
        LoomPhase idle = loom3dPhase(u.phases.x, t, g.live.x, float((h >> 8) & 255u) / 255.0 + g.live.z * loom3dGustWave(world, u));
        LoomPhase gust = loom3dPhase(u.phases.y, u.phases.z, g.live.z, idle.part);
        k = loom3dPick(h, idle.whole + gust.whole, glyphCount);
    }
    uint code = level > 0.55 ? 61u : (level > 0.18 ? 45u : (g.codes[k >> 2] >> ((k & 3u) * 8u)) & 255u);
    float ink = loom3dGlyphInk(atlas, gs, q - cell, code, weight, dx, dy);
    if (level > 0.18) {
        col += glow / max(level, 1e-4) * ink * (level > 0.55 ? 1.4 : 0.8);
    } else {
        float waves = sin(world.z * 14.0 + sin(world.x * 3.0 + t * (6.2831853 * 652.0 / 4096.0)) * 1.2 + t * (6.2831853 * 717.0 / 4096.0));
        float glints = pow(max(0.0, waves), 28.0) * 0.5 * sh;
        float marks = step(0.65, sin(world.z * 3.0 + world.x * 0.9 + t * (6.2831853 * 196.0 / 4096.0)));
        float rings = 0.0;
        int ripples = int(u.clock.z);
        for (int i = 0; i < ripples; i++) {
            float dist = length(world.xz - u.ripples[i].xz);
            rings += pow(max(0.0, sin(dist * 20.0 - t * (6.2831853 * 2282.0 / 4096.0))), 22.0) * exp(-dist * 0.65) * u.ripples[i].w;
        }
        if (u.wind.w > 0.0) {
            float2 rcell = floor(world.xz / 0.7);
            uint rh = loom3dHashCell(int2(rcell) + int2(9001, 77));
            float life = fract(t * (5325.0 / 4096.0) + float(rh & 0xffffu) / 65535.0);
            float2 drop = (rcell + 0.25 + 0.5 * float2(float((rh >> 16) & 255u), float(rh >> 24)) / 255.0) * 0.7;
            float gap = abs(length(world.xz - drop) - life * 0.3);
            float live = float((rh >> 8) & 255u) / 255.0 < u.wind.w ? 1.0 : 0.0;
            rings += saturate(1.0 - gap / 0.025) * (1.0 - life) * live;
        }
        float3 tint = mix(base, float3(1.0), 0.35) + u.lightColor.rgb * 0.15;
        col += tint * ink * (marks * 0.25 * g.countSparseInk.z + glints + saturate(rings) * 0.9) * ambientKeep;
    }
    if (u.fog.z > 0.5) {
        float f = saturate((distance(u.camPos.xyz, world) - u.fog.x) / max(u.fog.y - u.fog.x, 1e-3));
        col = mix(col, u.fogColor.rgb, f);
    }
    return col;
}

struct VOG { float4 position [[position]]; float3 world; float3 normal; float4 color; float4 lightPos; uint params [[flat]]; float3 local; float3 localNormal; float2 uv; uint card [[flat]]; };

static VO loom3dFromGlyph(VOG in) {
    VO v;
    v.position = in.position; v.world = in.world; v.normal = in.normal; v.color = in.color; v.lightPos = in.lightPos; v.params = in.params;
    return v;
}

static float3 loom3dInstanceScale(Inst i) {
    return float3(length(i.m[0].xyz), length(i.m[1].xyz), length(i.m[2].xyz));
}

vertex VOG loom3dVertexGlyph(uint vid [[vertex_id]], uint iid [[instance_id]], const device V *verts [[buffer(0)]], const device Inst *inst [[buffer(1)]], constant U &u [[buffer(2)]]) {
    Inst i = inst[iid];
    V v = verts[vid];
    VO b = loom3dMake(v, i, u);
    VOG o;
    o.position = b.position; o.world = b.world; o.normal = b.normal; o.color = b.color; o.lightPos = b.lightPos; o.params = b.params;
    o.local = float3(v.p) * loom3dInstanceScale(i);
    o.localNormal = float3(v.n.xyz) / 127.0;
    o.uv = float2(0.0);
    o.card = 0u;
    return o;
}

fragment float4 loom3dFragmentGlyph(VOG in [[stage_in]], constant U &u [[buffer(0)]], depth2d<float> shadowMap [[texture(0)]], sampler ss [[sampler(0)]],
        const device GlyphMat *glyphs [[buffer(3)]], texture2d_array<float> atlas [[texture(2)]], sampler gs [[sampler(2)]]) {
    float3 base = in.color.rgb;
    if ((in.params & 3u) == 3u) {
        GlyphMat g = glyphs[(in.params >> 8) & 127u];
        if (g.countSparseInk.w > 3.5) { return float4(loom3dWater(in.world, base, g, u, atlas, gs, shadowMap, ss), 1.0); }
        float ink = 0.0;
        float3 stroke = base;
        float light = g.extra.z > 0.0 ? loom3dLightLevel(in.world, in.normal, u, shadowMap, ss) : 0.0;
        float3 albedo = loom3dWeathered(loom3dGlyphAlbedo(base, in.local, in.localNormal, g, atlas, gs, ink, stroke, in.world, float((in.params >> 16) & 255u) / 8.0, light, u), ink, in.normal, u);
        if (g.extra.x > 0.0 && ink < g.extra.x) { discard_fragment(); }
        float3 lit = loom3dWetSheen(loom3dShade(loom3dFromGlyph(in), albedo, in.color.a, u, shadowMap, ss), in.world, in.normal, u);
        return float4(loom3dInkFloor(lit, stroke, ink, g, in.world, u), 1.0);
    }
    return float4(loom3dShade(loom3dFromGlyph(in), base, in.color.a, u, shadowMap, ss), 1.0);
}

struct VignetteOut { float4 position [[position]]; float2 uv; };

vertex VignetteOut loom3dVignetteVertex(uint vid [[vertex_id]]) {
    VignetteOut o;
    float2 p = float2(vid == 1 ? 3.0 : -1.0, vid == 2 ? 3.0 : -1.0);
    o.position = float4(p, 0.0, 1.0);
    o.uv = p * 0.5 + 0.5;
    return o;
}

fragment float4 loom3dVignetteFragment(VignetteOut in [[stage_in]], constant U &u [[buffer(0)]]) {
    float k = 1.0 - smoothstep(0.3, 0.79, length((in.uv - 0.5) * float2(1.0, 1.12))) * u.clock.y;
    return float4(k, k, k, 1.0);
}

struct Card { float x, y, z, height; uint color; uint glyph; };
struct GO { float4 position [[position]]; float3 world; float4 color; float4 lightPos; float2 uv; uint glyph [[flat]]; uint params [[flat]]; };

static float2 loom3dCorner(uint vid) {
    return float2(vid == 1u || vid == 2u || vid == 4u ? 1.0 : 0.0, vid == 2u || vid == 4u || vid == 5u ? 1.0 : 0.0);
}

struct GrassLive { float4 rates; uint4 codes; };

vertex GO loom3dGrassVertex(uint vid [[vertex_id]], uint iid [[instance_id]], const device Card *cards [[buffer(0)]], const device Inst *field [[buffer(1)]], constant U &u [[buffer(2)]], constant GrassLive &live [[buffer(3)]]) {
    Card c = cards[iid];
    Inst i = field[0];
    float2 k = loom3dCorner(vid);
    float3 root = (i.m * float4(c.x, c.y, c.z, 1.0)).xyz;
    float scale = length(i.m[1].xyz);
    float h = c.height * scale;
    float3 toCamera = u.camPos.xyz - root;
    float3 viewDir = length(toCamera) > 1e-4 ? normalize(toCamera) : float3(0.0, 0.0, 1.0);
    float3 right = cross(float3(0.0, 1.0, 0.0), viewDir);
    right = length(right) > 1e-3 ? normalize(right) : float3(1.0, 0.0, 0.0);
    float3 up = normalize(cross(viewDir, right));
    float phase = float(c.glyph >> 24) / 255.0 * 6.2831;
    float sway = sin(u.phases.w + root.x * 0.7 + root.z * 0.4 + phase) * k.y * h * 0.12 * as_type<float>(i.boneOffset) * u.weather.z;
    float3 world = root + right * ((k.x - 0.5) * h * 0.625 + sway) + up * (k.y * h);
    float2 bend = float2(0.0);
    float lower = 0.0;
    for (int p = 0; p < 4; p++) {
        float r = u.pushers[p].w;
        if (r <= 0.0) { continue; }
        float2 d = root.xz - u.pushers[p].xz;
        float dist = length(d);
        if (dist >= r || dist < 1e-3) { continue; }
        float f = 1.0 - dist / r;
        bend += d / dist * f * f;
        lower += f * f;
    }
    world += float3(bend.x, -min(lower, 1.0) * 0.45, bend.y) * (k.y * h);
    GO o;
    o.position = u.viewProj * float4(world, 1.0);
    o.world = world;
    o.color = unpack_unorm4x8_to_float(c.color) * unpack_unorm4x8_to_float(i.color);
    o.lightPos = u.lightViewProj * float4(world, 1.0);
    o.uv = float2(k.x, 1.0 - k.y);
    uint code = c.glyph & 255u;
    if (live.rates.w > 0.5) {
        float cardPhase = float(c.glyph >> 24) / 255.0 * 6.2831;
        float turns = loom3dPhase(u.phases.x, u.clock.x, live.rates.x, 0.0).part + loom3dPhase(u.phases.y, u.phases.z, live.rates.z * 1.5 / 6.2831853, 0.0).part;
        float wave = sin(6.2831853 * turns + live.rates.z * 1.5 * loom3dGustWave(root, u) + live.rates.y * (length(bend) + lower) * 3.0 + cardPhase);
        world += up * (k.y * h * 0.08 * wave);
        o.position = u.viewProj * float4(world, 1.0);
        o.world = world;
        o.lightPos = u.lightViewProj * float4(world, 1.0);
        o.color.rgb *= 1.0 + 0.12 * wave;
    }
    o.glyph = code | (min(i.boneCount, 2u) << 8);
    o.params = i.params;
    return o;
}

static float4 loom3dGrassColor(GO in, constant U &u, depth2d<float> shadowMap, sampler ss, texture2d_array<float> atlas, sampler gs) {
    float ink = loom3dGlyphInk(atlas, gs, in.uv, in.glyph & 255u, in.glyph >> 8, dfdx(in.uv), dfdy(in.uv));
    if (ink < 0.4) { discard_fragment(); }
    VO v;
    v.position = in.position; v.world = in.world; v.normal = float3(0.0, 1.0, 0.0); v.color = in.color; v.lightPos = in.lightPos; v.params = in.params;
    return float4(loom3dShade(v, in.color.rgb * (0.7 + (1.0 - in.uv.y) * 0.4), 1.0, u, shadowMap, ss), 1.0);
}

fragment float4 loom3dGrassFragment(GO in [[stage_in]], constant U &u [[buffer(0)]], depth2d<float> shadowMap [[texture(0)]], sampler ss [[sampler(0)]], texture2d_array<float> atlas [[texture(2)]], sampler gs [[sampler(2)]]) {
    return loom3dGrassColor(in, u, shadowMap, ss, atlas, gs);
}

fragment GOut loom3dGrassFragmentG(GO in [[stage_in]], constant U &u [[buffer(0)]], depth2d<float> shadowMap [[texture(0)]], sampler ss [[sampler(0)]], texture2d_array<float> atlas [[texture(2)]], sampler gs [[sampler(2)]]) {
    GOut o;
    o.color = loom3dGrassColor(in, u, shadowMap, ss, atlas, gs);
    o.g = loom3dGBuffer(in.world, float3(0.0, 1.0, 0.0), in.params, u);
    return o;
}

struct Spot { packed_float3 centre; packed_float3 across; packed_float3 along; packed_float3 color; uint look; };

vertex GO loom3dParticleVertex(uint vid [[vertex_id]], uint iid [[instance_id]], const device Spot *spots [[buffer(0)]], constant U &u [[buffer(2)]]) {
    Spot s = spots[iid];
    float2 k = loom3dCorner(vid);
    float3 world = float3(s.centre) + float3(s.across) * (k.x - 0.5) + float3(s.along) * (k.y - 0.5);
    GO o;
    o.position = u.viewProj * float4(world, 1.0);
    o.world = world;
    o.color = float4(float3(s.color), 1.0);
    o.lightPos = u.lightViewProj * float4(world, 1.0);
    o.uv = float2((s.look & 512u) != 0u ? 0.5 + (k.x - 0.5) * 0.35 : k.x, 1.0 - k.y);
    o.glyph = s.look & 255u;
    o.params = (s.look >> 8) & 1u;
    return o;
}

struct PO { float4 position [[position]]; float3 world; float3 normal; float4 color; float4 lightPos; uint params [[flat]]; float2 uv; float3 axisX [[flat]]; float3 axisY [[flat]]; float3 axisZ [[flat]]; float3 centre [[flat]]; float4 bevel [[flat]]; float shade [[flat]]; };

vertex PO loom3dPanelVertex(uint vid [[vertex_id]], uint iid [[instance_id]], const device V *verts [[buffer(0)]], const device Inst *inst [[buffer(1)]], constant U &u [[buffer(2)]], constant float4 &shape [[buffer(3)]]) {
    V v = verts[vid];
    Inst i = inst[iid];
    VO b = loom3dMake(v, i, u);
    PO o;
    o.position = b.position; o.world = b.world; o.normal = b.normal; o.color = b.color; o.lightPos = b.lightPos; o.params = b.params;
    o.uv = float2(float(v.p[0]) + 0.5, 0.5 - float(v.p[1]));
    o.axisX = float3(0.0); o.axisY = float3(0.0); o.axisZ = float3(0.0); o.centre = float3(0.0); o.bevel = float4(0.0); o.shade = shape.y;
    if (shape.x > 0.0) {
        float3 c0 = i.m[0].xyz, c1 = i.m[1].xyz, c2 = i.m[2].xyz;
        float w = max(length(c0), 1e-6), h = max(length(c1), 1e-6), d = max(length(c2), 1e-6);
        float depth = w * 0.5;
        float r = min(shape.x * w, min(w, h) * 0.5);
        float2 inner = float2(w * 0.5 - r, h * 0.5 - r);
        float2 flatShare = inner / (inner + r * 1.5707963);
        float2 a = float2(float(v.p[0]), float(v.p[1])) * 2.0;
        float2 m = min(abs(a), float2(1.0));
        float2 side = float2(a.x < 0.0 ? -1.0 : 1.0, a.y < 0.0 ? -1.0 : 1.0);
        float2 bend = float2(m.x <= flatShare.x ? 0.0 : (m.x - flatShare.x) / max(1.0 - flatShare.x, 1e-6), m.y <= flatShare.y ? 0.0 : (m.y - flatShare.y) / max(1.0 - flatShare.y, 1e-6)) * 1.5707963;
        float2 run = float2(m.x <= flatShare.x ? m.x / max(flatShare.x, 1e-6) * inner.x : inner.x, m.y <= flatShare.y ? m.y / max(flatShare.y, 1e-6) * inner.y : inner.y);
        float2 out = r * sin(bend);
        float reach = length(out);
        if (reach > r) { out *= r / reach; reach = r; }
        float lift = sqrt(max(r * r - reach * reach, 0.0));
        float3 q = float3(side * (run + out), depth - r + lift);
        float3 n = float3(side * out, lift) / max(r, 1e-6);
        float4 world = i.m * float4(q.x / w, q.y / h, (q.z - depth) / d, 1.0);
        o.position = u.viewProj * world;
        o.world = world.xyz;
        o.normal = c0 / w * n.x + c1 / h * n.y + c2 / d * n.z;
        o.lightPos = u.lightViewProj * world;
        o.uv = float2(q.x / w + 0.5, 0.5 - q.y / h);
        o.axisX = c0 / w; o.axisY = c1 / h; o.axisZ = c2 / d;
        o.centre = i.m[3].xyz - o.axisZ * depth;
        o.bevel = float4(inner, depth - r, r);
    }
    return o;
}

static bool loom3dPanelBevel(thread PO &in, constant U &u) {
    if (in.bevel.w <= 0.0) { return true; }
    float3 rel = in.world - in.centre;
    float3 local = float3(dot(rel, in.axisX), dot(rel, in.axisY), dot(rel, in.axisZ));
    float3 core = clamp(local, -in.bevel.xyz, in.bevel.xyz);
    float3 ln = local - core;
    float len = length(ln);
    float3 n = len > 1e-6 ? ln / len : float3(0.0, 0.0, 1.0);
    float3 normal = in.axisX * n.x + in.axisY * n.y + in.axisZ * n.z;
    in.normal = normal;
    float3 view = normalize(u.camPos.xyz - in.world);
    float own = n.z + dot(in.axisZ, view);
    float3 others[4] = { in.axisX, -in.axisX, in.axisY, -in.axisY };
    float reachOf[4] = { n.x, -n.x, n.y, -n.y };
    for (int k = 0; k < 4; k++) {
        if (reachOf[k] > 0.0005 && reachOf[k] + dot(others[k], view) > own + 0.008) { return false; }
    }
    return true;
}

static float4 loom3dPanelColor(PO in, bool front, constant U &u, depth2d<float> shadowMap, sampler ss, float4 t) {
    VO v;
    v.position = in.position; v.world = in.world; v.normal = front ? in.normal : -in.normal; v.color = in.color; v.lightPos = in.lightPos; v.params = in.params;
    float3 albedo = t.rgb / t.a * in.color.rgb;
    float3 col = loom3dShade(v, albedo, 1.0, u, shadowMap, ss);
    col = mix(albedo, col, saturate(in.shade));
    return float4(col * t.a, t.a);
}

fragment float4 loom3dPanelFragment(PO in [[stage_in]], bool front [[front_facing]], constant U &u [[buffer(0)]], depth2d<float> shadowMap [[texture(0)]], sampler ss [[sampler(0)]], texture2d<float> panel [[texture(1)]], sampler ls [[sampler(1)]]) {
    PO p = in;
    if (!loom3dPanelBevel(p, u)) { discard_fragment(); }
    float4 t = panel.sample(ls, p.uv);
    if (t.a < 0.004) { discard_fragment(); }
    return loom3dPanelColor(p, front, u, shadowMap, ss, t);
}

fragment GOut loom3dPanelFragmentG(PO in [[stage_in]], bool front [[front_facing]], constant U &u [[buffer(0)]], depth2d<float> shadowMap [[texture(0)]], sampler ss [[sampler(0)]], texture2d<float> panel [[texture(1)]], sampler ls [[sampler(1)]]) {
    PO p = in;
    if (!loom3dPanelBevel(p, u)) { discard_fragment(); }
    float4 t = panel.sample(ls, p.uv);
    if (t.a < 0.004) { discard_fragment(); }
    GOut o;
    o.color = loom3dPanelColor(p, front, u, shadowMap, ss, t);
    o.g = loom3dGBuffer(p.world, p.normal, p.params, u);
    return o;
}

static float4x4 loom3dSkinMatrix(ModelV v, uint first, uint count, const device float4x4 *bones) {
    uint last = count - 1u;
    return bones[first + min(uint(v.joints.x), last)] * v.weights.x
         + bones[first + min(uint(v.joints.y), last)] * v.weights.y
         + bones[first + min(uint(v.joints.z), last)] * v.weights.z
         + bones[first + min(uint(v.joints.w), last)] * v.weights.w;
}

static PO loom3dModelMake(ModelV v, Inst i, constant U &u, const device float4x4 *bones) {
    float3 lp = v.posU.xyz;
    float3 ln = v.normV.xyz;
    if (i.boneCount > 0u) {
        float4x4 s = loom3dSkinMatrix(v, i.boneOffset, i.boneCount, bones);
        lp = (s * float4(lp, 1.0)).xyz;
        ln = float3x3(s[0].xyz, s[1].xyz, s[2].xyz) * ln;
    }
    float4 w = i.m * float4(lp, 1.0);
    if (v.pad.x != 0u) {
        float2 off = float2(as_type<short2>(v.pad.x)) / 1024.0 * length(i.m[0].xyz);
        w.xyz += u.camRight.xyz * off.x + u.camUp.xyz * off.y;
    }
    float3 c0 = i.m[0].xyz, c1 = i.m[1].xyz, c2 = i.m[2].xyz;
    float3 s2 = max(float3(dot(c0, c0), dot(c1, c1), dot(c2, c2)), float3(1e-8));
    PO o;
    o.position = u.viewProj * w;
    o.world = w.xyz;
    o.normal = float3x3(c0, c1, c2) * (ln / s2);
    o.color = unpack_unorm4x8_to_float(i.color);
    o.lightPos = u.lightViewProj * w;
    if (v.pad.y != 0u) { o.color *= unpack_unorm4x8_to_float(~v.pad.y); }
    o.params = i.params;
    o.uv = float2(v.posU.w, 1.0 - v.normV.w);
    o.axisX = float3(0.0); o.axisY = float3(0.0); o.axisZ = float3(0.0); o.centre = float3(0.0); o.bevel = float4(0.0); o.shade = 1.0;
    return o;
}

vertex PO loom3dModelVertex(uint vid [[vertex_id]], uint iid [[instance_id]], const device ModelV *verts [[buffer(0)]], const device Inst *inst [[buffer(1)]], constant U &u [[buffer(2)]], const device float4x4 *bones [[buffer(3)]]) {
    return loom3dModelMake(verts[vid], inst[iid], u, bones);
}

vertex VOG loom3dModelVertexGlyph(uint vid [[vertex_id]], uint iid [[instance_id]], const device ModelV *verts [[buffer(0)]], const device Inst *inst [[buffer(1)]], constant U &u [[buffer(2)]], const device float4x4 *bones [[buffer(3)]]) {
    ModelV v = verts[vid];
    Inst i = inst[iid];
    PO p = loom3dModelMake(v, i, u, bones);
    VOG o;
    o.position = p.position; o.world = p.world; o.normal = p.normal; o.color = p.color; o.lightPos = p.lightPos; o.params = p.params; o.uv = p.uv;
    o.local = v.posU.xyz * loom3dInstanceScale(i);
    o.localNormal = v.normV.xyz;
    o.card = 0u;
    if (v.pad.x != 0u) {
        short2 corner = as_type<short2>(v.pad.x);
        o.local = float3(corner.x > 0 ? 1.0 : 0.0, corner.y > 0 ? 0.0 : 1.0, 0.0);
        o.card = loom3dHashCell(int2(as_type<int>(v.posU.x), as_type<int>(v.posU.z) ^ as_type<int>(v.posU.y))) | 1u;
    }
    return o;
}

struct ModelSurf { float4 glow; float4 mode; };

static float loom3dModelAlpha(float alpha, bool textured, float2 uv, constant ModelSurf &surf, texture2d<float> albedo, sampler ms) {
    alpha = textured ? alpha * albedo.sample(ms, uv).a : alpha;
    if (surf.mode.x > -0.5 && alpha < surf.mode.x) { discard_fragment(); }
    if (surf.mode.y > 0.0 && alpha >= 0.999) { discard_fragment(); }
    return surf.mode.y > 0.0 ? alpha : 1.0;
}

static float3 loom3dModelBase(float3 base, bool textured, float2 uv, constant ModelSurf &surf, texture2d<float> albedo, sampler ms) {
    if (!textured) { return base; }
    float4 t = albedo.sample(ms, uv);
    if (surf.mode.x < -0.5 && surf.mode.y <= 0.0) { return base * t.rgb; }
    return t.a > 0.0 ? base * t.rgb / t.a : float3(0.0);
}

static float3 loom3dModelGlow(float3 world, float2 uv, constant ModelSurf &surf, constant U &u, texture2d<float> glow, sampler gw) {
    float3 light = surf.glow.rgb;
    if (surf.mode.z > 0.0) { light *= glow.sample(gw, uv).rgb; }
    light *= 1.0 - loom3dFogFactor(world, u);
    if (u.weather.x > 0.0) { light *= 1.0 - u.weather.x * 0.4 * exp(-max(world.y, 0.0) * 1.2); }
    return light;
}

fragment float4 loom3dModelFragmentGlyph(VOG in [[stage_in]], bool front [[front_facing]], constant U &u [[buffer(0)]], depth2d<float> shadowMap [[texture(0)]], sampler ss [[sampler(0)]], texture2d<float> albedo [[texture(1)]], sampler ms [[sampler(1)]],
        const device GlyphMat *glyphs [[buffer(3)]], texture2d_array<float> atlas [[texture(2)]], sampler gs [[sampler(2)]],
        constant ModelSurf &surf [[buffer(4)]], texture2d<float> glow [[texture(4)]], sampler gw [[sampler(3)]]) {
    bool textured = (in.params & 16u) != 0u, glyph = (in.params & 3u) == 3u;
    if (glyph && surf.mode.y > 0.0) { discard_fragment(); }
    float alpha = glyph ? 1.0 : loom3dModelAlpha(in.color.a, textured, in.uv, surf, albedo, ms);
    float3 base = in.color.rgb;
    if (glyph) { if (textured) { base *= albedo.sample(ms, in.uv).rgb; } }
    else { base = loom3dModelBase(base, textured, in.uv, surf, albedo, ms); }
    float ink = 0.0;
    float3 stroke = base;
    GlyphMat g = glyphs[(in.params >> 8) & 127u];
    if (glyph) {
        if (g.countSparseInk.w > 3.5) { return float4(loom3dWater(in.world, base, g, u, atlas, gs, shadowMap, ss), 1.0); }
        if (in.card != 0u) {
            ink = loom3dCardInk(in.local.xy, in.card, g, atlas, gs);
            float grain = 1.0 + (float(in.card >> 24) / 255.0 - 0.5) * g.cellFillGrain.w;
            stroke = base * grain;
            base = loom3dWeathered(base * grain * mix(g.cellFillGrain.z, g.countSparseInk.z, ink), ink, in.normal, u);
        } else {
            float light = g.extra.z > 0.0 ? loom3dLightLevel(in.world, in.normal, u, shadowMap, ss) : 0.0;
            base = loom3dWeathered(loom3dGlyphAlbedo(base, in.local, in.localNormal, g, atlas, gs, ink, stroke, in.world, float((in.params >> 16) & 255u) / 8.0, light, u), ink, in.normal, u);
        }
        if (g.extra.x > 0.0 && ink < g.extra.x) { discard_fragment(); }
    }
    VO v = loom3dFromGlyph(in);
    v.normal = (front || (in.params & 32u) == 0u) ? in.normal : -in.normal;
    float3 lit = loom3dShade(v, base, 1.0, u, shadowMap, ss);
    if (glyph) { lit = loom3dInkFloor(loom3dWetSheen(lit, in.world, v.normal, u), stroke, ink, g, in.world, u); }
    else { lit += loom3dModelGlow(in.world, in.uv, surf, u, glow, gw); }
    return float4(saturate(lit) * alpha, alpha);
}

static float4 loom3dShadowCard(ModelV v, Inst i, constant U &u, float4 w) {
    if (v.pad.x == 0u) { return w; }
    float2 off = float2(as_type<short2>(v.pad.x)) / 1024.0 * length(i.m[0].xyz);
    float3 L = normalize(u.lightDir.xyz);
    float3 right = cross(float3(0.0, 1.0, 0.0), L);
    right = length(right) > 1e-3 ? normalize(right) : float3(1.0, 0.0, 0.0);
    float3 up = cross(L, right);
    return float4(w.xyz + right * off.x + up * off.y, w.w);
}

static float4 loom3dModelShadowPlace(ModelV v, Inst i, constant U &u, const device float4x4 *bones) {
    if ((i.params & 4u) == 0u) { return float4(0.0, 0.0, -2.0, 1.0); }
    float3 lp = v.posU.xyz;
    if (i.boneCount > 0u) {
        float4x4 s = loom3dSkinMatrix(v, i.boneOffset, i.boneCount, bones);
        lp = (s * float4(lp, 1.0)).xyz;
    }
    return u.lightViewProj * loom3dShadowCard(v, i, u, i.m * float4(lp, 1.0));
}

vertex float4 loom3dModelShadowVertex(uint vid [[vertex_id]], uint iid [[instance_id]], const device ModelV *verts [[buffer(0)]], const device Inst *inst [[buffer(1)]], constant U &u [[buffer(2)]], const device float4x4 *bones [[buffer(3)]]) {
    return loom3dModelShadowPlace(verts[vid], inst[iid], u, bones);
}

struct SCO { float4 position [[position]]; float2 uv; float alpha; uint params [[flat]]; };

vertex SCO loom3dModelShadowVertexCutout(uint vid [[vertex_id]], uint iid [[instance_id]], const device ModelV *verts [[buffer(0)]], const device Inst *inst [[buffer(1)]], constant U &u [[buffer(2)]], const device float4x4 *bones [[buffer(3)]]) {
    SCO o;
    o.position = loom3dModelShadowPlace(verts[vid], inst[iid], u, bones);
    o.uv = float2(verts[vid].posU.w, 1.0 - verts[vid].normV.w);
    o.alpha = unpack_unorm4x8_to_float(inst[iid].color).a * unpack_unorm4x8_to_float(~verts[vid].pad.y).a;
    o.params = inst[iid].params;
    return o;
}

fragment void loom3dModelShadowFragmentCutout(SCO in [[stage_in]], constant ModelSurf &surf [[buffer(4)]], texture2d<float> albedo [[texture(1)]], sampler ms [[sampler(1)]]) {
    loom3dModelAlpha(in.alpha, (in.params & 16u) != 0u, in.uv, surf, albedo, ms);
}

struct SGO { float4 position [[position]]; float3 local; float3 localNormal; uint params [[flat]]; uint card [[flat]]; };

vertex SGO loom3dShadowVertexGlyph(uint vid [[vertex_id]], uint iid [[instance_id]], const device V *verts [[buffer(0)]], const device Inst *inst [[buffer(1)]], constant U &u [[buffer(2)]]) {
    Inst i = inst[iid];
    SGO o;
    o.params = i.params; o.card = 0u; o.local = float3(0.0); o.localNormal = float3(0.0, 1.0, 0.0);
    if ((i.params & 4u) == 0u) { o.position = float4(0.0, 0.0, -2.0, 1.0); return o; }
    V v = verts[vid];
    o.position = u.lightViewProj * (i.m * float4(float3(v.p), 1.0));
    o.local = float3(v.p) * loom3dInstanceScale(i);
    o.localNormal = float3(v.n.xyz) / 127.0;
    return o;
}

vertex SGO loom3dModelShadowVertexGlyph(uint vid [[vertex_id]], uint iid [[instance_id]], const device ModelV *verts [[buffer(0)]], const device Inst *inst [[buffer(1)]], constant U &u [[buffer(2)]], const device float4x4 *bones [[buffer(3)]]) {
    Inst i = inst[iid];
    SGO o;
    o.params = i.params; o.card = 0u; o.local = float3(0.0); o.localNormal = float3(0.0, 1.0, 0.0);
    if ((i.params & 4u) == 0u) { o.position = float4(0.0, 0.0, -2.0, 1.0); return o; }
    ModelV v = verts[vid];
    float3 lp = v.posU.xyz;
    if (i.boneCount > 0u) {
        float4x4 s = loom3dSkinMatrix(v, i.boneOffset, i.boneCount, bones);
        lp = (s * float4(lp, 1.0)).xyz;
    }
    o.position = u.lightViewProj * loom3dShadowCard(v, i, u, i.m * float4(lp, 1.0));
    o.local = v.posU.xyz * loom3dInstanceScale(i);
    o.localNormal = v.normV.xyz;
    if (v.pad.x != 0u) {
        short2 corner = as_type<short2>(v.pad.x);
        o.local = float3(corner.x > 0 ? 1.0 : 0.0, corner.y > 0 ? 0.0 : 1.0, 0.0);
        o.card = loom3dHashCell(int2(as_type<int>(v.posU.x), as_type<int>(v.posU.z) ^ as_type<int>(v.posU.y))) | 1u;
    }
    return o;
}

fragment void loom3dShadowFragmentGlyph(SGO in [[stage_in]], const device GlyphMat *glyphs [[buffer(3)]], texture2d_array<float> atlas [[texture(2)]], sampler gs [[sampler(2)]]) {
    if ((in.params & 3u) != 3u) { return; }
    GlyphMat g = glyphs[(in.params >> 8) & 127u];
    if (g.extra.x <= 0.0) { return; }
    float ink = in.card != 0u ? loom3dCardInk(in.local.xy, in.card, g, atlas, gs) : loom3dGlyphInkAt(in.local, in.localNormal, g, atlas, gs);
    if (ink < g.extra.x) { discard_fragment(); }
}

static float3 loom3dRelief(float3 plain, float3 texel, float scale, float3 p1, float3 p2, float2 t1, float2 t2) {
    float3 up = normalize(plain);
    float side = dot(cross(p1, p2), up) < 0.0 ? -1.0 : 1.0;
    float3 right = cross(up, p1 * t2.x - p2 * t1.x) * side;
    float3 above = cross(up, p2 * t1.y - p1 * t2.y) * side;
    float longest = sqrt(max(dot(right, right), dot(above, above)));
    if (!(longest > 0.0)) { return up; }
    float3 n = texel * 2.0 - 1.0;
    return (right * n.x + above * n.y) * (scale / longest) + up * n.z;
}

template <bool cuts>
static float4 loom3dModelColor(PO in, bool front, constant U &u, depth2d<float> shadowMap, sampler ss, texture2d<float> albedo, sampler ms, constant ModelSurf &surf, texture2d<float> glow, sampler gw, texture2d<float> relief, texture2d<float> finish) {
    bool textured = (in.params & 16u) != 0u;
    float alpha = cuts ? loom3dModelAlpha(in.color.a, textured, in.uv, surf, albedo, ms) : 1.0;
    float3 base = loom3dModelBase(in.color.rgb, textured, in.uv, surf, albedo, ms);
    float3 normal = in.normal;
    if ((in.params & (1u << 24)) != 0u) {
        normal = loom3dRelief(normal, relief.sample(ms, in.uv).xyz, surf.mode.w, dfdx(in.world), dfdy(in.world), dfdx(in.uv), dfdy(in.uv));
    }
    float ao = 1.0;
    float2 gloss = loom3dGloss(in.params);
    if ((in.params & (1u << 25)) != 0u) {
        float3 t = finish.sample(ms, in.uv).rgb;
        ao = t.r;
        gloss *= t.gb;
    }
    VO v;
    v.position = in.position;
    v.world = in.world;
    v.normal = (front || (in.params & 32u) == 0u) ? normal : -normal;
    v.color = in.color;
    v.lightPos = in.lightPos;
    v.params = in.params;
    float3 lit = loom3dShade(v, base, ao, gloss, u, shadowMap, ss) + loom3dModelGlow(in.world, in.uv, surf, u, glow, gw);
    return float4(saturate(lit) * alpha, alpha);
}

fragment float4 loom3dModelFragment(PO in [[stage_in]], bool front [[front_facing]], constant U &u [[buffer(0)]], depth2d<float> shadowMap [[texture(0)]], sampler ss [[sampler(0)]], texture2d<float> albedo [[texture(1)]], sampler ms [[sampler(1)]],
        constant ModelSurf &surf [[buffer(4)]], texture2d<float> glow [[texture(4)]], sampler gw [[sampler(3)]],
        texture2d<float> relief [[texture(5)]], texture2d<float> finish [[texture(6)]]) {
    return loom3dModelColor<false>(in, front, u, shadowMap, ss, albedo, ms, surf, glow, gw, relief, finish);
}

fragment float4 loom3dModelFragmentCut(PO in [[stage_in]], bool front [[front_facing]], constant U &u [[buffer(0)]], depth2d<float> shadowMap [[texture(0)]], sampler ss [[sampler(0)]], texture2d<float> albedo [[texture(1)]], sampler ms [[sampler(1)]],
        constant ModelSurf &surf [[buffer(4)]], texture2d<float> glow [[texture(4)]], sampler gw [[sampler(3)]],
        texture2d<float> relief [[texture(5)]], texture2d<float> finish [[texture(6)]]) {
    return loom3dModelColor<true>(in, front, u, shadowMap, ss, albedo, ms, surf, glow, gw, relief, finish);
}

fragment GOut loom3dModelFragmentG(PO in [[stage_in]], bool front [[front_facing]], constant U &u [[buffer(0)]], depth2d<float> shadowMap [[texture(0)]], sampler ss [[sampler(0)]], texture2d<float> albedo [[texture(1)]], sampler ms [[sampler(1)]],
        constant ModelSurf &surf [[buffer(4)]], texture2d<float> glow [[texture(4)]], sampler gw [[sampler(3)]],
        texture2d<float> relief [[texture(5)]], texture2d<float> finish [[texture(6)]]) {
    GOut o;
    o.color = loom3dModelColor<false>(in, front, u, shadowMap, ss, albedo, ms, surf, glow, gw, relief, finish);
    o.g = loom3dGBuffer(in.world, in.normal, in.params, u);
    return o;
}
