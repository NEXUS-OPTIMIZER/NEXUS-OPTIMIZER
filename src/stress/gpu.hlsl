// Shaders of the graphics card tests. Compiled at run time by d3dcompiler_47.dll, which is part of Windows.
cbuffer Params : register(b0) { float time; uint burn; float2 size; uint seed; uint words; uint2 unused; }

// ───────── 3D test: a fractal, then a chain of calculations whose exact bits go to the second target ─────────
float4 vs(uint id : SV_VertexID) : SV_Position { return float4(id == 2 ? 3 : -1, id == 1 ? 3 : -1, 0, 1); }

float bulb(float3 p, out float trap) {
    float3 z = p;
    float dr = 1, r = 0;
    trap = 10;
    for (int i = 0; i < 6; i++) {
        r = max(length(z), 1e-6);
        if (r > 2) break;
        float a = acos(clamp(z.y / r, -1, 1)) * 8 + time * 0.35, b = atan2(z.z, z.x) * 8 + time * 0.2, p7 = pow(r, 7);
        dr = p7 * 8 * dr + 1;
        z = p7 * r * float3(sin(a) * cos(b), cos(a), sin(a) * sin(b)) + p;
        trap = min(trap, dot(z, z));
    }
    return 0.5 * log(r) * r / dr;
}

struct Pixel { float4 color : SV_Target0; uint2 bits : SV_Target1; };

Pixel ps(float4 pos : SV_Position) {
    float2 uv = (pos.xy * 2 - size) / size.y;
    float sn, cs;
    sincos(time * 0.25, sn, cs);
    float3 eye = float3(sn, 0.35, -cs) * 2.6, f = normalize(-eye), r = normalize(cross(float3(0, 1, 0), f)), u = cross(f, r);
    float3 dir = normalize(f * 1.7 + r * uv.x - u * uv.y);
    float t = 1.2, trap = 1, near = 1;
    bool hit = false;
    [loop] for (int i = 0; i < 72; i++) {
        float d = bulb(eye + dir * t, trap);
        near = min(near, d);
        if (d < 0.0012 * t) { hit = true; break; }
        t += d;
        if (t > 5) break;
    }
    float3 col = lerp(float3(0.02, 0.05, 0.14), float3(0.16, 0.04, 0.2), saturate(uv.x * 0.3 + 0.5)) + float3(0.25, 0.2, 0.7) * exp(-near * 14);
    if (hit) {
        float3 p = eye + dir * t;
        float x, e = 0.0015;
        float3 n = normalize(float3(bulb(p + float3(e, 0, 0), x) - bulb(p - float3(e, 0, 0), x), bulb(p + float3(0, e, 0), x) - bulb(p - float3(0, e, 0), x), bulb(p + float3(0, 0, e), x) - bulb(p - float3(0, 0, e), x)));
        float3 light = normalize(float3(0.6, 0.8, -0.5));
        float3 base = lerp(float3(0.1, 0.45, 1), float3(0.85, 0.3, 0.95), saturate(trap * 1.3));
        float rim = pow(1 - saturate(dot(n, -dir)), 3), shine = pow(saturate(dot(reflect(dir, n), light)), 40);
        col = base * (0.18 + 0.85 * saturate(dot(n, light))) * saturate(0.25 + trap * 1.4) + rim * float3(0.35, 0.5, 1) + shine;
    }
    // rotations keep the numbers at the same size and carry a wrong bit to the end
    float4 a = float4(uv, uv.yx + 1.5), b = a.wzyx * 0.7 + 0.3;
    [loop] for (uint k = 0; k < burn; k++) {
        float4 x = mad(a, 0.87758256, -b * 0.47942554);
        b = mad(b, 0.87758256, a * 0.47942554);
        a = x;
    }
    uint4 h = asuint(a) ^ asuint(b).yzwx;
    Pixel o;
    o.color = float4(sqrt(saturate(col)), 1);
    o.bits = h.xy ^ h.zw ^ asuint(col.xy) ^ asuint(col.zz);
    return o;
}

// ───────── comparing two pictures bit by bit ─────────
Texture2D<uint2> now : register(t0);
Texture2D<uint2> first : register(t1);
// [0] number of wrong places, [4] all bits that were wrong
RWByteAddressBuffer result : register(u0);
[numthreads(8, 8, 1)] void compare(uint3 id : SV_DispatchThreadID) {
    uint2 d = now[id.xy] ^ first[id.xy];
    if (any(d)) { result.InterlockedAdd(0, 1); result.InterlockedOr(4, d.x | d.y); }
}

// ───────── memory of the card: fill and read back ─────────
RWByteAddressBuffer mem : register(u1);
uint4 pattern(uint i) {
    uint4 n = uint4(i * 4, i * 4 + 1, i * 4 + 2, i * 4 + 3);
    if (burn == 0) return (n ^ (seed << 20)) * 2654435761u;
    if (burn == 1) return ~((n ^ (seed << 20)) * 2654435761u);
    if (burn == 2) return 0x55555555u;
    if (burn == 3) return 0xAAAAAAAAu;
    if (burn == 4) return 1u << ((n + seed) & 31);
    return ~(1u << ((n + seed) & 31));
}
uint place(uint3 g, uint i) { return (g.x * 256 + i); }
[numthreads(256, 1, 1)] void fill(uint3 g : SV_GroupID, uint i : SV_GroupIndex) { uint n = place(g, i); if (n < words / 4) mem.Store4(n * 16, pattern(n)); }
[numthreads(256, 1, 1)] void check(uint3 g : SV_GroupID, uint i : SV_GroupIndex) {
    uint n = place(g, i);
    if (n >= words / 4) return;
    uint4 d = mem.Load4(n * 16) ^ pattern(n);
    if (any(d)) { result.InterlockedAdd(0, 1); result.InterlockedOr(4, d.x | d.y | d.z | d.w); }
}

// ───────── benchmark: 48 operations per turn and thread ─────────
[numthreads(64, 1, 1)] void flops(uint3 id : SV_DispatchThreadID) {
    float4 a = float4(id.xyx, 1) * 1e-6 + time, b = a.yzwx + 0.1;
    [loop] for (uint k = 0; k < burn; k++) { a = mad(a, b, 0.31); b = mad(b, a, -0.17); a = mad(a, 0.5, b); b = mad(b, 0.5, a); a = mad(a, 0.25, 0.1); b = mad(b, 0.25, 0.2); }
    if (any(a + b == 12345.678)) result.InterlockedAdd(0, 1);
}
