struct Scene {
    float4x4 viewProj; float4 camera; float4 right; float4 up; float4 ambient; float4 sunDirection; float4 sun;
    float4 pointPlace[4]; float4 pointColor[4];
};
struct Gloss { float4x4 world; float4 color; float4 textureTransform; float4 emissiveTransform; float4 surface; float4 coat; float4 maps; uint4 bones; };
struct GlossOut { float4 position [[position]]; float3 world; float3 normal; float2 uv; float3 tint; };

static GlossOut glossOut(float3 p, float3 n, float2 uv, float3 tint, constant Gloss &g, constant Scene &s) {
    float3 c0 = g.world[0].xyz, c1 = g.world[1].xyz, c2 = g.world[2].xyz;
    float3 s2 = max(float3(dot(c0, c0), dot(c1, c1), dot(c2, c2)), float3(1e-12));
    GlossOut o;
    float4 w = g.world * float4(p, 1.0);
    o.position = s.viewProj * w;
    o.world = w.xyz;
    o.normal = float3x3(c0, c1, c2) * (n / s2);
    o.uv = uv;
    o.tint = tint;
    return o;
}

static float decode(float c) { return c <= 0.04045 ? c / 12.92 : pow((c + 0.055) / 1.055, 2.4); }
static float3 straight(float4 t) {
    float3 c = t.rgb / max(t.a, 1e-4);
    return float3(decode(c.r), decode(c.g), decode(c.b)) * t.a;
}
static float encode(float c) { return c <= 0.0031308 ? c * 12.92 : 1.055 * pow(c, 1.0 / 2.4) - 0.055; }

vertex GlossOut loom3dGlossModelVertex(uint vid [[vertex_id]], const device ModelV *vertices [[buffer(0)]], constant Gloss &g [[buffer(1)]], constant Scene &s [[buffer(2)]], const device float4x4 *bones [[buffer(3)]]) {
    ModelV v = vertices[vid];
    float3 p = v.posU.xyz, n = v.normV.xyz;
    if (g.bones.y > 0u) {
        float4x4 pose = loom3dSkinMatrix(v, g.bones.x, g.bones.y, bones);
        p = (pose * float4(p, 1.0)).xyz;
        n = float3x3(pose[0].xyz, pose[1].xyz, pose[2].xyz) * n;
    }
    return glossOut(p, n, float2(v.posU.w, v.normV.w), float3(1.0), g, s);
}

vertex GlossOut loom3dGlossMeshVertex(uint vid [[vertex_id]], const device V *vertices [[buffer(0)]], constant Gloss &g [[buffer(1)]], constant Scene &s [[buffer(2)]]) {
    V v = vertices[vid];
    float3 c = float3(v.c.rgb) / 255.0;
    return glossOut(float3(v.p), float3(v.n.xyz) / 127.0, float2(v.p[0] + 0.5, 0.5 - v.p[2]), float3(decode(c.r), decode(c.g), decode(c.b)), g, s);
}

struct Lobes { float3 diffuse; float3 specular; };

static void light(thread Lobes &lobes, float3 L, float3 power, float3 N, float3 V, float3 f0, float alpha, float2 coat) {
    float nl = dot(N, L);
    if (nl <= 0.0) { return; }
    float3 H = normalize(L + V);
    float nv = max(dot(N, V), 1e-4), nh = saturate(dot(N, H)), lh = saturate(dot(L, H));
    float a2 = alpha * alpha;
    float d = nh * nh * (a2 - 1.0) + 1.0;
    float D = a2 / (d * d);
    float visibility = 0.5 / (nl * sqrt(nv * nv * (1.0 - a2) + a2) + nv * sqrt(nl * nl * (1.0 - a2) + a2));
    float fresnel = pow(1.0 - lh, 5.0);
    float3 base = D * visibility * (f0 + (1.0 - f0) * fresnel);
    if (coat.x > 0.0) {
        float layer = (0.04 + 0.96 * fresnel) * coat.x;
        float c2 = coat.y * coat.y;
        float cd = nh * nh * (c2 - 1.0) + 1.0;
        base = base * (1.0 - layer) * (1.0 - layer) + layer * (c2 / (cd * cd)) * 0.25 / max(lh * lh, 1e-4);
    }
    lobes.diffuse += power * nl;
    lobes.specular += power * nl * base;
}

