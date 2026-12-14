// 191ecaed66eea3b1, compute: CS_ShadowRenderTiledCascades_9945271c_Wrapped. One group per tile of 16 x 16
// pixels in the title's tile list: the tile's word (table 0 +0x780, a typed buffer, at the index table 1
// +0x20 gives for the list plus the group) holds its x and y in tiles and 16 bits of flags. For each pixel
// inside the target (table 1 +0x80, dwords 0x44 and 0x48: width and height) the program reads the
// G-buffer and the depth (table 0 +0x680, +0x3c0, +0x560, +0x540, +0x320, +0x440), rebuilds the position
// and a normal, picks a shadow cascade, takes three compares against its shadow map (+0x360) and a march
// of depth samples, and writes two targets (table 0 +0x7e0: one value in all four channels, its square
// root; +0x7c0: four values). A tile with a pixel whose result is the mark -1 (0x7d94) gets bit 14 of
// its flag word set.
//
// Structured -O3 port of the flat shader. Rounding can differ in the filter taps.
// - Material-flag 27-way cascade (0x03e0..0x05ec) collapsed into static const MAT_FLAGS[32].
// - Flat `if (live)` / `j_*` / `ex` register machine replaced with structured nested control flow and
//   locally-scoped typed variables.
// - Duplicated shadow bodies (0x1084..0x46ec for (mat_flags & 0x490) == 0 with front-facing cull vs
//   0x4708..0x7d74 for (mat_flags & 0x490) != 0) unified into a single path; both console-wave exchanges
//   (0x3f88 and 0x7610) remain isolated in wave_flags[0..3] vs wave_flags[4..7] across one top-level
//   threadgroup-uniform GroupMemoryBarrierWithGroupSync().
// - 12-tap PCSS blocker search + penumbra rings (0x1d80..0x2558) re-rolled with [loop].
// - Contact-shadow depth march (0x3100..0x4688: Mode 0 12-step and Mode 1 4-step + wave exchange + 8-step)
//   unified into two [loop] marches (steps 0..3 pre-barrier, steps 4..11 post-barrier).
// - Interface: user data b0 space0 (8 dwords), t252/t253 space1, immediate samplers s0..s4 space0,
//   [numthreads(256, 1, 1)], no [WaveSize].
// jstBRA (larpcity/larp #5603, 9e7b1c3c48) and ly05010419 (VODKA #939). The tile list is R32_UINT, so
// its word is read as uint and bit 14 is set with InterlockedOr (the typed-UAV fix of v0.2.2), and the
// console-wave exchange marks are atomic ORs.

#include "view_heap_layout.hlsli"

cbuffer UserData : register(b0, space0) { uint4 ud[2]; };   // ud[1].x table 0, .y table 1, .w Other(260)

// The lists of host view slots the tables are read through, and the bytes (0, 4, 8, 12) the raw view at
// each slot begins before the console's view.
ByteAddressBuffer table_lists : register(t252, space1);
ByteAddressBuffer view_shifts : register(t253, space1);

// The immediate samplers, numbered as the translation numbers them.
SamplerState samp_0 : register(s0, space0);               // 0x0, 0x00c00000, 0x18500000, 0 (table 0 +0x2c0)
SamplerState samp_1 : register(s1, space0);               // 0x92, 0x00c00000, 0x14500000, 0
SamplerState samp_2 : register(s2, space0);               // 0x92, 0x00c00000, 0x14000000, 0
SamplerComparisonState samp_3 : register(s3, space0);     // 0x3092, 0x00c00000, 0x18500000, 0 (the compares)
SamplerState samp_4 : register(s4, space0);               // 0x1b6, 0x00c00000, 0x14000000, 0

static const uint TITLE_SLOTS_END = TITLE_LIMIT;
static const uint MAX_BYTE = 2147483584u;
static const uint MAX_INDEX = 134217727u;

// Element strides of the views read by index.
static const uint STRIDE_0_260 = 48u, STRIDE_0_60 = 32u, STRIDE_0_1e0 = 32u, STRIDE_0_220 = 4u, STRIDE_1_e0 = 16u;

// Console-wave exchange flags: [0..3] for Path A ((mat_flags & 0x490) == 0), [4..7] for Path B.
groupshared uint wave_flags[8];

// ---------------------------------------------------------------------------------------------------
// Lookup tables.

// 27-way material-flag decode (0x03e0..0x05ec) indexed by mat_id = uint(gbuf3c0.w * 255) & 31.
static const uint MAT_FLAGS[32] = {
    0x0u,     0x1u,     0x4u,     0x2u,     0x40u,    0x10u,    0x80u,    0x8u,
    0x1000u,  0x200u,   0x4000u,  0x8000u,  0x18000u, 0x5u,     0x8001u,  0x18001u,
    0x3u,     0x1001u,  0xcu,     0x2cu,    0xau,     0x422u,   0x622u,   0x240u,
    0x8040u,  0x8200u,  0x21000u, 0x21010u, 0x40000u, 0x2020u,  0x0u,     0x0u,
};

// 12-tap PCSS blocker search spiral (0x1db8..0x2348): (cos, sin, radius, blocker_weight).
static const float4 PCSS_TAPS[12] = {
    float4(-0.965925813f,  0.258819073f, 0.0441941731f,  0.955805838f), // 0x3f74afb1
    float4( 0.707106888f, -0.707106650f, 0.0950907245f,  0.904909253f), // 0x3f67a822
    float4(-0.258819163f,  0.965925813f, 0.1575180000f,  0.842481971f), // 0x3f57ace6
    float4(-0.258819431f, -0.965925694f, 0.2296396640f,  0.770360351f), // 0x3f453656
    float4( 0.707106769f,  0.707106829f, 0.3102931380f,  0.689706862f), // 0x3f3090a1
    float4(-0.965925694f, -0.258819491f, 0.3986558910f,  0.601344109f), // 0x3f19f1b0
    float4( 0.965926290f, -0.258817255f, 0.4941058750f,  0.505894125f), // 0x3f018247
    float4(-0.707107067f,  0.707106531f, 0.5961512920f,  0.403848708f), // 0x3ecec542
    float4( 0.258819818f, -0.965925634f, 0.7043905850f,  0.295609415f), // 0x3e975a1e
    float4( 0.258816000f,  0.965926647f, 0.8184875850f,  0.181512415f), // 0x3e39de64
    float4(-0.707105637f, -0.707107961f, 0.9381555910f,  0.061844409f), // 0x3d7d5090
    float4( 0.965925753f,  0.258819222f, 1.0631464700f, -0.063146472f), // 0xbd8152f0
};

// 12-tap PCSS penumbra annulus bounds (0x23a8..0x252c): (-ring_lo, ring_hi).
static const float2 PCSS_RINGS[12] = {
    float2(-0.00097656250f, 0.00195312488f),
    float2(-0.00195312488f, 0.00904224627f),
    float2(-0.00904224627f, 0.02481191980f),
    float2(-0.02481191980f, 0.05273437500f),
    float2(-0.05273437500f, 0.09628183390f),
    float2(-0.09628183390f, 0.15892651700f),
    float2(-0.15892651700f, 0.24414061000f),
    float2(-0.24414061000f, 0.35539636000f),
    float2(-0.35539636000f, 0.49616611000f),
    float2(-0.49616611000f, 0.66992193500f),
    float2(-0.66992193500f, 0.88013589400f),
    float2(-0.88013589400f, 1.13028038000f),
};

// ---------------------------------------------------------------------------------------------------
// View access helpers.

uint table_base(uint t) { return t == 0u ? ud[1].x : ud[1].y; }
uint list_word(uint t, uint b) { return table_lists.Load(((table_base(t) + b) >> 5u) << 2u); }
uint view_shift(uint e) { return view_shifts.Load(min(e, 2097151u) << 2u); }

ByteAddressBuffer heap_bab(uint i) { ByteAddressBuffer r = ResourceDescriptorHeap[i]; return r; }
Buffer<uint> heap_buffer(uint i) { Buffer<uint> r = ResourceDescriptorHeap[i]; return r; }
RWBuffer<uint> heap_rwbuffer(uint i) { RWBuffer<uint> r = ResourceDescriptorHeap[i]; return r; }
Texture2D<float4> heap_texture(uint i) { Texture2D<float4> r = ResourceDescriptorHeap[i]; return r; }
Texture2DArray<float4> heap_texture_array(uint i) { Texture2DArray<float4> r = ResourceDescriptorHeap[i]; return r; }
RWTexture2D<float4> heap_rwtexture(uint i) { RWTexture2D<float4> r = ResourceDescriptorHeap[i]; return r; }

uint2 cbv_at(uint e, uint off)
{
    bool placed = (e >> 31u) != 0u;
    return uint2(min(placed ? HEAP_VIEW_SLOT : e, NULL_SLOT), (placed ? min((e << 4u) + off, MAX_BYTE) : off) >> 2u);
}

uint2 cbv_at_index(uint e, uint off)
{
    bool placed = (e >> 31u) != 0u;
    return uint2(min(placed ? HEAP_VIEW_SLOT : e, NULL_SLOT), min((placed ? (e << 4u) : 0u) + (off & 0xfffffffcu), MAX_BYTE) >> 2u);
}

uint2 raw_const(uint e, uint sh, uint off) { return uint2(min(e, NULL_SLOT), (off + sh) >> 2u); }

uint2 raw_at(uint e, uint sh, uint off)
{
    uint x = off + sh;
    return uint2(min(e, NULL_SLOT), min(x < sh ? off : x, MAX_BYTE) >> 2u);
}

uint view_dword(uint2 w, uint k) { return heap_bab(w.x).Load((w.y + k) << 2u); }
float view_float(uint2 w, uint k) { return asfloat(view_dword(w, k)); }

uint typed_x(uint e, uint i) { return heap_buffer(min(e, NULL_SLOT)).Load(min(i, MAX_INDEX)); }
// The tile list is R32_UINT; its coordinates and flags are packed bits.
uint typed_rw_x(uint e, uint i) { return heap_rwbuffer(min(e, NULL_SLOT))[min(i, MAX_INDEX)]; }
void mark_tile(uint e, uint i) { InterlockedOr(heap_rwbuffer(min(e, NULL_SLOT))[min(i, MAX_INDEX)], 0x4000u); }

Texture2D<float4> tex(uint e) { return heap_texture(min(e, NULL_SLOT)); }
Texture2DArray<float4> tex_array(uint e) { return heap_texture_array(min(e, NULL_SLOT)); }
RWTexture2D<float4> rwtex(uint e) { return heap_rwtexture(min(e, NULL_SLOT)); }
Texture2D<float4> heap_tex(uint x) { return heap_texture(min(x >> 5u, TITLE_SLOTS_END)); }

// ---------------------------------------------------------------------------------------------------
// Arithmetic helpers from the flat shader.

float fadd(float a, float b) { precise float r = a + b; return r; }
float fsub(float a, float b) { precise float r = a - b; return r; }
float fmul(float a, float b) { precise float r = a * b; return r; }
float fneg(float a) { precise float r = -0.0f - a; return r; }
float fmad(float a, float b, float c) { precise float r = mad(a, b, c); return r; }
float mul_legacy(float a, float b) { precise float p = a * b; return (a == 0.0f || b == 0.0f) ? 0.0f : p; }

float vmax(float a, float b)
{
    precise float r = max(a, b);
    uint ia = asuint(a), ib = asuint(b);
    return ((ia | ib) & 0x7fffffffu) == 0u ? asfloat(ia & ib) : r;
}

float vmin(float a, float b)
{
    precise float r = min(a, b);
    uint ia = asuint(a), ib = asuint(b);
    return ((ia | ib) & 0x7fffffffu) == 0u ? asfloat(ia | ib) : r;
}

float pmax(float a, float b) { precise float r = max(a, b); return r; }
float pmin(float a, float b) { precise float r = min(a, b); return r; }
float max_zero(float x) { precise float r = x > 0.0f ? x : 0.0f; return r; }
bool is_nan(float x) { return (asuint(x) & 0x7fffffffu) > 0x7f800000u; }

float med3_f32(float a, float b, float c)
{
    precise float lo = min(a, b);
    precise float hi = max(a, b);
    precise float median = max(lo, min(hi, c));
    precise float least = min(lo, c);
    return (is_nan(a) || is_nan(b) || is_nan(c)) ? least : median;
}

float rcp_(float a) { precise float r = 1.0f / a; return r; }
float rsq_(float a) { precise float r = rsqrt(a); return r; }
float sqrt_(float a) { precise float r = sqrt(a); return r; }
float exp2_(float a) { precise float r = exp2(a); return r; }
float log2_(float a) { precise float r = log2(a); return r; }
float trunc_(float a) { precise float r = trunc(a); return r; }
float fract_(float a) { precise float r = frac(a); return r >= 1.0f ? asfloat(0x3f7fffffu) : r; }

float sin_turns(float x)
{
    precise float part = (x == 0.0f) ? x : x - round(x);
    precise float r = sin(part * 6.28318548f);
    return abs(part) == 0.5f ? 0.0f : r;
}

float cos_turns(float x)
{
    precise float part = (x == 0.0f) ? x : x - round(x);
    precise float r = cos(part * 6.28318548f);
    return abs(part) == 0.25f ? 0.0f : r;
}

uint bfe_u32(uint a, uint off, uint w)
{
    uint m = w >= 32u ? 0xffffffffu : ((1u << (w & 31u)) - 1u);
    return (a >> (off & 31u)) & m;
}

int med3_i32_(int a, int b, int c) { int lo = min(a, b), hi = max(a, b); return max(lo, min(hi, c)); }
uint med3_i32(uint a, uint b, uint c) { return uint(med3_i32_(int(a), int(b), int(c))); }

// ---------------------------------------------------------------------------------------------------
// Shared shader helpers.

// Octahedral 12-bit normal decode (0x02c0..0x03dc and 0x0a64..0x0b24).
float3 decode_oct_normal(float3 rgb)
{
    uint b0 = uint(fmul(255.0f, rgb.x));
    uint b1 = uint(fmul(255.0f, rgb.y));
    uint b2 = uint(fmul(255.0f, rgb.z));
    uint lo = (b1 << 8u) | b0;
    uint hi = (b2 << 16u) | lo;
    float ox = fmad(0.000488400517f, float(lo & 0xfffu), -1.0f);
    float oy = fmad(0.000488400517f, float(bfe_u32(hi, 12u, 12u)), -1.0f);
    float oz = fsub(fsub(1.0f, abs(ox)), abs(oy));
    float fold = saturate(pmax(fneg(oz), fneg(oz)));
    float ny = fadd((0.0f <= oy) ? fneg(fold) : fold, oy);
    float nx = fadd((0.0f <= ox) ? fneg(fold) : fold, ox);
    float len2 = fmad(oz, oz, fmad(nx, nx, mul_legacy(ny, ny)));
    float inv_len = rsq_(len2);
    return float3(mul_legacy(nx, inv_len), mul_legacy(ny, inv_len), mul_legacy(inv_len, oz));
}

// High-nibble normalized unpack (0x0954..0x096c and 0x09a4..0x09bc).
float decode_hi_nibble_norm(float x)
{
    uint q = bfe_u32(uint(fmul(255.0f, x)), 4u, 4u);
    return fmul(0.0666666701f, float(q & 0xffu));
}

// Normalize a 3-vector using the console's exact y^2 + x^2 + z^2 order.
float3 normalize_yxz(float x, float y, float z)
{
    float len2 = fmad(z, z, fmad(x, x, mul_legacy(y, y)));
    float inv = rsq_(len2);
    return float3(mul_legacy(inv, x), mul_legacy(inv, y), mul_legacy(inv, z));
}

// Cascade Z-edge metric adjustment (0x1474..0x1490, 0x1544..0x1560, 0x1598..0x15b4, 0x15ec..0x1608).
float cascade_z_edge(float z, float xy_max, bool use_z)
{
    if (!use_z)
        return xy_max;
    float e = fmul(5.00000048f, max_zero(fadd(-0.4f, abs(fadd(-0.5f, z)))));
    return vmax(e, xy_max);
}

// Single contact-shadow step occlusion test (shared across steps 0..3 and 4..11 in both modes).
float eval_contact_step(
    float samp,
    float ray_z,
    float cur_step_t,
    float thick_scale,
    float s55_zbias,
    float neg_opacity,
    float pos_opacity,
    float neg_rel_bias,
    float pos_rel_bias,
    bool is_tail,
    bool allow_pos_tail,
    bool use_rel_test)
{
    bool is_neg = (0.0f > samp);
    float depth_abs = asfloat(0x7fffffffu & asuint(samp));
    float opacity;
    if (!is_tail)
    {
        opacity = is_neg ? neg_opacity : pos_opacity;
    }
    else
    {
        opacity = is_neg ? neg_opacity : mul_legacy(allow_pos_tail ? 1.0f : 0.0f, pos_opacity);
    }

    if (use_rel_test)
    {
        float k_one = fadd(s55_zbias, 1.0f);
        float rel_bias = is_neg ? neg_rel_bias : pos_rel_bias;
        float d_samp = fsub(k_one, depth_abs);
        float d_ray = fsub(k_one, ray_z);
        float thresh = mul_legacy(rel_bias, d_samp);
        if (d_ray < thresh)
        {
            float s_wt = (depth_abs < ray_z) ? 0.0f : -1.0f;
            return fmad(opacity, s_wt, 1.0f);
        }
        return 1.0f;
    }
    else
    {
        float ray_mid = fmad(thick_scale, cur_step_t, ray_z);
        float half_w = mul_legacy(thick_scale, cur_step_t);
        float diff = fsub(ray_mid, depth_abs);
        return (abs(diff) < half_w) ? fsub(1.0f, opacity) : 1.0f;
    }
}