fragment float4 loom3dGlossFragment(GlossOut in [[stage_in]], bool front [[front_facing]], constant Gloss &g [[buffer(0)]], constant Scene &s [[buffer(1)]],
                                    texture2d<float> base [[texture(0)]], sampler baseSampler [[sampler(0)]],
                                    texture2d<float> glow [[texture(1)]], sampler glowSampler [[sampler(1)]],
                                    texture2d<float> relief [[texture(2)]], texture2d<float> finish [[texture(3)]], sampler ownSampler [[sampler(2)]]) {
    float3 albedo = g.color.rgb * in.tint;
    if (g.maps.x > 0.5) { albedo *= base.sample(baseSampler, in.uv * g.textureTransform.xy + g.textureTransform.zw).rgb; }
    float3 emission = float3(0.0);
    if (g.maps.y > 0.5) { emission = straight(glow.sample(glowSampler, in.uv * g.emissiveTransform.xy + g.emissiveTransform.zw)) * g.surface.z; }
    if (g.coat.z < 0.5) { return float4(albedo + emission, 1.0); }
    float metal = g.surface.x, rough = g.surface.y, open = 1.0;
    float2 own = float2(in.uv.x, 1.0 - in.uv.y);
    if (g.coat.w > 0.5) {
        float3 t = finish.sample(ownSampler, own).rgb;
        open = t.r;
        rough *= t.g;
        metal *= t.b;
    }
    rough = max(rough, 0.089);
    float2 coat = float2(g.coat.x, max(g.coat.y, 0.089) * max(g.coat.y, 0.089));
    float3 bent = in.normal;
    if (g.maps.z > 0.5) { bent = loom3dRelief(bent, relief.sample(ownSampler, own).xyz, g.maps.w, dfdx(in.world), dfdy(in.world), dfdx(own), dfdy(own)); }
    float3 N = normalize(bent) * (front ? 1.0 : -1.0);
    float3 V = normalize(s.camera.xyz - in.world);
    float3 f0 = mix(float3(0.04), albedo, metal);
    Lobes lobes = {float3(0.0), float3(0.0)};
    light(lobes, s.sunDirection.xyz, s.sun.rgb, N, V, f0, rough * rough, coat);
    for (int i = 0; i < int(s.ambient.w); i++) {
        float3 to = s.pointPlace[i].xyz - in.world;
        float square = max(dot(to, to), 1e-4), range = s.pointPlace[i].w;
        float window = saturate(1.0 - square * square / (range * range * range * range));
        light(lobes, to / sqrt(square), s.pointColor[i].rgb * (window * window / square), N, V, f0, rough * rough, coat);
    }
    float3 matte = albedo * (1.0 - metal);
    float3 color = matte * lobes.diffuse + lobes.specular + albedo * s.ambient.rgb * open + emission;
    if (g.surface.w > 0.0) {
        float r2 = rough * rough;
        color += g.surface.w * open * matte * (1.0 - 0.2772 * r2 + 0.3631 * r2 * matte) * (1.0 - (1.0 - 1.1 * r2) * pow(1.0 - saturate(dot(N, V)), 5.0));
    }
    return float4(color, 1.0);
}

struct Particle { float4 place; float4 motion; float4 color; float4 extra; };
struct EmitterOut { float4 position [[position]]; float2 uv; float2 nextUV; float blend [[flat]]; float4 color; };

static float2 cell(float index, float2 corner, float2 sheet) {
    float row = floor(index / sheet.x);
    return (corner + float2(index - row * sheet.x, row)) / sheet;
}

vertex EmitterOut loom3dEmitterVertex(uint vid [[vertex_id]], uint iid [[instance_id]], const device Particle *particles [[buffer(0)]], constant float4 &facing [[buffer(1)]], constant Scene &s [[buffer(2)]]) {
    Particle p = particles[iid];
    float2 corner = loom3dCorner(vid) * 2.0 - 1.0;
    float3 across = s.right.xyz, along = s.up.xyz, tail = float3(0.0);
    float2 q = corner;
    if (dot(p.motion.xyz, p.motion.xyz) > 1e-12) {
        float3 back = cross(s.right.xyz, s.up.xyz);
        float3 axis = facing.w > 0.5 ? facing.xyz : p.motion.xyz;
        float3 side = cross(back, axis);
        float length2 = dot(side, side);
        across = length2 > 1e-6 * dot(axis, axis) ? side / sqrt(length2) : -s.right.xyz;
        along = cross(across, back);
        tail = corner.y > 0.0 ? (facing.w > 0.5 ? facing.xyz * length(p.motion.xyz) : p.motion.xyz) : float3(0.0);
    } else {
        if (facing.w > 0.5) {
            float3 n = facing.xyz, reference = abs(n.z) < 0.999 ? float3(0.0, 0.0, -1.0) : float3(-1.0, 0.0, 0.0);
            along = normalize(reference - n * dot(reference, n));
            across = cross(along, n);
        }
        float c = cos(p.motion.w), k = sin(p.motion.w);
        q = float2(corner.x * c - corner.y * k, corner.x * k + corner.y * c);
    }
    float3 world = p.place.xyz + (across * q.x + along * q.y) * p.place.w + tail;
    EmitterOut o;
    o.position = p.place.w > 0.0 ? s.viewProj * float4(world, 1.0) : float4(0.0, 0.0, -2.0, 1.0);
    float2 place = float2(corner.x * 0.5 + 0.5, 0.5 - corner.y * 0.5), sheet = p.extra.yz;
    float index = floor(p.extra.x), next = index + 1.0;
    o.uv = cell(index, place, sheet);
    o.nextUV = cell(next < sheet.x * sheet.y ? next : 0.0, place, sheet);
    o.blend = p.extra.x - index;
    o.color = p.color;
    return o;
}

static float4 emitted(EmitterOut in, texture2d<float> image, sampler samples) {
    float4 t = image.sample(samples, in.uv);
    if (in.blend > 0.0) { t = mix(t, image.sample(samples, in.nextUV), in.blend); }
    if (t.a <= 0.0 || in.color.a <= 0.0) { discard_fragment(); }
    float3 c = t.rgb / max(t.a, 1e-4);
    float a = t.a * in.color.a;
    return float4(float3(decode(c.r), decode(c.g), decode(c.b)) * in.color.rgb, a);
}

fragment float4 loom3dEmitterFragment(EmitterOut in [[stage_in]], texture2d<float> image [[texture(0)]], sampler samples [[sampler(0)]]) {
    float4 c = emitted(in, image, samples);
    return float4(c.rgb * c.a, c.a);
}

fragment float4 loom3dEmitterFragmentEncoded(EmitterOut in [[stage_in]], texture2d<float> image [[texture(0)]], sampler samples [[sampler(0)]]) {
    float4 c = emitted(in, image, samples);
    c.rgb = max(c.rgb, 0.0);
    return float4(float3(encode(c.r), encode(c.g), encode(c.b)) * c.a, c.a);
}