[numthreads(256, 1, 1)]
void main(uint3 group_id : SV_GroupID, uint gi : SV_GroupIndex)
{
    // List words of the views (table, descriptor byte offset), each read once.
    uint e_0_60  = list_word(0u, 0x60u);
    uint e_0_a0  = list_word(0u, 0xa0u);
    uint e_0_120 = list_word(0u, 0x120u);
    uint e_0_140 = list_word(0u, 0x140u);
    uint e_0_1e0 = list_word(0u, 0x1e0u);
    uint e_0_220 = list_word(0u, 0x220u);
    uint e_0_260 = list_word(0u, 0x260u);
    uint e_0_2c0 = list_word(0u, 0x2c0u);
    uint e_0_320 = list_word(0u, 0x320u);
    uint e_0_340 = list_word(0u, 0x340u);
    uint e_0_360 = list_word(0u, 0x360u);
    uint e_0_380 = list_word(0u, 0x380u);
    uint e_0_3c0 = list_word(0u, 0x3c0u);
    uint e_0_3e0 = list_word(0u, 0x3e0u);
    uint e_0_420 = list_word(0u, 0x420u);
    uint e_0_440 = list_word(0u, 0x440u);
    uint e_0_480 = list_word(0u, 0x480u);
    uint e_0_4a0 = list_word(0u, 0x4a0u);
    uint e_0_4c0 = list_word(0u, 0x4c0u);
    uint e_0_4e0 = list_word(0u, 0x4e0u);
    uint e_0_520 = list_word(0u, 0x520u);
    uint e_0_540 = list_word(0u, 0x540u);
    uint e_0_560 = list_word(0u, 0x560u);
    uint e_0_5e0 = list_word(0u, 0x5e0u);
    uint e_0_680 = list_word(0u, 0x680u);
    uint e_0_6a0 = list_word(0u, 0x6a0u);
    uint e_0_6e0 = list_word(0u, 0x6e0u);
    uint e_0_720 = list_word(0u, 0x720u);
    uint e_0_740 = list_word(0u, 0x740u);
    uint e_0_760 = list_word(0u, 0x760u);
    uint e_0_780 = list_word(0u, 0x780u);
    uint e_0_7c0 = list_word(0u, 0x7c0u);
    uint e_0_7e0 = list_word(0u, 0x7e0u);
    uint e_0_840 = list_word(0u, 0x840u);
    uint e_0_860 = list_word(0u, 0x860u);
    uint e_0_880 = list_word(0u, 0x880u);
    uint e_0_8a0 = list_word(0u, 0x8a0u);
    uint e_1_0   = list_word(1u, 0x0u);
    uint e_1_20  = list_word(1u, 0x20u);
    uint e_1_80  = list_word(1u, 0x80u);
    uint e_1_c0  = list_word(1u, 0xc0u);
    uint e_1_e0  = list_word(1u, 0xe0u);
    uint e_1_100 = list_word(1u, 0x100u);
    uint e_1_120 = list_word(1u, 0x120u);

    uint sh_0_60  = view_shift(e_0_60);
    uint sh_0_120 = view_shift(e_0_120);
    uint sh_0_140 = view_shift(e_0_140);
    uint sh_0_1e0 = view_shift(e_0_1e0);
    uint sh_0_220 = view_shift(e_0_220);
    uint sh_0_260 = view_shift(e_0_260);
    uint sh_1_0   = view_shift(e_1_0);
    uint sh_1_20  = view_shift(e_1_20);
    uint sh_1_80  = view_shift(e_1_80);

    // Light direction (table 1 +0x0 bytes 272..287) and cascade filter params (table 1 +0xe0 bytes 80..111).
    uint2 w_c_1_0_272 = raw_const(e_1_0, sh_1_0, 272u);
    float3 light_dir = float3(
        view_float(w_c_1_0_272, 0u),
        view_float(w_c_1_0_272, 1u),
        view_float(w_c_1_0_272, 2u));

    uint2 w_c_1_e0_80 = cbv_at(e_1_e0, 80u);
    float c_1_e0_80_0 = view_float(w_c_1_e0_80, 0u);
    float c_1_e0_80_1 = view_float(w_c_1_e0_80, 1u);
    float c_1_e0_80_2 = view_float(w_c_1_e0_80, 2u);
    float c_1_e0_80_4 = view_float(w_c_1_e0_80, 4u);
    float c_1_e0_80_5 = view_float(w_c_1_e0_80, 5u);
    float c_1_e0_80_6 = view_float(w_c_1_e0_80, 6u);
    float c_1_e0_80_7 = view_float(w_c_1_e0_80, 7u);

    // ---- 0x00-0x110: Tile metadata ----
    uint tile_x, tile_y, tile_flags;
    {
        uint group = group_id.x + ud[1].w;
        uint k = (view_dword(cbv_at(e_1_c0, 0u), 0u) & 31u) << 3u;
        uint tile = typed_rw_x(e_0_780, view_dword(raw_const(e_1_20, sh_1_20, k), 0u) + group);
        tile_x = (tile & 0xffu) << 4u;
        tile_y = ((tile >> 8u) & 0xffu) << 4u;
        tile_flags = tile >> 16u;
    }

    // Clear console-wave exchange flags for both paths before Barrier 1.
    if (gi < 8u)
        wave_flags[gi] = 0u;
    GroupMemoryBarrierWithGroupSync();

    // Target dimensions and pixel coordinates (0x00fc..0x013c).
    uint2 w_target = raw_const(e_1_80, sh_1_80, 68u);
    float target_w = view_float(w_target, 0u);
    float target_h = view_float(w_target, 1u);
    float inv_w    = view_float(w_target, 2u);
    float inv_h    = view_float(w_target, 3u);

    uint px = tile_x + (gi & 15u);
    uint py = tile_y + (gi >> 4u);
    bool in_bounds = (target_w > float(px)) && (target_h > float(py));

    // Minimal cross-barrier state (only active contact-shadow lanes carry march state across Barrier 2).
    // post_flags bits: 0 = enter_shadow, 1 = do_contact, 2 = cs_use_rel_test, 3 = out_mark_pcss,
    //                  4 = cs_mode1, 5 = cs_allow_pos_tail, 6..8 = cs_wave_slot (0..7).
    float  out_v8 = 0.0f;
    float3 out_rgb = float3(0.0f, 0.0f, 0.0f);
    uint   post_flags = 0u;

    // Contact-shadow continuation state across Barrier 2 (steps 4..11).
    float cs_acc = 1.0f;
    float cs_pos_u = 0.0f, cs_pos_v = 0.0f, cs_pos_z = 0.0f;
    float cs_step_u = 0.0f, cs_step_v = 0.0f, cs_step_z = 0.0f, cs_step_t = 0.0f;
    float cs_scale = 0.0f, cs_jitter = 0.0f, cs_thick_scale = 0.0f;
    float cs_neg_op = 0.0f, cs_pos_op = 0.0f, cs_neg_bias = 0.0f, cs_pos_bias = 0.0f;
    float cs_depth_v2 = 0.0f, cs_v10_fade = 0.0f, cs_v11_fade = 0.0f;

    if (in_bounds)
    {
        bool enter_shadow = false;
        // ---- G-buffer loads & ray/normal reconstruction (0x0158..0x03dc) ----
        float px_f = float(int(px));
        float py_f = float(int(py));
        uint  px_u = uint(px_f);
        uint  py_u = uint(py_f);
        float uv_x = mul_legacy(inv_w, fadd(0.5f, px_f));
        float uv_y = mul_legacy(inv_h, fadd(0.5f, py_f));
        float ndc_x = fmad(uv_x, 2.0f, -1.0f);
        float ndc_y = fmad(uv_y, -2.0f, 1.0f);

        bool tile_no_ao = ((tile_flags & 0x2004u) == 0u);
        bool tile_no_cloud = ((tile_flags & 0x8u) == 0u);

        uint2 w_e0_32 = cbv_at(e_1_e0, 32u);
        float s68 = view_float(w_e0_32, 0u);
        float s69 = view_float(w_e0_32, 1u);
        float s70 = view_float(w_e0_32, 2u);
        float s71 = view_float(w_e0_32, 3u);

        uint2 w_120_32 = cbv_at(e_1_120, 32u);
        float s0_cam = view_float(w_120_32, 0u);
        float s1_cam = view_float(w_120_32, 1u);
        float s2_cam = view_float(w_120_32, 2u);

        uint2 w_120_64 = cbv_at(e_1_120, 64u);
        float jit_x = view_float(w_120_64, 0u);
        float jit_y = view_float(w_120_64, 1u);

        uint2 w_120_0 = cbv_at(e_1_120, 0u);
        float m16 = view_float(w_120_0, 0u), m17 = view_float(w_120_0, 1u), m18 = view_float(w_120_0, 2u), m19 = view_float(w_120_0, 3u);
        float m20 = view_float(w_120_0, 4u), m21 = view_float(w_120_0, 5u), m22 = view_float(w_120_0, 6u), m23 = view_float(w_120_0, 7u);

        uint2 w_e0_0 = cbv_at(e_1_e0, 0u);
        float l8 = view_float(w_e0_0, 0u),  l9 = view_float(w_e0_0, 1u),  l10 = view_float(w_e0_0, 2u);
        float l12 = view_float(w_e0_0, 4u), l13 = view_float(w_e0_0, 5u), l14 = view_float(w_e0_0, 6u);

        float s88_slope = view_float(raw_const(e_0_140, sh_0_140, 308u), 0u);

        int3 pix_coord = int3(uint2(px_u, py_u), 0);
        float4 gb680 = tex(e_0_680).Load(pix_coord);
        float  gb3c0_w = tex(e_0_3c0).Load(pix_coord).w;
        float4 gb560 = tex(e_0_560).Load(pix_coord);
        uint   depth_bits = asuint(tex(e_0_540).Load(pix_coord).x);
        uint   stencil_y = asuint(tex(e_0_320).Load(pix_coord).y);
        float4 gb440 = tex(e_0_440).Load(pix_coord);

        // View ray (v28, v25, v26) and shadow-space ray (v31, v32, v33).
        float rx = mul_legacy(m19, fadd(jit_x, ndc_x));
        float ry = mul_legacy(m23, fadd(jit_y, ndc_y));
        float ray_x = fsub(fmad(m20, ry, mul_legacy(m16, rx)), s0_cam);
        float ray_y = fsub(fmad(m21, ry, mul_legacy(m17, rx)), s1_cam);
        float ray_z = fsub(fmad(m22, ry, mul_legacy(m18, rx)), s2_cam);

        float lray_x = fmad(s68, ray_z, fmad(l12, ray_y, mul_legacy(l8, ray_x)));
        float lray_y = fmad(s69, ray_z, fmad(l13, ray_y, mul_legacy(l9, ray_x)));
        float lray_z = fmad(s70, ray_z, fmad(l14, ray_y, mul_legacy(l10, ray_x)));

        // Primary normal decode and material ID / flags (MAT_FLAGS LUT replaces 27-way cascade).
        float3 norm = decode_oct_normal(gb680.yzw);
        float v35_rough_bias = mul_legacy(s88_slope, mul_legacy(
            fmad(gb560.x, asfloat(0x40b84a12u), -2.879521f),
            abs(fmad(gb560.x, 2.0f, -1.0f))));
        uint v30_entity = (uint(fmul(255.0f, gb560.w)) << 8u) | uint(fmul(255.0f, gb560.z));
        uint mat_id = uint(fmul(255.0f, gb3c0_w)) & 0x1fu;
        uint mat_flags = MAT_FLAGS[mat_id];
        float depth_abs = asfloat(0x7fffffffu & depth_bits);

        // ---- Neighbor depths & view-space geometric normal (0x05ec..0x0814) ----
        float max_x_f = fadd(target_w, -1.0f);
        float max_y_f = fadd(target_h, -1.0f);
        uint  max_x_i = uint(int(max_x_f));
        uint  max_y_i = uint(int(max_y_f));
        float px_u_f = float(int(px_u));
        float py_u_f = float(int(py_u));

        uint dx_step = (px_u_f == max_x_f) ? 0xffffffffu : 1u;
        uint dy_step = (py_u_f == max_y_f) ? 0xffffffffu : 1u;
        bool flip_geo_n = (dx_step != dy_step);

        uint nx_x = med3_i32(dx_step + px_u, 0u, max_x_i);
        uint nx_y = med3_i32(py_u, 0u, max_y_i);
        uint ny_x = med3_i32(px_u, 0u, max_x_i);
        uint ny_y = med3_i32(dy_step + py_u, 0u, max_y_i);

        float d_nx = tex(e_0_540).Load(int3(uint2(nx_x, nx_y), 0)).x;
        float d_ny = tex(e_0_540).Load(int3(uint2(ny_x, ny_y), 0)).x;

        float ndc_x0 = fmad(fmul(fadd(px_u_f, 0.5f), 2.0f), inv_w, -1.0f);
        float ndc_y0 = fmad(fneg(fmul(fadd(py_u_f, 0.5f), 2.0f)), inv_h, 1.0f);
        float ndc_x1 = fmad(fmul(float(int(dx_step)), 2.0f), inv_w, ndc_x0);
        float ndc_y1 = fmad(fneg(fmul(float(int(dy_step)), 2.0f)), inv_h, ndc_y0);

        uint2 w_1_80_8 = raw_const(e_1_80, sh_1_80, 8u);
        float proj_a = view_float(w_1_80_8, 0u);
        float proj_b = view_float(w_1_80_8, 1u);
        float pm00 = view_float(w_1_80_8, 2u), pm01 = view_float(w_1_80_8, 3u), pm02 = view_float(w_1_80_8, 4u);
        float pm10 = view_float(w_1_80_8, 5u), pm11 = view_float(w_1_80_8, 6u), pm12 = view_float(w_1_80_8, 7u);
        uint2 w_1_80_40 = raw_const(e_1_80, sh_1_80, 40u);
        float pm20 = view_float(w_1_80_40, 0u), pm21 = view_float(w_1_80_40, 1u), pm22 = view_float(w_1_80_40, 2u);

        float depth_denom_base = fadd(proj_b, 1.0f);
        float lin_z = mul_legacy(proj_a, rcp_(fsub(depth_denom_base, depth_abs)));
        float pos_vx = mul_legacy(lin_z, ray_x);
        float pos_vy = mul_legacy(lin_z, ray_y);
        float pos_vz = mul_legacy(lin_z, ray_z);

        float z_nx = mul_legacy(proj_a, rcp_(fsub(depth_denom_base, abs(d_nx))));
        float ex_x = fmad(fmad(pm00, ndc_x1, fmad(pm01, ndc_y0, pm02)), z_nx, fneg(pos_vx));
        float ex_y = fmad(fmad(pm10, ndc_x1, fmad(pm11, ndc_y0, pm12)), z_nx, fneg(pos_vy));
        float ex_z = fmad(fmad(pm20, ndc_x1, fmad(ndc_y0, pm21, pm22)), z_nx, fneg(pos_vz));

        float z_ny = mul_legacy(proj_a, rcp_(fsub(depth_denom_base, abs(d_ny))));
        float ey_x = fmad(fmad(pm00, ndc_x0, fmad(pm01, ndc_y1, pm02)), z_ny, fneg(pos_vx));
        float ey_y = fmad(fmad(pm10, ndc_x0, fmad(pm11, ndc_y1, pm12)), z_ny, fneg(pos_vy));
        float ey_z = fmad(fmad(pm20, ndc_x0, fmad(ndc_y1, pm21, pm22)), z_ny, fneg(pos_vz));

        float cx = fmad(ey_y, ex_z, fneg(mul_legacy(ey_z, ex_y)));
        float cy = fmad(ey_z, ex_x, fneg(mul_legacy(ey_x, ex_z)));
        float cz = fmad(ey_x, ex_y, fneg(mul_legacy(ey_y, ex_x)));

        float c_inv = mul_legacy(rsq_(fmad(cz, cz, fmad(cx, cx, mul_legacy(cy, cy)))), flip_geo_n ? -1.0f : 1.0f);
        float gn_x0 = mul_legacy(c_inv, cx);
        float gn_y0 = mul_legacy(c_inv, cy);
        float gn_z0 = mul_legacy(c_inv, cz);
        float gn_inv2 = rsq_(fmad(gn_z0, gn_z0, fmad(gn_x0, gn_x0, mul_legacy(gn_y0, gn_y0))));
        float3 geo_n = float3(mul_legacy(gn_x0, gn_inv2), mul_legacy(gn_y0, gn_inv2), mul_legacy(gn_z0, gn_inv2));

        float v36_rough = fsub(1.0f, gb680.x);
        float v38_sub = gb440.w;

        // ---- Material-flag tweaks & overlay/decal normal decode (0x0814..0x0fe0) ----
        if ((mat_flags & 0x80u) == 0u)
        {
            if ((mat_flags & 0x2400u) == 0u)
            {
                // Region A1 (0x0830..0x09ec -> 0x0fd8).
                float v3_out = 0.0f;
                if ((mat_flags & 0x5u) == 0x5u)
                {
                    v3_out = 0.0f;
                }
                else if ((mat_flags & 0x8001u) == 0x8001u || (mat_flags & 0x3u) == 0x3u || (mat_flags & 0x1001u) == 0x1001u)
                {
                    v3_out = 0.0f;
                }
                else if ((mat_flags & 0xcu) == 0xcu)
                {
                    if (0.0f < gb440.w)
                        mat_flags |= 0x10u;
                    v3_out = v38_sub;
                }
                else if ((mat_flags & 0xau) == 0xau)
                {
                    if (0.0f < gb440.w)
                        mat_flags |= 0x10u;
                    v3_out = v38_sub;
                }
                else if ((mat_flags & 0x8040u) == 0x8040u)
                {
                    v3_out = 0.0f;
                }
                else if ((mat_flags & 0x1000u) == 0u)
                {
                    if ((mat_flags & 0x10u) == 0u)
                    {
                        if ((mat_flags & 0x4201u) == 0u && mat_flags != 0u && 0.0f < gb440.w)
                        {
                            v3_out = gb440.w;
                            mat_flags |= 0x10u;
                        }
                        else
                        {
                            v3_out = 0.0f;
                        }
                    }
                    else
                    {
                        if (mat_id == 0x1bu)
                            v38_sub = decode_hi_nibble_norm(gb440.w);
                        v3_out = v38_sub;
                    }
                }
                else
                {
                    if ((mat_flags & 0x20010u) == 0x20010u)
                        v3_out = decode_hi_nibble_norm(gb440.w);
                    else
                        v3_out = 0.0f;
                }
                v38_sub = v3_out;
            }
            else
            {
                // Region A2: Overlay / wetness / hair decal normal blending (0x0a10..0x0fdc).
                uint lin_idx = uint(fmad(target_w, float(py_u), float(px_u)));
                uint mask_bit = (1u << (lin_idx & 31u)) & typed_x(e_0_a0, lin_idx >> 5u);
                float4 gb480 = tex(e_0_480).Load(pix_coord);
                float4 gb740 = tex(e_0_740).Load(pix_coord);

                float3 ov_n = decode_oct_normal(gb480.xyz);
                float  ov_w = fsub(1.0f, gb480.w);
                float  blend_w = 0.0f;
                uint   apply_ov = 0u;
                float  v3_out = 0.0f;

                if ((mat_flags & 0x2000u) == 0u)
                {
                    if (((mat_flags >> 10u) & 1u) == 1u)
                    {
                        apply_ov = bfe_u32(uint(fmul(255.0f, gb560.x)), 6u, 1u);
                        uint b740_y = uint(fmul(255.0f, gb740.y));
                        uint b740_x = uint(fmul(255.0f, gb740.x));
                        uint frame_idx = ((b740_y << 8u) & 0x700u) | b740_x;
                        float det_mask = ((b740_y & 8u) == 0u) ? gb740.z : 0.0f;

                        float3 fn_base = float3(0.0f, 0.0f, 1.0f);
                        float3 ft_vec  = float3(1.0f, 0.0f, 0.0f);
                        float3 fb_vec  = float3(0.0f, 0.0f, 0.0f);
                        float3 pert_n  = norm;

                        if (frame_idx != 0x7ffu)
                        {
                            uint2 w_f0 = raw_at(e_0_1e0, sh_0_1e0, frame_idx * STRIDE_0_1e0 + 0u);
                            float3 f0 = float3(view_float(w_f0, 0u), view_float(w_f0, 1u), view_float(w_f0, 2u));
                            uint2 w_f1 = raw_at(e_0_1e0, sh_0_1e0, frame_idx * STRIDE_0_1e0 + 12u);
                            fn_base = float3(view_float(w_f1, 0u), view_float(w_f1, 1u), view_float(w_f1, 2u));

                            float d01 = fmad(f0.z, fn_base.z, fmad(f0.x, fn_base.x, mul_legacy(f0.y, fn_base.y)));
                            float tx = fmad(fn_base.x, fneg(d01), f0.x);
                            float ty = fmad(fn_base.y, fneg(d01), f0.y);
                            float tz = fmad(fn_base.z, fneg(d01), f0.z);
                            float t_inv = rsq_(fmad(tz, tz, fmad(tx, tx, mul_legacy(ty, ty))));
                            ft_vec = float3(mul_legacy(tx, t_inv), mul_legacy(ty, t_inv), mul_legacy(tz, t_inv));

                            float bx = fmad(fn_base.z, f0.y, fneg(mul_legacy(fn_base.y, f0.z)));
                            float by = fmad(fn_base.x, f0.z, fneg(mul_legacy(fn_base.z, f0.x)));
                            float bz = fmad(fn_base.y, f0.x, fneg(mul_legacy(fn_base.x, f0.y)));
                            float b_inv = rsq_(fmad(bz, bz, fmad(bx, bx, mul_legacy(by, by))));
                            fb_vec = float3(mul_legacy(bx, b_inv), mul_legacy(by, b_inv), mul_legacy(bz, b_inv));

                            if (1.0f > gb740.z)
                            {
                                uint2 w_840_56 = cbv_at(e_0_840, 56u);
                                float det_amp = view_float(w_840_56, 0u);
                                float det_freq = view_float(w_840_56, 1u);
                                float det_w = fsub(1.0f, gb740.z);
                                float2 det_uv = float2(mul_legacy(det_freq, gb440.y), mul_legacy(det_freq, gb440.z));
                                float2 det_s = tex(e_0_2c0).SampleLevel(samp_0, det_uv, 0.0f).xy;
                                float dnx = mul_legacy(det_amp, fmad(det_s.x, 2.0f, -1.0f));
                                float dny = mul_legacy(det_amp, fmad(det_s.y, 2.0f, -1.0f));
                                float px_p = fmad(dnx, ft_vec.x, mul_legacy(dny, fb_vec.x));
                                float py_p = fmad(dnx, ft_vec.y, mul_legacy(dny, fb_vec.y));
                                float pz_p = fmad(dnx, ft_vec.z, mul_legacy(dny, fb_vec.z));
                                float rx_p = fmad(px_p, det_w, norm.x);
                                float ry_p = fmad(py_p, det_w, norm.y);
                                float rz_p = fmad(pz_p, det_w, norm.z);
                                float rp_inv = rsq_(fmad(rz_p, rz_p, fmad(rx_p, rx_p, mul_legacy(ry_p, ry_p))));
                                pert_n = float3(mul_legacy(rx_p, rp_inv), mul_legacy(ry_p, rp_inv), mul_legacy(rz_p, rp_inv));
                            }
                        }

                        // Blend ov_n with pert_n (0x0d48..0x0d94).
                        float ox_b = fmad(fsub(ov_n.x, pert_n.x), ov_w, pert_n.x);
                        float oy_b = fmad(fsub(ov_n.y, pert_n.y), ov_w, pert_n.y);
                        float oz_b = fmad(fsub(ov_n.z, pert_n.z), ov_w, pert_n.z);
                        ov_n = normalize_yxz(ox_b, oy_b, oz_b);

                        uint new_flags = mat_flags | 0x1u;
                        if (frame_idx != 0x7ffu && 0.0196078438f < det_mask)
                        {
                            float uy = fmad(gb440.z, 2.0f, -1.0f);
                            float ux = fmad(gb440.y, 2.0f, -1.0f);
                            uint2 w_840_80 = cbv_at(e_0_840, 80u);
                            float p0 = view_float(w_840_80, 0u);
                            float p1 = view_float(w_840_80, 1u);
                            float p2 = view_float(w_840_80, 2u);
                            float p_r = view_float(cbv_at(e_0_840, 64u), 0u);
                            new_flags = mat_flags | 0x805u;

                            float mag = sqrt_(fmad(ux, ux, mul_legacy(uy, uy)));
                            float pw = exp2_(mul_legacy(p2, log2_(saturate(mul_legacy(p0, mag)))));
                            float wx = fmad(fb_vec.x, uy, mul_legacy(ft_vec.x, ux));
                            float wy = fmad(fb_vec.y, uy, mul_legacy(ft_vec.y, ux));
                            float wz = fmad(fb_vec.z, uy, mul_legacy(ft_vec.z, ux));
                            float winv = rsq_(fmad(wz, wz, fmad(wx, wx, mul_legacy(wy, wy))));

                            float dx_b = fmad(fneg(wx), winv, fneg(fn_base.x));
                            float dy_b = fmad(fneg(wy), winv, fneg(fn_base.y));
                            float dz_b = fmad(fneg(wz), winv, fneg(fn_base.z));
                            float bx_f = fmad(fneg(pw), mul_legacy(p1, dx_b), fmad(p1, dx_b, fn_base.x));
                            float by_f = fmad(fneg(pw), mul_legacy(p1, dy_b), fmad(p1, dy_b, fn_base.y));
                            float bz_f = fmad(fneg(pw), mul_legacy(p1, dz_b), fmad(p1, dz_b, fn_base.z));
                            v36_rough = p_r;

                            float binv = rsq_(fmad(bz_f, bz_f, fmad(bx_f, bx_f, mul_legacy(by_f, by_f))));
                            float nx_m = fmad(fmad(bx_f, binv, fneg(norm.x)), det_mask, norm.x);
                            float ny_m = fmad(fmad(by_f, binv, fneg(norm.y)), det_mask, norm.y);
                            float nz_m = fmad(fmad(bz_f, binv, fneg(norm.z)), det_mask, norm.z);
                            float ninv = rsq_(fmad(nz_m, nz_m, fmad(nx_m, nx_m, mul_legacy(ny_m, ny_m))));
                            norm = float3(mul_legacy(nx_m, ninv), mul_legacy(ny_m, ninv), mul_legacy(nz_m, ninv));
                        }
                        mat_flags = new_flags;
                        blend_w = ov_w;
                        v35_rough_bias = 0.0f;
                    }
                    v3_out = 0.0f;
                }
                else
                {
                    mat_flags |= 0x10u;
                    uint b_test = (uint(fmul(255.0f, gb740.x)) & 0x80u) | mask_bit;
                    if (b_test != 0u)
                        apply_ov = bfe_u32(uint(fmul(255.0f, gb560.x)), 6u, 1u);
                    if (mask_bit != 0u)
                    {
                        blend_w = ov_w;
                        float ox_b = fmad(ov_w, fsub(ov_n.x, norm.x), norm.x);
                        float oy_b = fmad(ov_w, fsub(ov_n.y, norm.y), norm.y);
                        float oz_b = fmad(ov_w, fsub(ov_n.z, norm.z), norm.z);
                        ov_n = normalize_yxz(ox_b, oy_b, oz_b);
                    }
                    v35_rough_bias = 0.0f;
                    v3_out = gb740.w;
                }

                if ((((mat_flags & 0x400u) | mask_bit) != 0u) && (apply_ov != 0u))
                {
                    float nx_f = fmad(blend_w, fsub(ov_n.x, norm.x), norm.x);
                    float ny_f = fmad(blend_w, fsub(ov_n.y, norm.y), norm.y);
                    float nz_f = fmad(blend_w, fsub(ov_n.z, norm.z), norm.z);
                    norm = normalize_yxz(nx_f, ny_f, nz_f);
                }
                v38_sub = v3_out;
            }
        }

        // ---- Shadow evaluation (0x0fe0..0x7d74 unified across Path A & Path B) ----
        uint stencil_lo = stencil_y & 7u;
        if (stencil_lo != 7u)
        {
            bool is_path_b = (mat_flags & 0x490u) != 0u;
            enter_shadow = is_path_b;
            if (!is_path_b)
            {
                float ndotl = fmad(fneg(norm.z), light_dir.z,
                    fmad(norm.x, fneg(light_dir.x), fneg(mul_legacy(light_dir.y, norm.y))));
                enter_shadow = (0.0f <= fadd(0.01f, ndotl));
            }

            if (enter_shadow)
            {
                out_v8 = 1.0f;
                post_flags |= 1u;
                uint wave_slot = (is_path_b ? 4u : 0u) + (gi >> 6u);

                // Alternate depth for roughness == 0 && (mat_flags & 0x40) (0x1084..0x10fc).
                float z_eval = lin_z;
                if ((0.0f == v36_rough) && (((mat_flags >> 6u) & 1u) == 1u))
                {
                    float alt_d = tex(e_0_4a0).Load(pix_coord).x;
                    z_eval = mul_legacy(proj_a, rcp_(fsub(depth_denom_base, alt_d)));
                }

                uint cb120_280 = view_dword(cbv_at(e_1_120, 280u), 0u);
                bool flag_m78 = (((cb120_280 >> 1u) & 1u) == 1u);
                uint flag_s89 = cb120_280 & 2u;

                uint2 w_120_48 = cbv_at(e_1_120, 48u);
                float3 cam_pos = float3(view_float(w_120_48, 0u), view_float(w_120_48, 1u), view_float(w_120_48, 2u));
                float  s55_zbias = view_float(w_120_48, 3u);

                float3 world_pos = float3(
                    fmad(z_eval, ray_x, cam_pos.x),
                    fmad(z_eval, ray_y, cam_pos.y),
                    fmad(z_eval, ray_z, cam_pos.z));

                // ---- Cloud / terrain macro shadow (0x1100..0x124c) ----
                if (!tile_no_cloud)
                {
                    uint2 w_cl_p = raw_const(e_0_120, sh_0_120, 580u);
                    float cl_p0 = view_float(w_cl_p, 0u);
                    float cl_p1 = view_float(w_cl_p, 1u);
                    uint2 w_cl_m0 = cbv_at(e_1_e0, 528u);
                    uint2 w_cl_m1 = cbv_at(e_1_e0, 560u);

                    float cl_u = fadd(view_float(w_cl_m0, 3u),
                        fmad(view_float(w_cl_m0, 2u), world_pos.z,
                        fmad(view_float(w_cl_m0, 1u), world_pos.y,
                             mul_legacy(view_float(w_cl_m0, 0u), world_pos.x))));
                    float cl_v = fadd(view_float(w_cl_m0, 7u),
                        fmad(view_float(w_cl_m0, 6u), world_pos.z,
                        fmad(view_float(w_cl_m0, 5u), world_pos.y,
                             mul_legacy(view_float(w_cl_m0, 4u), world_pos.x))));
                    float cl_z = fadd(view_float(w_cl_m1, 3u),
                        fmad(view_float(w_cl_m1, 2u), world_pos.z,
                        fmad(view_float(w_cl_m1, 1u), world_pos.y,
                             mul_legacy(view_float(w_cl_m1, 0u), world_pos.x))));

                    float au = abs(fmad(cl_u, 2.0f, -1.0f));
                    float av = abs(fmad(cl_v, 2.0f, -1.0f));
                    float cs_x = 0.0f, cs_y = 0.0f, cs_z = 0.0f;
                    float edge_fade = 1.0f;
                    if (au <= 1.0f && av <= 1.0f)
                    {
                        float3 cl_s = tex(e_0_4e0).SampleLevel(samp_1, float2(cl_u, cl_v), 1.0f).xyz;
                        cs_x = cl_s.x; cs_y = cl_s.y; cs_z = cl_s.z;
                        edge_fade = saturate(fmul(10.0f, fadd(-0.9f, vmax(au, av))));
                    }
                    float cl_d = vmin(cs_z, max_zero(fmad(cs_y, cl_z, fneg(cs_x))));
                    float cl_vis = saturate(fadd(exp2_(fmul(-1.442695f, cl_d)), cl_p1));
                    out_v8 = fmad(fsub(cl_p0, cl_vis), edge_fade, cl_vis);
                }

                // ---- Blue noise & per-entity shadow flags (0x1250..0x1390) ----
                uint pix_ix = uint(int(px_f));
                uint pix_iy = uint(int(py_f));
                float3 lpos = float3(
                    mul_legacy(z_eval, lray_x),
                    mul_legacy(z_eval, lray_y),
                    mul_legacy(z_eval, lray_z));

                bool has_sub_m0 = (0.0f < v38_sub);
                uint frame_id = view_dword(raw_const(e_0_140, sh_0_140, 1520u), 0u);
                float bn_raw = tex_array(e_0_5e0).Load(int4(uint3(pix_ix & 63u, pix_iy & 63u, 0u), 0)).x;
                float jitter = fract_(fmad(0.618034f, float(frame_id & 0x3fu), bn_raw));
                float turn = fsub(jitter, trunc_(jitter));
                float j_sin = sin_turns(turn);
                float j_cos = cos_turns(turn);

                uint2 w_e0_136 = cbv_at(e_1_e0, 136u);
                bool use_cascade_fade = (view_dword(w_e0_136, 0u) != 0u);
                float cascade_cnt_f = view_float(w_e0_136, 1u);
                bool use_z_metric = (view_dword(cbv_at(e_1_e0, 452u), 0u) != 0u);

                uint ent_f0 = 0u, ent_f1 = 0u;
                if (has_sub_m0 && (stencil_lo == 0u))
                {
                    uint e_idx = view_dword(raw_at(e_0_260, sh_0_260, v30_entity * STRIDE_0_260 + 12u), 0u) >> 16u;
                    uint e_w = view_dword(raw_at(e_0_60, sh_0_60, e_idx * STRIDE_0_60 + 24u), 0u);
                    ent_f0 = bfe_u32(e_w, 20u, 1u);
                    ent_f1 = ((e_w & 0x300000u) == 0x200000u) ? 1u : 0u;
                }
                bool has_ent_f0 = (ent_f0 != 0u);

                // ---- Cascade shadow map evaluation (0x1380..0x2654) ----
                float cascade_fade_v25 = 0.0f;
                float csm_vis = 0.0f;
                float3 csm_col = float3(1.0f, 1.0f, 1.0f);
                bool used_pcss = false;

                if (view_dword(cbv_at(e_1_e0, 60u), 0u) != 0u)
                {
                    // Slope-based receiver bias (0x139c..0x1408).
                    float ndotv = fmad(fneg(norm.z), ray_z,
                        fmad(norm.x, fneg(ray_x), fneg(mul_legacy(norm.y, ray_y))));
                    float s88_half_neg = mul_legacy(s88_slope, -0.5f);
                    float s88_half_pos = mul_legacy(s88_slope,  0.5f);
                    float cl_bias = med3_f32(mul_legacy(ndotv, v35_rough_bias), s88_half_neg, s88_half_pos);
                    float base_bias = (mat_id != 6u) ? fmul(vmin(abs(v35_rough_bias), s88_half_pos), 0.5f) : 0.0f;
                    float recv_bias = fmad(1.5f, abs(cl_bias), base_bias);

                    uint2 w_e0_336 = cbv_at(e_1_e0, 336u);
                    float p336_0 = view_float(w_e0_336, 0u);
                    float p336_2 = view_float(w_e0_336, 2u);
                    float p336_3 = view_float(w_e0_336, 3u);

                    float thr_base = fmad(fneg(s71), jitter, 0.5f);
                    float c0_thr = fmad(c_1_e0_80_4, fneg(p336_2), thr_base);
                    float c1_thr = fmad(c_1_e0_80_5, fneg(p336_2), thr_base);
                    float c2_thr = fmad(c_1_e0_80_6, fneg(p336_2), thr_base);
                    float pcss_vscale = fmul(0.25f, p336_3);

                    uint2 w_sc = cbv_at(e_1_e0, 144u);
                    uint2 w_of = cbv_at(e_1_e0, 208u);

                    // Cascade 0..3 projected coords and containment metrics (0x1450..0x160c).
                    float3 c0_p = float3(
                        fmad(view_float(w_sc, 0u), lpos.x, view_float(w_of, 0u)),
                        fmad(view_float(w_sc, 1u), lpos.y, view_float(w_of, 1u)),
                        fmad(view_float(w_sc, 2u), lpos.z, view_float(w_of, 2u)));
                    float c0_m = cascade_z_edge(c0_p.z, pmax(abs(c0_p.x), abs(c0_p.y)), use_z_metric);

                    uint cas_mask = 8u;
                    if (c0_m < c0_thr)
                    {
                        uint allow_c0 = 0xffffffffu;
                        if (view_dword(raw_const(e_0_140, sh_0_140, 1324u), 0u) != 0x3f800000u)
                        {
                            uint bit_idx = uint(target_w) * pix_iy + pix_ix;
                            uint word = view_dword(raw_at(e_0_220, sh_0_220, (bit_idx >> 5u) * STRIDE_0_220), 0u);
                            allow_c0 = ((word & (1u << (bit_idx & 31u))) != 0u) ? 0xffffffffu : 0u;
                        }
                        if (allow_c0 == 0xffffffffu)
                            cas_mask = 9u;
                    }

                    float3 c1_p = float3(
                        fmad(view_float(w_sc, 4u), lpos.x, view_float(w_of, 4u)),
                        fmad(view_float(w_sc, 5u), lpos.y, view_float(w_of, 5u)),
                        fmad(view_float(w_sc, 6u), lpos.z, view_float(w_of, 6u)));
                    float c1_m = cascade_z_edge(c1_p.z, pmax(abs(c1_p.x), abs(c1_p.y)), use_z_metric);
                    if (c1_m < c1_thr)
                        cas_mask |= 2u;

                    float3 c2_p = float3(
                        fmad(view_float(w_sc, 8u),  lpos.x, view_float(w_of, 8u)),
                        fmad(view_float(w_sc, 9u),  lpos.y, view_float(w_of, 9u)),
                        fmad(view_float(w_sc, 10u), lpos.z, view_float(w_of, 10u)));
                    float c2_m = cascade_z_edge(c2_p.z, pmax(abs(c2_p.x), abs(c2_p.y)), use_z_metric);
                    if (c2_m < c2_thr)
                        cas_mask |= 4u;

                    float3 c3_p = float3(
                        fmad(view_float(w_sc, 12u), lpos.x, view_float(w_of, 12u)),
                        fmad(view_float(w_sc, 13u), lpos.y, view_float(w_of, 13u)),
                        fmad(view_float(w_sc, 14u), lpos.z, view_float(w_of, 14u)));
                    float c3_m = cascade_z_edge(c3_p.z, pmax(abs(c3_p.x), abs(c3_p.y)), use_z_metric);

                    // Select active cascade and compute shadow-map UV/Z + depth bias (0x161c..0x17e8).
                    uint cas = firstbitlow(cas_mask);
                    bool is_c0 = (cas == 0u);
                    bool is_c1 = (cas == 1u);
                    bool is_c2 = (cas == 2u);
                    bool is_c3 = (cas == 3u);
                    float cas_f = float(int(cas));

                    float3 sel_p = c0_p;
                    if (is_c1) sel_p = c1_p;
                    if (is_c2) sel_p = c2_p;
                    if (is_c3) sel_p = c3_p;

                    float sm_u = fadd(0.5f, sel_p.x);
                    float sm_v = fmul(0.25f, fadd(fadd(0.5f, cas_f), sel_p.y));
                    float sm_z = sel_p.z;

                    float cas_z_scale = view_float(cbv_at_index(e_1_e0, (9u + cas) * STRIDE_1_e0 + 8u), 0u);
                    float dist_w = saturate(fmul(-0.05f, fadd(-35.0f, z_eval)));
                    float inv_cas_scale = rcp_(fmad(fadd(cas_f, cas_f), dist_w, 1.0f));
                    float inv_p336 = rcp_(p336_0);

                    uint2 w_e0_272 = cbv_at(e_1_e0, 272u);
                    uint2 w_e0_304 = cbv_at(e_1_e0, 304u);
                    bool has_coarse_sm = (view_dword(cbv_at(e_1_120, 292u), 0u) != 0u);

                    float b_lo = view_float(w_e0_272, 0u);
                    float b_hi = view_float(w_e0_272, 4u);
                    float b_mx = view_float(w_e0_304, 0u);
                    if (is_c1) { b_lo = view_float(w_e0_272, 1u); b_hi = view_float(w_e0_272, 5u); b_mx = view_float(w_e0_304, 1u); }
                    if (is_c2) { b_lo = view_float(w_e0_272, 2u); b_hi = view_float(w_e0_272, 6u); b_mx = view_float(w_e0_304, 2u); }
                    if (is_c3) { b_lo = view_float(w_e0_272, 3u); b_hi = view_float(w_e0_272, 7u); b_mx = view_float(w_e0_304, 3u); }

                    float ndotl_pos = fmad(light_dir.z, norm.z,
                        fmad(light_dir.x, norm.x, mul_legacy(light_dir.y, norm.y)));
                    bool lit_side_m8 = (0.0f < ndotl_pos);
                    float slope_bias = vmin(
                        fmad(mul_legacy(saturate(fadd(ndotl_pos, 1.0f)), inv_p336), b_hi, b_lo),
                        b_mx);

                    sm_z = fmad(fneg(mul_legacy(inv_cas_scale, recv_bias)), cas_z_scale, sm_z);
                    float bias_mul = jitter;
                    float extra_bias = b_lo;
                    if (is_c0 && (ent_f1 != 0u) && lit_side_m8)
                    {
                        float k_ang = fmad(7.0f, fsub(1.0f, abs(ndotl_pos)), 2.0f);
                        bias_mul = fadd(k_ang, jitter);
                        extra_bias = mul_legacy(k_ang, b_lo);
                    }
                    sm_z = fmad(fneg(slope_bias), bias_mul, fsub(sm_z, extra_bias));

                    // ---- Atmospheric / cloud-layer shadow attenuation (0x17dc..0x1b1c) ----
                    float soft_att = saturate(fmul(1.33333337f, fsub(1.0f, out_v8)));
                    uint2 w_100_192 = cbv_at(e_1_100, 192u);
                    float cam_ox = view_float(w_100_192, 0u);
                    float cam_oy = view_float(w_100_192, 1u);
                    float cam_oz = view_float(w_100_192, 2u);
                    uint  atm_flags = view_dword(cbv_at(e_0_860, 1852u), 0u);
                    uint2 w_860_1856 = cbv_at(e_0_860, 1856u);
                    float s28_a = view_float(w_860_1856, 0u);
                    float s29_a = view_float(w_860_1856, 1u);
                    float s30_a = view_float(w_860_1856, 2u);
                    float s31_h = view_float(w_860_1856, 3u);

                    float rel_z = fsub(world_pos.z, cam_oz);
                    if (((atm_flags & 3u) != 0u) && (s31_h > rel_z))
                    {
                        uint2 w_860_1840 = cbv_at(e_0_860, 1840u);
                        float s32_a = view_float(w_860_1840, 0u);
                        float s33_a = view_float(w_860_1840, 1u);
                        float s34_a = view_float(w_860_1840, 2u);
                        float3 col_a = float3(s32_a, s33_a, s34_a);
                        float3 col_b = float3(s28_a, s29_a, s30_a);

                        if ((atm_flags & 8u) != 0u)
                        {
                            float dx_w = fsub(world_pos.x, cam_ox);
                            float dy_w = fsub(world_pos.y, cam_oy);
                            uint2 w_8a0 = cbv_at(e_0_8a0, 0u);
                            float r16 = view_float(w_8a0, 0u), r17 = view_float(w_8a0, 1u);
                            float r18 = view_float(w_8a0, 2u), r19 = view_float(w_8a0, 3u);
                            float r20 = view_float(w_8a0, 4u), r21 = view_float(w_8a0, 5u);
                            float r22 = view_float(w_8a0, 6u), r23 = view_float(w_8a0, 7u);

                            float bx_c = saturate(mul_legacy(abs(fsub(fmad(-0.5f, r22, dx_w), r20)), rcp_(mul_legacy(r22, 0.5f))));
                            float by_c = saturate(mul_legacy(abs(fsub(fmad(-0.5f, r23, dy_w), r21)), rcp_(mul_legacy(r23, 0.5f))));
                            float bf = saturate(fmul(5.00000048f, fadd(-0.8f, vmax(bx_c, by_c))));
                            bf = mul_legacy(mul_legacy(bf, bf), fadd(fmul(-2.0f, bf), 3.0f));

                            float2 uv_hi = float2(
                                mul_legacy(fsub(dx_w, r20), rcp_(r22)),
                                fmad(fneg(fsub(dy_w, r21)), rcp_(r23), 1.0f));
                            float2 uv_lo = float2(
                                mul_legacy(fsub(dx_w, r16), rcp_(r18)),
                                fmad(fneg(fsub(dy_w, r17)), rcp_(r19), 1.0f));

                            float4 t4c0 = tex(e_0_4c0).SampleLevel(samp_1, uv_hi, 0.0f);
                            float4 t380 = tex(e_0_380).SampleLevel(samp_1, uv_lo, 0.0f);
                            float4 b0 = float4(
                                fmad(bf, fsub(t380.x, t4c0.x), t4c0.x),
                                fmad(bf, fsub(t380.y, t4c0.y), t4c0.y),
                                fmad(bf, fsub(t380.z, t4c0.z), t4c0.z),
                                fmad(bf, fsub(t380.w, t4c0.w), t4c0.w));

                            float4 t720 = tex(e_0_720).SampleLevel(samp_1, uv_hi, 0.0f);
                            float4 t340 = tex(e_0_340).SampleLevel(samp_1, uv_lo, 0.0f);
                            float4 b1 = float4(
                                fmad(bf, fsub(t340.x, t720.x), t720.x),
                                fmad(bf, fsub(t340.y, t720.y), t720.y),
                                fmad(bf, fsub(t340.z, t720.z), t720.z),
                                fmad(bf, fsub(t340.w, t720.w), t720.w));

                            col_a = float3(mul_legacy(b0.x, b0.w), mul_legacy(b0.y, b0.w), mul_legacy(b0.z, b0.w));
                            col_b = float3(mul_legacy(b1.x, b1.w), mul_legacy(b1.y, b1.w), mul_legacy(b1.z, b1.w));
                        }
                        if ((atm_flags & 0x28u) == 0x28u)
                        {
                            col_a = float3(mul_legacy(s32_a, col_a.x), mul_legacy(s33_a, col_a.y), mul_legacy(s34_a, col_a.z));
                            col_b = float3(mul_legacy(s28_a, col_b.x), mul_legacy(s29_a, col_b.y), mul_legacy(s30_a, col_b.z));
                        }
                        if ((atm_flags & 0x10u) != 0u)
                        {
                            uint2 w_860_1792 = cbv_at(e_0_860, 1792u);
                            float lr = view_float(w_860_1792, 3u);
                            col_a = float3(
                                fmad(lr, fsub(view_float(w_860_1792, 0u), col_a.x), col_a.x),
                                fmad(lr, fsub(view_float(w_860_1792, 1u), col_a.y), col_a.y),
                                fmad(lr, fsub(view_float(w_860_1792, 2u), col_a.z), col_a.z));
                            col_b = float3(
                                fmad(lr, fsub(view_float(w_860_1792, 4u), col_b.x), col_b.x),
                                fmad(lr, fsub(view_float(w_860_1792, 5u), col_b.y), col_b.y),
                                fmad(lr, fsub(view_float(w_860_1792, 6u), col_b.z), col_b.z));
                        }
                        float sum_c = fadd(fadd(vmax(col_b.y, col_a.y), vmax(col_b.x, col_a.x)), vmax(col_b.z, col_a.z));
                        float path_d = max_zero(mul_legacy(fsub(s31_h, rel_z), rcp_(pmax(0.0001f, fneg(s70)))));
                        float ext_k = view_float(cbv_at(e_1_e0, 76u), 0u);
                        float att = fsub(1.0f, exp2_(mul_legacy(ext_k, mul_legacy(fmul(-1.442695f, sum_c), path_d))));
                        soft_att = vmax(soft_att, att);
                    }

                    // ---- Penumbra radius & coarse-shadow early skip (0x1b08..0x1ca4) ----
                    float pcss_scale = fmad(c_1_e0_80_1, saturate(pmax(soft_att, soft_att)), c_1_e0_80_0);
                    float pen_r = c_1_e0_80_4;
                    if (is_c1) pen_r = c_1_e0_80_5;
                    if (is_c2) pen_r = c_1_e0_80_6;
                    if (is_c3) pen_r = c_1_e0_80_7;

                    uint2 w_e0_112 = cbv_at(e_1_e0, 112u);
                    float pen_z_s = view_float(w_e0_112, 0u);
                    if (is_c1) pen_z_s = view_float(w_e0_112, 1u);
                    if (is_c2) pen_z_s = view_float(w_e0_112, 2u);
                    if (is_c3) pen_z_s = view_float(w_e0_112, 3u);
                    float pcss_z_mul = mul_legacy(pcss_scale, pen_z_s);

                    float pen_mask = 1.0f;
                    if ((stencil_y & 8u) == 0u)
                        pen_mask = tex(e_0_760).Load(int3(uint2(pix_ix, pix_iy), 0)).x;

                    float pcss_blend = 0.0f;
                    if (0.0f < pen_mask)
                    {
                        pen_r = mul_legacy(fmad(fadd(c_1_e0_80_2, -1.0f), pen_mask, 1.0f), pen_r);
                        pcss_blend = pen_mask;
                    }

                    bool skip_pcss = is_c3 || (2.0f > pen_r);
                    float col_sm_d = tex(e_0_420).SampleLevel(samp_2, float2(sm_u, sm_v), 0.0f).x;
                    if (has_coarse_sm && !skip_pcss)
                    {
                        float2 coarse_d = tex(e_0_520).SampleLevel(samp_2, float2(sm_u, sm_v), 0.0f).xy;
                        float dz_c = mul_legacy(fsub(sm_z, coarse_d.x), pcss_z_mul);
                        float hi_c = fmad(0.5f, cas_z_scale, coarse_d.y);
                        if ((!(2.0f < dz_c)) || (sm_z > hi_c))
                            skip_pcss = true;
                    }

                    // ---- 3-tap hardware PCF compare (0x1cb0..0x1d60) ----
                    float cmp0 = tex(e_0_360).SampleCmpLevelZero(samp_3,
                        float2(fmad(p336_2, fadd(j_sin, j_sin), sm_u), fmad(p336_3, fmul(0.5f, j_cos), sm_v)), sm_z);
                    float cmp1 = tex(e_0_360).SampleCmpLevelZero(samp_3,
                        float2(fmad(p336_2, fneg(j_cos), sm_u), fmad(p336_3, fmul(0.25f, j_sin), sm_v)), sm_z);
                    float cmp2 = tex(e_0_360).SampleCmpLevelZero(samp_3,
                        float2(fmad(p336_2, fmul(0.5f, j_sin), sm_u), fmad(p336_3, fmul(-0.125f, j_cos), sm_v)), sm_z);
                    float cmp_sum = fadd(fadd(cmp0, cmp1), cmp2);
                    float sm_vis = fmul(0.333333343f, cmp_sum);

                    // ---- 12-tap PCSS blocker search + penumbra rings (0x1d64..0x2564) ----
                    if (!skip_pcss)
                    {
                        used_pcss = true;
                        float pcss_out = 0.0f;
                        if (!lit_side_m8 || (0.0001f <= sm_vis))
                        {
                            float r_scale = fmul(fmad(pcss_blend, 0.5f, 0.5f), 2.0f);
                            float sc_sin = mul_legacy(pen_r, j_sin);
                            float inv_pen_r = rcp_(pen_r);
                            float sc_cos = mul_legacy(pen_r, j_cos);
                            float dz_scale = mul_legacy(mul_legacy(pen_r, r_scale), b_lo);
                            float sx = mul_legacy(p336_2, sc_sin);
                            float sy = mul_legacy(p336_2, sc_cos);
                            float tx = mul_legacy(sc_sin, pcss_vscale);
                            float ty = mul_legacy(sc_cos, pcss_vscale);

                            float sum_wd = 0.0f;
                            float sum_w = 0.0f;
                            uint hit_mask = 0u;

                            [loop]
                            for (uint k = 0u; k < 12u; ++k)
                            {
                                float4 tap = PCSS_TAPS[k];
                                float dx = fmad(tap.y, sy, fmul(tap.x, sx));
                                float dy = fmad(tap.y, tx, fneg(fmul(tap.x, ty)));
                                float u = fmad(tap.z, dx, sm_u);
                                float v = fmad(tap.z, dy, sm_v);
                                float d_s = tex(e_0_360).SampleLevel(samp_2, float2(u, v), 0.0f).x;
                                float cmp_z = fmad(fneg(tap.z), dz_scale, sm_z);
                                bool hit = (cmp_z > d_s);
                                if (hit)
                                    hit_mask |= (1u << k);
                                float wt = hit ? tap.w : 0.0f;
                                if (k == 0u)
                                {
                                    sum_wd = mul_legacy(wt, d_s);
                                    sum_w = wt;
                                }
                                else
                                {
                                    sum_wd = fmad(wt, d_s, sum_wd);
                                    sum_w = fadd(sum_w, wt);
                                }
                            }

                            float avg_z = fmad(rcp_(pmax(0.000010f, sum_w)), fneg(sum_wd), sm_z);
                            float pen = ((0.0f < sum_w) || (0.0f > sum_w)) ? mul_legacy(avg_z, pcss_z_mul) : 0.0f;
                            pen = pmax(0.031250f, saturate(mul_legacy(pen, inv_pen_r)));
                            float pen_r2 = mul_legacy(pen, pen);
                            float inv_pen_r2 = rcp_(pen_r2);
                            float blend_k = mul_legacy(saturate(fmul(3.0f, pen)), pcss_blend);
                            float acc_lit = lit_side_m8 ? asfloat(0x3a800000u) : fmul(0.000325520843f, cmp_sum);

                            [loop]
                            for (uint k2 = 0u; k2 < 12u; ++k2)
                            {
                                float2 rb = PCSS_RINGS[k2];
                                float ring = saturate(fadd(rb.x, pmin(rb.y, pen_r2)));
                                if ((hit_mask & (1u << k2)) == 0u)
                                    acc_lit = fadd(acc_lit, ring);
                            }

                            float vis = mul_legacy(acc_lit, inv_pen_r2);
                            if (lit_side_m8)
                                vis = mul_legacy(vis, sm_vis);
                            float vis2 = mul_legacy(vis, vis);
                            float sm_v2 = fmad(vis, -2.0f, 3.0f);
                            pcss_out = fmad(blend_k, fmad(vis2, sm_v2, fneg(vis2)), vis2);
                        }
                        sm_vis = pcss_out;
                    }

                    // ---- Colored shadow tint (0x2568..0x25b4) ----
                    float3 tint = float3(1.0f, 1.0f, 1.0f);
                    if (col_sm_d < sm_z)
                        tint = tex(e_0_3e0).SampleLevel(samp_1, float2(sm_u, sm_v), 0.0f).xyz;

                    // ---- Cascade distance fade (0x25b4..0x2644) ----
                    cascade_fade_v25 = 1.0f;
                    float fade_add = 0.0f;
                    if (use_cascade_fade)
                    {
                        float min_m = pmin(1.0f, vmin(vmin(c0_m, c1_m), c2_m));
                        if (int(cascade_cnt_f) != 3)
                            min_m = vmin(min_m, c3_m);
                        float f_k = asfloat(0x41855556u);
                        float fa = saturate(fmad(min_m, f_k, -7.0f));
                        cascade_fade_v25 = saturate(fmad(min_m, f_k, -6.0f));
                        fade_add = mul_legacy(fa, fa);
                    }

                    float vis_f = saturate(fadd(fade_add, sm_vis));
                    float vis_s = saturate(fadd(fade_add, 1.0f));
                    csm_col = float3(
                        saturate(fadd(fade_add, tint.x)),
                        saturate(fadd(fade_add, tint.y)),
                        saturate(fadd(fade_add, tint.z)));
                    csm_vis = mul_legacy(vis_s, vis_f);
                }

                out_rgb = csm_col;
                if (used_pcss)
                    post_flags |= 8u;

                // Per-entity smoothstep modulation (0x2664..0x26b4).
                if (has_ent_f0)
                {
                    float ndl = fmad(light_dir.z, norm.z,
                        fmad(light_dir.x, norm.x, mul_legacy(light_dir.y, norm.y)));
                    float t_s = saturate(fmul(5.0f, ndl));
                    float t_ss = saturate(fmad(fneg(mul_legacy(t_s, t_s)), fadd(fmul(-2.0f, t_s), 3.0f), 1.0f));
                    csm_vis = mul_legacy(t_ss, csm_vis);
                }

                out_v8 = (0.0001f < csm_vis) ? mul_legacy(csm_vis, out_v8) : csm_vis;

                // ---- Half-res bilateral shadow/AO blend & contact-shadow setup (0x26cc..0x3120) ----
                if (0.0001f < out_v8)
                {
                    float inv_fade = fsub(1.0f, cascade_fade_v25);
                    float vis_check = out_v8;

                    if (!tile_no_ao)
                    {
                        float ao_base = flag_m78 ? 0.0f : inv_fade;
                        if (flag_s89 == 0u)
                        {
                            // At half resolution a pixel centre maps to (p + .5)/2 - .5.
                            // Its nearest texel has weight 3/4 per axis. The other lies
                            // left/up for even pixels and right/down for odd pixels.
                            // The rotating stencil repeated taps and could switch bit 13
                            // even for static inputs. Reconstruct the four neighbours once;
                            // the upstream shadow rays and PCSS still vary every frame.
                            int2 full = int2(px_u, py_u);
                            int2 c = full >> 1;
                            int2 limit = (int2(target_w, target_h) - 1) >> 1;
                            int2 n = clamp(c + (full & 1) * 2 - 1, int2(0, 0), limit);
                            int3 p0 = int3(c, 0);
                            int3 p1 = int3(n.x, c.y, 0);
                            int3 p2 = int3(c.x, n.y, 0);
                            int3 p3 = int3(n, 0);

                            float hd0 = tex(e_0_6a0).Load(p0).x;
                            float hd1 = tex(e_0_6a0).Load(p1).x;
                            float hd2 = tex(e_0_6a0).Load(p2).x;
                            float hd3 = tex(e_0_6a0).Load(p3).x;

                            uint hs0 = asuint(tex(e_0_6e0).Load(p0).x);
                            uint hs1 = asuint(tex(e_0_6e0).Load(p1).x);
                            uint hs2 = asuint(tex(e_0_6e0).Load(p2).x);
                            uint hs3 = asuint(tex(e_0_6e0).Load(p3).x);

                            // Keep the depth rejection and normalise over surviving taps.
                            float z_a = abs(z_eval);
                            float w0 = (0.075f > abs(fmad(fneg(z_a), rcp_(abs(hd0)), 1.0f))) ? 9.0f : 0.0f;
                            float w1 = (0.075f > abs(fmad(fneg(z_a), rcp_(abs(hd1)), 1.0f))) ? 3.0f : 0.0f;
                            float w2 = (0.075f > abs(fmad(fneg(z_a), rcp_(abs(hd2)), 1.0f))) ? 3.0f : 0.0f;
                            float w3 = (0.075f > abs(fmad(fneg(z_a), rcp_(abs(hd3)), 1.0f))) ? 1.0f : 0.0f;

                            float s0_v = fmul(0.00392156886f, float(hs0 & 0xffu)); s0_v = mul_legacy(s0_v, s0_v);
                            float s1_v = fmul(0.00392156886f, float(hs1 & 0xffu)); s1_v = mul_legacy(s1_v, s1_v);
                            float s2_v = fmul(0.00392156886f, float(hs2 & 0xffu)); s2_v = mul_legacy(s2_v, s2_v);
                            float s3_v = fmul(0.00392156886f, float(hs3 & 0xffu)); s3_v = mul_legacy(s3_v, s3_v);

                            float w_sum = fadd(fadd(fadd(w0, w1), w2), w3);
                            float s_acc = fmad(s3_v, w3, fmad(s2_v, w2, fmad(s0_v, w0, mul_legacy(s1_v, w1))));
                            bool any_b13 = ((hs0 | hs1 | hs2 | hs3) & (1u << 13u)) != 0u;

                            float center_val = any_b13 ? 0.0f : s0_v;
                            float ao_val = (0.0f == w_sum) ? center_val : mul_legacy(s_acc, rcp_(w_sum));
                            ao_base = any_b13 ? ao_val : saturate(fadd(ao_val, ao_base));
                        }
                        else
                        {
                            uint hsc = asuint(tex(e_0_6e0).Load(pix_coord).x);
                            float sc_v = fmul(0.00392156886f, float(hsc & 0xffu));
                            ao_base = saturate(fmad(sc_v, sc_v, ao_base));
                        }
                        vis_check = mul_legacy(ao_base, out_v8);
                        out_v8 = vis_check;
                    }

                    // ---- Contact-shadow setup & march (0x2ab0..0x46b0) ----
                    bool do_contact = (0.0001f < out_v8) || (0.0001f < vis_check);
                    if (do_contact)
                    {
                        float cs_fade = saturate(fadd(fmul(inv_fade, -2.0f), 1.0f));
                        bool st_b3 = (((stencil_y >> 3u) & 1u) == 1u);
                        bool st_lo1 = ((stencil_y & 3u) == 1u);
                        bool fade_zero = (0.0f == cs_fade);
                        bool cs_special = (st_lo1 || st_b3) && fade_zero;

                        uint2 w_120_96 = cbv_at(e_1_120, 96u);
                        float c96_0 = view_float(w_120_96, 0u);
                        float c96_1 = view_float(w_120_96, 1u);
                        float c96_2 = view_float(w_120_96, 2u);
                        float c96_3 = view_float(w_120_96, 3u);
                        bool step2x_m28 = (view_dword(cbv_at(e_1_120, 296u), 0u) != 0u);

                        float3 ray_orig = float3(
                            fmad(c96_3, mul_legacy(norm.x, lin_z), pos_vx),
                            fmad(c96_3, mul_legacy(norm.y, lin_z), pos_vy),
                            fmad(c96_3, mul_legacy(norm.z, lin_z), pos_vz));

                        uint2 w_120_240 = cbv_at(e_1_120, 240u);
                        float cs_v21, cs_v27, cs_v22, cs_v28;
                        if (cs_special)
                        {
                            cs_v21 = view_float(cbv_at(e_1_120, 184u), 0u);
                            cs_v27 = view_float(cbv_at(e_1_120, 152u), 0u);
                            cs_v22 = view_float(w_120_240, 2u);
                            cs_v28 = view_float(cbv_at(e_1_120, 180u), 0u);
                        }
                        else
                        {
                            cs_v21 = fmad(view_float(cbv_at(e_1_120, 116u), 0u), cs_fade, c96_1);
                            cs_v27 = fmad(view_float(cbv_at(e_1_120, 120u), 0u), cs_fade, c96_2);
                            cs_v22 = fmad(view_float(w_120_240, 1u), cs_fade, view_float(w_120_240, 0u));
                            cs_v28 = fmad(view_float(cbv_at(e_1_120, 112u), 0u), cs_fade, c96_0);
                        }

                        if (!fade_zero)
                        {
                            uint2 w_120_256 = cbv_at(e_1_120, 256u);
                            float d0 = view_float(w_120_256, 0u);
                            float d1 = view_float(w_120_256, 1u);
                            float t_d = saturate(mul_legacy(fsub(lin_z, d0), rcp_(fsub(d1, d0))));
                            t_d = mul_legacy(mul_legacy(t_d, t_d), fadd(fmul(-2.0f, t_d), 3.0f));
                            cs_v27 = fmad(fsub(view_float(cbv_at(e_1_120, 272u), 0u), cs_v27), t_d, cs_v27);
                            cs_v28 = fmad(fsub(view_float(w_120_256, 3u), cs_v28), t_d, cs_v28);
                            cs_v22 = fmad(t_d, fsub(view_float(w_120_256, 2u), cs_v22), cs_v22);
                        }

                        float cs_v26_op = asfloat(0x3f666666u);
                        if (!st_b3)
                            cs_v26_op = view_float(cbv_at(e_1_120, 276u), 0u);

                        bool do_geo_off = (((stencil_y >> 6u) & 1u) == 1u) || cs_special
                            || (has_sub_m0 && ((mat_flags & 0xc20u) == 0u) && (stencil_lo != 5u));
                        if (do_geo_off)
                        {
                            float gdot = fmad(geo_n.z, norm.z,
                                fmad(geo_n.x, norm.x, mul_legacy(geo_n.y, norm.y)));
                            float g2 = mul_legacy(gdot, gdot);
                            float off_k = mul_legacy(
                                saturate(fmad(fneg(g2), g2, 1.0f)),
                                fmad(0.005f, jitter, asfloat(0x3ba3d70au)));
                            ray_orig = float3(
                                fmad(off_k, geo_n.x, ray_orig.x),
                                fmad(off_k, geo_n.y, ray_orig.y),
                                fmad(off_k, geo_n.z, ray_orig.z));
                        }

                        float z_len = mul_legacy(vmax(lin_z, cs_special ? asfloat(0x3ecccccdu) : 2.5f), cs_v28);
                        float cs_v13_op = sqrt_(cs_v27);
                        uint  cs_flags_base = view_dword(cbv_at(e_1_120, 252u), 0u);
                        float ray_len;
                        uint  cs_flags;
                        if (fade_zero)
                        {
                            ray_len = vmin(cs_special ? asfloat(0x3e4ccccdu) : 8.0f, z_len);
                            cs_flags = cs_flags_base;
                        }
                        else
                        {
                            ray_len = fmad(fmad(z_len, fmad(0.65f, cs_fade, 1.0f), -8.0f), cs_fade, 8.0f);
                            cs_flags = (cs_fade > jitter) ? (cs_flags_base & 0xffffffefu) : cs_flags_base;
                        }

                        float ndotl_cs = fmad(light_dir.z, norm.z,
                            fmad(light_dir.x, norm.x, mul_legacy(light_dir.y, norm.y)));
                        float v10_fade = (-0.0f > ndotl_cs) ? 1.0f : 0.0f;
                        float v11_fade = asfloat(0x3c4ccccdu);
                        if (!cs_special && ((stencil_lo + 0xfffffffdu) > 1u))
                            v11_fade = view_float(cbv_at(e_1_120, 156u), 0u);

                        // Project ray start and ray end into screen space (0x2f18..0x30a0).
                        float3 ray_end = float3(
                            fsub(ray_orig.x, mul_legacy(light_dir.x, ray_len)),
                            fsub(ray_orig.y, mul_legacy(light_dir.y, ray_len)),
                            fsub(ray_orig.z, mul_legacy(light_dir.z, ray_len)));

                        float step_scale = cs_special ? asfloat(0x3f933333u) : 1.25f;
                        float inv_steps = rcp_(cs_special ? 6.0f : 32.0f);
                        float step_mult = step2x_m28 ? 2.0f : 1.0f;
                        bool  cs_b2 = (((cs_flags >> 2u) & 1u) == 1u);
                        bool  cs_b9 = (((cs_flags >> 9u) & 1u) == 1u);

                        uint2 w_vp = cbv_at(e_1_120, 496u);
                        float clip_w = fadd(view_float(w_vp, 15u),
                            fmad(view_float(w_vp, 11u), ray_end.z,
                            fmad(view_float(w_vp, 7u),  ray_end.y,
                                 mul_legacy(view_float(w_vp, 3u), ray_end.x))));
                        float clip_y = fsub(fneg(view_float(w_vp, 13u)),
                            fmad(view_float(w_vp, 9u),  ray_end.z,
                            fmad(view_float(w_vp, 5u),  ray_end.y,
                                 mul_legacy(view_float(w_vp, 1u), ray_end.x))));
                        float clip_x = fadd(view_float(w_vp, 12u),
                            fmad(view_float(w_vp, 8u),  ray_end.z,
                            fmad(view_float(w_vp, 4u),  ray_end.y,
                                 mul_legacy(view_float(w_vp, 0u), ray_end.x))));
                        float clip_z = fadd(view_float(w_vp, 14u),
                            fmad(view_float(w_vp, 10u), ray_end.z,
                            fmad(view_float(w_vp, 6u),  ray_end.y,
                                 mul_legacy(view_float(w_vp, 2u), ray_end.x))));

                        float inv_cw = rcp_(clip_w);
                        float end_u = mul_legacy(fmul(fadd(clip_x, clip_w), 0.5f), inv_cw);
                        float end_v = mul_legacy(fmul(fadd(clip_y, clip_w), 0.5f), inv_cw);
                        float end_z = mul_legacy(clip_z, inv_cw);

                        uint2 w_z0 = cbv_at(e_1_100, 360u);
                        uint2 w_z1 = cbv_at(e_1_100, 376u);
                        uint2 w_z2 = cbv_at(e_1_100, 392u);
                        uint2 w_z3 = cbv_at(e_1_100, 408u);
                        float start_zw = fadd(view_float(w_z3, 1u),
                            fmad(view_float(w_z2, 1u), ray_orig.z,
                            fmad(view_float(w_z1, 1u), ray_orig.y,
                                 mul_legacy(view_float(w_z0, 1u), ray_orig.x))));
                        float start_zn = fadd(view_float(w_z3, 0u),
                            fmad(view_float(w_z2, 0u), ray_orig.z,
                            fmad(view_float(w_z1, 0u), ray_orig.y,
                                 mul_legacy(view_float(w_z0, 0u), ray_orig.x))));
                        float inv_szw = rcp_(start_zw);
                        float start_z = mul_legacy(start_zn, inv_szw);

                        float du_step = mul_legacy(fmad(fmul(fadd(clip_x, clip_w), 0.5f), inv_cw, fneg(uv_x)), inv_steps);
                        float dv_step = mul_legacy(fmad(fmul(fadd(clip_y, clip_w), 0.5f), inv_cw, fneg(uv_y)), inv_steps);
                        float dz_step = mul_legacy(fmad(inv_szw, fneg(start_zn), end_z), inv_steps);

                        float pix_dx = mul_legacy(target_w, du_step);
                        float pix_dy = mul_legacy(target_h, dv_step);
                        float pix_inv = rsq_(fmad(pix_dx, pix_dx, mul_legacy(pix_dy, pix_dy)));

                        float pos_u = fmad(mul_legacy(du_step, step_mult), pix_inv, uv_x);
                        float pos_v = fmad(mul_legacy(dv_step, step_mult), pix_inv, uv_y);
                        float pos_z = fmad(mul_legacy(dz_step, step_mult), pix_inv, start_z);

                        float thick_scale = 1.0f;
                        bool  use_rel_test = true;
                        if (cs_b9)
                        {
                            float dz_end = fsub(end_z, pos_z);
                            thick_scale = vmax(abs(dz_end), fsub(pos_z, dz_end));
                            use_rel_test = false;
                        }

                        uint  heap_off = view_dword(cbv_at(e_0_880, 536u), 0u) << 5u;
                        float neg_rel_bias = cs_b2 ? cs_v22 : cs_v21;
                        float pos_opacity  = cs_b2 ? cs_v26_op : cs_v13_op;
                        bool  mode1 = ((cs_flags & 0x20u) != 0u);
                        bool  allow_pos_tail = (!mode1) && ((cs_flags & 0x10u) == 0u);

                        // Pre-barrier contact-shadow march: steps 0..3 (identical in Mode 0 & Mode 1).
                        float step_u = du_step;
                        float step_v = dv_step;
                        float step_z = dz_step;
                        float step_t = inv_steps;
                        float acc = 1.0f;

                        [loop]
                        for (uint step = 0u; step < 4u; ++step)
                        {
                            if (step > 0u)
                            {
                                pos_u = fadd(pos_u, step_u);
                                pos_v = fadd(pos_v, step_v);
                                pos_z = fadd(pos_z, step_z);
                                step_u = fmul(step_u, step_scale);
                                step_v = fmul(step_v, step_scale);
                                step_z = fmul(step_z, step_scale);
                                step_t = fmul(step_t, step_scale);
                            }
                            float su = fmad(step_u, jitter, pos_u);
                            float sv = fmad(step_v, jitter, pos_v);
                            float sz = fmad(step_z, jitter, pos_z);
                            float samp = heap_tex(heap_off).SampleLevel(samp_4, float2(su, sv), 0.0f).x;
                            float contrib = eval_contact_step(
                                samp, sz, step_t, thick_scale, s55_zbias,
                                cs_v13_op, pos_opacity, neg_rel_bias, cs_v21,
                                false, false, use_rel_test);
                            acc = (step == 0u) ? contrib : mul_legacy(acc, contrib);
                        }

                        // Mode 1 probe (0x3f70) + console-wave exchange mark into wave_flags[wave_slot].
                        if (mode1)
                        {
                            float eu = fadd(pos_u, step_u);
                            float ev = fadd(pos_v, step_v);
                            float pu = fmad(fsub(end_u, eu), jitter, eu);
                            float pv = fmad(fsub(end_v, ev), jitter, ev);
                            float probe_d = tex(e_0_540).SampleLevel(samp_4, float2(pu, pv), 0.0f).x;
                            if (0.0f > probe_d)
                                InterlockedOr(wave_flags[wave_slot], 1u);
                        }

                        // Save state for post-barrier continuation (steps 4..11).
                        post_flags |= 2u
                            | (use_rel_test ? 4u : 0u)
                            | (mode1 ? 16u : 0u)
                            | (allow_pos_tail ? 32u : 0u)
                            | (wave_slot << 6u);
                        cs_acc = acc;
                        cs_pos_u = pos_u; cs_pos_v = pos_v; cs_pos_z = pos_z;
                        cs_step_u = step_u; cs_step_v = step_v; cs_step_z = step_z; cs_step_t = step_t;
                        cs_scale = step_scale; cs_jitter = jitter; cs_thick_scale = thick_scale;
                        cs_neg_op = cs_v13_op; cs_pos_op = pos_opacity;
                        cs_neg_bias = neg_rel_bias; cs_pos_bias = cs_v21;
                        cs_depth_v2 = lin_z; cs_v10_fade = v10_fade; cs_v11_fade = v11_fade;
                    }
                }
            }
        }
    }

    // Barrier 2: threadgroup-uniform sync for both Path A (wave_flags[0..3]) and Path B (wave_flags[4..7]).
    GroupMemoryBarrierWithGroupSync();

    // Post-barrier contact-shadow tail (steps 4..11) + combine (0x3f88..0x46b0).
    if ((post_flags & 2u) != 0u)
    {
        float acc = cs_acc;
        bool mode1 = ((post_flags & 16u) != 0u);
        uint wave_slot = (post_flags >> 6u) & 7u;
        bool do_tail = !mode1 || (wave_flags[wave_slot] != 0u);
        if (do_tail)
        {
            float s55_zbias = view_float(cbv_at(e_1_120, 48u), 3u);
            uint  heap_off = view_dword(cbv_at(e_0_880, 536u), 0u) << 5u;
            bool  use_rel_test = ((post_flags & 4u) != 0u);
            bool  allow_pos_tail = ((post_flags & 32u) != 0u);
            float pos_u = cs_pos_u, pos_v = cs_pos_v, pos_z = cs_pos_z;
            float step_u = cs_step_u, step_v = cs_step_v, step_z = cs_step_z, step_t = cs_step_t;

            [loop]
            for (uint step = 4u; step < 12u; ++step)
            {
                pos_u = fadd(pos_u, step_u);
                pos_v = fadd(pos_v, step_v);
                pos_z = fadd(pos_z, step_z);
                step_u = fmul(step_u, cs_scale);
                step_v = fmul(step_v, cs_scale);
                step_z = fmul(step_z, cs_scale);
                step_t = fmul(step_t, cs_scale);
                float su = fmad(step_u, cs_jitter, pos_u);
                float sv = fmad(step_v, cs_jitter, pos_v);
                float sz = fmad(step_z, cs_jitter, pos_z);
                float samp = heap_tex(heap_off).SampleLevel(samp_4, float2(su, sv), 0.0f).x;
                float contrib = eval_contact_step(
                    samp, sz, step_t, cs_thick_scale, s55_zbias,
                    cs_neg_op, cs_pos_op, cs_neg_bias, cs_pos_bias,
                    true, allow_pos_tail, use_rel_test);
                acc = mul_legacy(acc, contrib);
            }
        }

        float cs_k = fmad(fadd(-1.0f, acc), cs_v10_fade, 1.0f);
        float cs_d = saturate(mul_legacy(cs_v11_fade, cs_depth_v2));
        float cs_vis = saturate(fmad(fsub(acc, cs_k), cs_d, cs_k));
        out_v8 = mul_legacy(cs_vis, out_v8);
    }

    // Shadow ambient lift blend (0x46b4..0x46ec / 0x7d3c..0x7d74).
    if ((post_flags & 1u) != 0u)
    {
        float lift = view_float(cbv_at(e_1_120, 88u), 0u);
        out_v8    = fmad(lift, fsub(1.0f, out_v8),    out_v8);
        out_rgb.x = fmad(lift, fsub(1.0f, out_rgb.x), out_rgb.x);
        out_rgb.y = fmad(lift, fsub(1.0f, out_rgb.y), out_rgb.y);
        out_rgb.z = fmad(lift, fsub(1.0f, out_rgb.z), out_rgb.z);
    }

    // Output stores (0x7d78..0x7db8).
    bool mark = false;
    if (in_bounds)
    {
        float s_sqrt = sqrt_(out_v8);
        mark = ((post_flags & 8u) != 0u);
        rwtex(e_0_7e0)[uint2(px, py)] = float4(s_sqrt, s_sqrt, s_sqrt, s_sqrt);
        rwtex(e_0_7c0)[uint2(px, py)] = float4(out_rgb.x, out_rgb.y, out_rgb.z, out_rgb.x);
    }

    // ---- 0x7d9c-0x7e68: Set tile flag bit 14 if any pixel in the wave had the PCSS mark (-1) ----
    if (WaveActiveAnyTrue(mark) && WaveIsFirstLane())
    {
        uint2 wh = raw_const(e_1_80, sh_1_80, 0x44u);
        uint nx = (uint(asfloat(view_dword(wh, 0u))) + 15u) >> 4u;
        uint ny = (uint(asfloat(view_dword(wh, 1u))) + 15u) >> 4u;
        uint i = (nx * (tile_y >> 4u) + (tile_x >> 4u)) + ((ny * nx) << 1u);
        mark_tile(e_0_780, i); // 0x7e44-0x7e68: atomic masked update of the packed R32_UINT word.
    }
}
