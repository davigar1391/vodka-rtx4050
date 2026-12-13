// 940c2635dc1312f4, compute: Screen-Space Radiance Probe GI sampling - SSS/translucent tile pass
// (tile list 1: reservoir resampling, L2 SH irradiance with bent-normal cone clamping,
//  material/SSS translucency decode + back-lit RGB9E5 probe radiance, distant sky fallback,
//  and octahedral specular probes).
// #1 non-replaced every-frame compute shader (0.243 ms avg / 0.458 ms max, 28/33 windows).
//
// Interface (matches translation 1:1):
// - b0, space0: UserData (8 dwords): ud[1].x = tab0, ud[1].y = tab1, ud[1].z = USER_GROUP_BASE (Other(260))
// - t252, space1: descriptor table slot lists
// - t253, space1: per-slot raw buffer view byte shifts
// - s0, s1, space0: immediate static samplers
// - ResourceDescriptorHeap: CBVs, raw SRVs, Buffer<float4>, Texture2D<float4>, RWTexture2D<float4>
//
// Optimizations vs translated DXIL (3,889 IR insts, 124 raw loads, 51 tex ops, 215 selects, 300 branches):
// - Native [WaveSize(32)] [numthreads(8, 4, 1)] (1 exact Ampere wave per thread group).
// - Collapses 27-branch matId flag switch + 50-block SSS decode tree (~950 IR insts) into 2 bitmask checks
//   + lazy matId==19 profile fetch; eliminates dead matId 21/22/29 path (tab0+384 bitmask buffer, env+1500,
//   and 4 dead SSS profile loads).
// - Collapses 3x duplicated probe-grid reservoir loops (~900 IR insts) into a single unified 6-pass loop
//   with loop-invariant grid/depth/shift terms hoisted outside.
// - Collapses 3x duplicated 27-FMad L2 SH evaluators (~600 IR insts) into a single unified [loop] evaluator.
// - Collapses 5x unrolled translucent RGB9E5 probe fetches into one compact [loop] (skipped if transTint==0).
// - Collapses 2x duplicated octahedral specular probe atlas samplers into one [loop] sharing the probe
//   tangent basis, tile coordinates, and atlas metadata.
// - Coalesces tab1/tab0 descriptor table loads and buffer loads (camBuf, giBuf, envBuf, cbMain, probeBuf).

cbuffer UserData : register(b0, space0)
{
    uint4 ud[2];
};

ByteAddressBuffer t_tables : register(t252, space1);
ByteAddressBuffer t_shifts : register(t253, space1);

SamplerState s0 : register(s0, space0);
SamplerState s1 : register(s1, space0);

static const uint VIEW_TITLE_LIMIT = 606782u;
static const uint HEAP_VIEW_SLOT   = 606783u;
static const uint NULL_VIEW_SLOT   = 999999u;
static const uint SHIFT_MAX_SLOT   = 2097151u;
static const uint RAW_MAX_OFFSET   = 2147483584u;
static const uint BUF_MAX_INDEX    = 134217727u;

static const float INV_PI      = 0.318309873f;
static const float THREE_BY_PI = 0.954929531f;

uint table_word_at(uint table_dw_base, uint entry_byte_off)
{
    return t_tables.Load(table_dw_base + (entry_byte_off >> 3u));
}

ByteAddressBuffer open_cbv_word(uint w, out uint base_off)
{
    bool hi = (w >> 31u) != 0u;
    base_off = select(hi, w << 4u, 0u);
    uint slot = min(select(hi, HEAP_VIEW_SLOT, w), NULL_VIEW_SLOT);
    ByteAddressBuffer buf = ResourceDescriptorHeap[slot];
    return buf;
}

ByteAddressBuffer open_raw_word(uint w, out uint base_off)
{
    bool hi = (w >> 31u) != 0u;
    uint sh = t_shifts.Load(min(w, SHIFT_MAX_SLOT) << 2u);
    base_off = select(hi, w << 4u, sh);
    uint slot = min(select(hi, HEAP_VIEW_SLOT, w), NULL_VIEW_SLOT);
    ByteAddressBuffer buf = ResourceDescriptorHeap[slot];
    return buf;
}

uint raw_off(uint base_off, uint off)
{
    uint sum = base_off + off;
    return min(select(sum < base_off, off, sum), RAW_MAX_OFFSET);
}

float3 decode_oct24(float3 rgb)
{
    uint3 n8 = uint3(255.0f * rgb);
    uint n24 = n8.x | (n8.y << 8u) | (n8.z << 16u);
    float2 e = mad(0.000488400517f, float2(n24 & 4095u, (n24 >> 12u) & 4095u), -1.0f);
    float nz = 1.0f - abs(e.x) - abs(e.y);
    float t  = saturate(-nz);
    float2 xy = e + select(e >= 0.0f, -t, t);
    return normalize(float3(xy, nz));
}

float3 decode_norm8x3(uint w)
{
    float3 n = mad(0.00784313772f, float3(w & 255u, (w >> 8u) & 255u, (w >> 16u) & 255u), -1.0f);
    return normalize(n);
}

float3 reconstruct_ray(float2 ndc, float4 cam8, float4 cam24, float3 cam40)
{
    return float3(
        mad(cam8.z,  ndc.x, mad(cam8.w,  ndc.y, cam24.x)),
        mad(cam24.y, ndc.x, mad(cam24.z, ndc.y, cam24.w)),
        mad(cam40.x, ndc.x, mad(cam40.y, ndc.y, cam40.z)));
}

uint pack_rgb9e5(float3 rgb)
{
    float3 c = min(max(rgb, 0.0f), 65408.0f);
    float maxC = max(1.52587891e-05f, max(c.x, max(c.y, c.z)));
    uint e = (asuint(maxC) + 125845504u) & 2139095040u;
    float bias = asfloat(e);
    uint r = asuint(bias + c.x) & 511u;
    uint g = asuint(bias + c.y);
    uint b = asuint(bias + c.z);
    return ((e << 4u) + 268435456u) | (b << 18u) | (g << 9u) | r;
}

float3 unpack_rgb9e5(uint w)
{
    float scale = exp2((float)((int)(w >> 27u) - 24));
    return float3(w & 511u, (w >> 9u) & 511u, (w >> 18u) & 511u) * scale;
}

float hash24_to_unit(uint seed)
{
    uint h = seed & 16777215u;
    h = h * 12616645u + 1013904223u;
    h ^= (h >> 12u);
    h = (h & 16777215u) * 12616645u + 1289706101u;
    h ^= (h >> 12u);
    h = (h & 16777215u) * 12616645u + 1640531513u;
    h = (h & 16777215u) ^ (h >> 12u);
    return (float)h * 5.96046448e-08f;
}

struct SHBasis
{
    float b0, b1, b2, b3, b4, b5, b6, b7, b8;
};

float3 eval_probe_sh(ByteAddressBuffer shBuf, uint shBase, int probeIdx, SHBasis b)
{
    uint elemOff = asuint(probeIdx) * 56u;
    uint4 u0 = shBuf.Load4(raw_off(shBase, elemOff));
    uint4 u1 = shBuf.Load4(raw_off(shBase, elemOff + 16u));
    uint4 u2 = shBuf.Load4(raw_off(shBase, elemOff + 32u));
    uint2 u3 = shBuf.Load2(raw_off(shBase, elemOff + 48u));

    float3 r0 = float3(f16tof32(u0.x),        f16tof32(u0.x >> 16u), f16tof32(u0.y));
    float3 r1 = float3(f16tof32(u0.y >> 16u), f16tof32(u0.w >> 16u), f16tof32(u1.y >> 16u));
    float3 r2 = float3(f16tof32(u0.z),        f16tof32(u0.z >> 16u), f16tof32(u0.w));
    float3 r3 = float3(f16tof32(u1.x),        f16tof32(u1.x >> 16u), f16tof32(u1.y));
    float3 r4 = float3(f16tof32(u1.z),        f16tof32(u1.z >> 16u), f16tof32(u1.w));
    float3 r5 = float3(f16tof32(u2.x),        f16tof32(u2.x >> 16u), f16tof32(u2.y));
    float3 r6 = float3(f16tof32(u2.z),        f16tof32(u2.z >> 16u), f16tof32(u2.w));
    float3 r7 = float3(f16tof32(u1.w >> 16u), f16tof32(u2.y >> 16u), f16tof32(u2.w >> 16u));
    float3 r8 = float3(f16tof32(u3.x),        f16tof32(u3.x >> 16u), f16tof32(u3.y));

    float3 acc = r0 * b.b0;
    acc = mad(r1, b.b1, acc);
    acc = mad(r2, b.b2, acc);
    acc = mad(r3, b.b3, acc);
    acc = mad(r4, b.b4, acc);
    acc = mad(r5, b.b5, acc);
    acc = mad(r6, b.b6, acc);
    acc = mad(r7, b.b7, acc);
    acc = mad(r8, b.b8, acc);
    return max(0.0f, acc);
}

[WaveSize(32)]
[numthreads(8, 4, 1)]
void main(uint3 gid : SV_GroupID, uint3 gtid : SV_GroupThreadID)
{
    const uint groupId = gid.x + ud[1].z;
    const uint t0Base  = (ud[1].x >> 5u) << 2u;
    const uint t1Base  = (ud[1].y >> 5u) << 2u;

    // 1. Load main CBV, full-res viewport dimensions, and resolve tile list 1 pixel coordinate.
    uint4 tab1_000 = t_tables.Load4(t1Base); // +0 probeColorBuf, +32 tileListBuf, +64 unused, +96 camBuf
    uint camBase;
    ByteAddressBuffer camBuf = open_raw_word(tab1_000.w, camBase);
    float4 cam68 = asfloat(camBuf.Load4(raw_off(camBase, 68u)));

    uint cbMainBase;
    ByteAddressBuffer cbMain = open_cbv_word(table_word_at(t1Base, 576u), cbMainBase);
    uint4 cbMain496 = cbMain.Load4(min(cbMainBase + 496u, RAW_MAX_OFFSET));
    const int   maxLayers        = asint(cbMain496.y);
    const uint  checkerboardMode = cbMain496.z;
    const float bentPowDefault   = asfloat(cbMain496.w);

    uint tilesW = ((uint)cam68.x + 15u) >> 4u;
    uint tilesH = ((uint)cam68.y + 15u) >> 4u;
    uint shiftAmt = select(checkerboardMode != 0u, 2u, 3u);
    uint maskAmt  = select(checkerboardMode != 0u, 2u, 6u);
    uint tileIdx  = tilesW * tilesH + (groupId >> shiftAmt);

    Buffer<float4> tileListBuf = ResourceDescriptorHeap[min(tab1_000.y, NULL_VIEW_SLOT)];
    uint tileWord = WaveReadLaneFirst(asuint(tileListBuf[min(tileIdx, BUF_MAX_INDEX)].x));

    uint localX = ((groupId << 3u) & 8u) + gtid.x;
    uint localY = ((groupId & maskAmt) << 1u) + gtid.y;
    uint pixX   = (tileWord & 65535u) + localX;
    uint pixY   = (tileWord >> 16u) + select(checkerboardMode != 0u, ((tileWord + localX) & 1u) + (localY << 1u), localY);
    const uint2 pix = uint2(pixX, pixY);

    float4 screenParams = asfloat(cbMain.Load4(min(cbMainBase + 16u, RAW_MAX_OFFSET)));
    if (((float)pixX > screenParams.x - 1.0f) | ((float)pixY > screenParams.y - 1.0f))
    {
        return;
    }

    uint2 cbMain32zw = cbMain.Load2(min(cbMainBase + 40u, RAW_MAX_OFFSET)); // +32 .zw
    const uint frameIndex = cbMain32zw.x;
    const uint packFlag   = cbMain32zw.y;

    // 2. Depth == 0 or optional 16x16 tile skip mask -> unified early clear.
    Texture2D<float4> depthTex = ResourceDescriptorHeap[min(table_word_at(t0Base, 2752u), NULL_VIEW_SLOT)];
    float depth = depthTex.Load(int3(pix, 0)).x;

    uint cbTileBase = 0u;
    uint cbTileWord = 0u;
    bool doClear = (depth == 0.0f);
    if (!doClear)
    {
        cbTileWord = table_word_at(t0Base, 3936u);
        ByteAddressBuffer cbTileCheck = open_cbv_word(cbTileWord, cbTileBase);
        uint2 tileEnable = cbTileCheck.Load2(min(cbTileBase + 2520u, RAW_MAX_OFFSET)); // +2512 .zw
        if ((tileEnable.x != 0u) & (tileEnable.y != 0u))
        {
            Texture2D<float4> tileMaskTex = ResourceDescriptorHeap[min(table_word_at(t0Base, 1792u), NULL_VIEW_SLOT)];
            doClear = (asuint(tileMaskTex.Load(int3(pix >> 4u, 0)).x) != 0u);
        }
    }

    uint4 tab1_448 = t_tables.Load4(t1Base + 56u); // +448 outDiffU, +480 outDiffP, +512 outHalf, +544 cbCam
    if (doClear)
    {
        if (packFlag != 0u)
        {
            RWTexture2D<float4> outDiffP = ResourceDescriptorHeap[min(tab1_448.y, NULL_VIEW_SLOT)];
            outDiffP[pix] = 0.0f;
        }
        else
        {
            RWTexture2D<float4> outDiffU = ResourceDescriptorHeap[min(tab1_448.x, NULL_VIEW_SLOT)];
            outDiffU[pix] = 0.0f;
        }
        return;
    }

    ByteAddressBuffer cbTile = open_cbv_word(cbTileWord, cbTileBase);

    // 3. Reconstruct camera ray, full-res depth, world position, and G-buffer flags.
    uint2 tab1_128 = t_tables.Load2(t1Base + 16u); // +128 transProbeBuf, +160 gbufNormRoughTex
    uint4 tab1_320 = t_tables.Load4(t1Base + 40u); // +320 gbufSpecNorm, +352 outMeta, +384 outSpec1, +416 outSpec2
    const float2 uv = saturate((float2(pix) + 0.5f) * screenParams.zw);

    float4 cam8  = asfloat(camBuf.Load4(raw_off(camBase, 8u)));
    float4 cam24 = asfloat(camBuf.Load4(raw_off(camBase, 24u)));
    float3 cam40 = asfloat(camBuf.Load3(raw_off(camBase, 40u)));

    float2 fullPixF = cam68.xy * uv;
    uint2  fullPix  = uint2(fullPixF);
    float2 fullNdc  = float2(
        mad(cam68.z + cam68.z, (float)fullPix.x + 0.5f, -1.0f),
        mad(-(cam68.w + cam68.w), (float)fullPix.y + 0.5f, 1.0f));
    float3 rayDir  = reconstruct_ray(fullNdc, cam8, cam24, cam40);
    float3 viewDir = normalize(rayDir);

    uint3 tab0_2944 = t_tables.Load4(t0Base + 368u).xzw; // +2944 skyMapTex, +3008 altDepthTex, +3040 gbufETex
    bool useAltDepth = (cbMain.Load(min(cbMainBase + 324u, RAW_MAX_OFFSET)) & 1u) != 0u;
    Texture2D<float4> altDepthTex = ResourceDescriptorHeap[min(tab0_2944.y, NULL_VIEW_SLOT)];
    float fullDepth = useAltDepth
        ? abs(altDepthTex.Load(int3(fullPix, 0)).x)
        : depthTex.Load(int3(fullPix, 0)).x;

    float linearZ    = cam8.x / ((cam8.y + 1.0f) - fullDepth);
    float invLinearZ = 1.0f / linearZ;
    float3 posRel    = rayDir * linearZ;

    uint cbCamBase;
    ByteAddressBuffer cbCam = open_cbv_word(tab1_448.w, cbCamBase);
    float3 camNegPos = asfloat(cbCam.Load3(min(cbCamBase + 192u, RAW_MAX_OFFSET)));
    float3 worldPos  = posRel - camNegPos;

    // 4. Compact material/SSS translucency decode (verified bit-exact across all 32 matIds).
    uint4 tab0_896 = t_tables.Load4(t0Base + 112u); // +896 giBuf, +992 envBuf
    uint envBase, giBase;
    ByteAddressBuffer giBuf  = open_raw_word(tab0_896.x, giBase);
    ByteAddressBuffer envBuf = open_raw_word(tab0_896.w, envBase);

    uint2 tab0_2496 = t_tables.Load2(t0Base + 312u); // +2496 gbufDTex, +2528 probeAtlasTex
    Texture2D<float4> gbufMatTex = ResourceDescriptorHeap[min(table_word_at(t0Base, 1856u), NULL_VIEW_SLOT)];
    uint  gbufMatY    = asuint(gbufMatTex.Load(int3(fullPix, 0)).y);
    bool  isFoliage   = ((gbufMatY >> 3u) & 1u) != 0u;
    float foliageMask = select(isFoliage, 1.0f, 0.0f);

    bool   hasTrans  = false;
    bool   isSub3    = false;
    float  sssThick  = 0.0f;
    float3 transTint = 0.0f;

    if (((gbufMatY & 3u) != 1u) & ((gbufMatY & 7u) != 4u))
    {
        Texture2D<float4> gbufCTex = ResourceDescriptorHeap[min(table_word_at(t0Base, 2240u), NULL_VIEW_SLOT)];
        Texture2D<float4> gbufDTex = ResourceDescriptorHeap[min(tab0_2496.x, NULL_VIEW_SLOT)];
        uint  matId  = ((uint)(255.0f * gbufCTex.Load(int3(fullPix, 0)).w)) & 31u;
        float gbufDw = gbufDTex.Load(int3(fullPix, 0)).w;

        [branch]
        if (matId == 19u)
        {
            hasTrans = true;
            sssThick = gbufDw;
            Texture2D<float4> gbufExtraTex = ResourceDescriptorHeap[min(table_word_at(t0Base, 3616u), NULL_VIEW_SLOT)];
            float2 extraZW = gbufExtraTex.Load(int3(fullPix, 0)).zw;
            uint val16 = ((uint)(255.0f * extraZW.y) << 8u) + (uint)(255.0f * extraZW.x);
            uint profIdx = envBuf.Load(raw_off(envBase, select(val16 > 32767u, 1504u, 1508u)));

            uint sssBase;
            ByteAddressBuffer sssBuf = open_raw_word(table_word_at(t0Base, 1632u), sssBase);
            uint profOff = profIdx * 48u;
            float3 sssRGB = asfloat(sssBuf.Load3(raw_off(sssBase, profOff + 16u))) * 0.00100000005f;
            if (any(sssRGB > 0.0f))
            {
                float3 p36 = asfloat(sssBuf.Load3(raw_off(sssBase, profOff + 36u)));
                float d = lerp(p36.y, p36.z, exp2(p36.x * log2(1.0f - sssThick)));
                float3 e = exp2((-0.48089835f * d) / max(9.99999975e-05f, sssRGB));
                transTint = (0.25f * e * mad(e, e, 3.0f)) * THREE_BY_PI;
            }
        }
        else
        {
            uint matBit = 1u << matId;
            bool alwaysTrans = (matBit & 0x181400A0u) != 0u; // matId in {5, 7, 18, 20, 27, 28}
            bool condTrans   = ((matBit & 0x0000181Cu) != 0u) & (gbufDw > 0.0f); // matId in {2, 3, 4, 11, 12}
            hasTrans = alwaysTrans | condTrans;
            if (hasTrans)
            {
                bool doScalar = (matId == 5u) | (matId == 27u) | (gbufDw > 0.0f);
                if (doScalar)
                {
                    Texture2D<float4> gbufETex = ResourceDescriptorHeap[min(tab0_2944.z, NULL_VIEW_SLOT)];
                    float oneMinusEy = 1.0f - gbufETex.Load(int3(fullPix, 0)).y;
                    float thickIn = select(
                        matId == 27u,
                        (float)(((uint)(255.0f * gbufDw) >> 4u) & 15u) * 0.0666666701f,
                        gbufDw);
                    sssThick = saturate(oneMinusEy * thickIn);
                    float s = 0.200000003f * sssThick;
                    if (s > 0.0f)
                    {
                        float a = saturate(sssThick + sssThick);
                        float e = exp2(mad(a * a, 0.0913706869f, -0.0961796716f) / max(9.99999975e-05f, s));
                        float v = (0.25f * e * mad(e, e, 3.0f)) * THREE_BY_PI;
                        transTint = v.xxx;
                    }
                }
            }
        }
        isSub3 = hasTrans & ((gbufMatY & 7u) == 3u);
    }

    // 5. Decode G-buffer normal/roughness, heightfield tint, blue noise, and jittered probe grid pos.
    Texture2D<float4> gbufNormRoughTex = ResourceDescriptorHeap[min(tab1_128.y, NULL_VIEW_SLOT)];
    float4 normRough = gbufNormRoughTex.Load(int3(pix, 0));
    float3 N = decode_oct24(normRough.xyz);
    float  roughLin = (float)(((uint)(255.0f * normRough.w)) & 127u) * 0.00787401572f;
    float  roughSq  = max(0.00100000005f, roughLin * roughLin);

    float  hfMinZ = asfloat(envBuf.Load(raw_off(envBase, 1744u)));
    float3 hfP0   = asfloat(envBuf.Load3(raw_off(envBase, 1756u))); // maxZ, scaleX, scaleY
    float2 hfBias = asfloat(envBuf.Load2(raw_off(envBase, 1772u)));

    uint3 gridMeta = giBuf.Load3(raw_off(giBase, 1796u)); // gridW, gridH, cellSize
    const uint  gridW     = gridMeta.x;
    const uint  gridH     = gridMeta.y;
    const float cellSizeF = (float)gridMeta.z;

    float4 gi1944 = asfloat(giBuf.Load4(raw_off(giBase, 1944u))); // fogSlope, fogBias, hfFadeRange, hfStrength
    float4 gi1960 = asfloat(giBuf.Load4(raw_off(giBase, 1960u))); // tintA.rgb, tintB.r
    float4 gi1976 = asfloat(giBuf.Load4(raw_off(giBase, 1976u))); // tintB.g, tintB.b, unused, hfHeightBias

    float2 hfUV = mad(hfP0.yz, worldPos.xy, hfBias);
    Texture2D<float4> hfTexA = ResourceDescriptorHeap[min(table_word_at(t0Base, 1664u), NULL_VIEW_SLOT)];
    Texture2D<float4> hfTexB = ResourceDescriptorHeap[min(table_word_at(t0Base, 3424u), NULL_VIEW_SLOT)];
    float hfTex0 = hfTexA.SampleLevel(s0, hfUV, 0.0f).x;
    float hfTex1 = hfTexB.SampleLevel(s0, hfUV, 0.0f).x;

    float invHfRange = 1.0f / gi1944.z;
    invHfRange = select(isinf(invHfRange), abs(invHfRange), invHfRange);
    float hfDelta = mad(-(hfP0.x - hfMinZ), hfTex0, worldPos.z - hfMinZ) - gi1976.w;
    float tHeight = saturate(mad(-gi1944.z, hfTex1, hfDelta) * invHfRange);
    float tDist   = max(0.0f, (1.0f - foliageMask) - saturate(mad(linearZ, gi1944.x, gi1944.y)));
    float3 tintC  = lerp(gi1960.xyz, float3(gi1960.w, gi1976.xy), tDist);
    float  tMask  = saturate(hfTex1 * gi1944.w);
    float3 hfTint = lerp(1.0f, tintC, tMask * (1.0f - tHeight));

    uint3 tab0_1472 = t_tables.Load3(t0Base + 184u); // +1472 probeAgeBuf, +1536 noiseBuf
    Buffer<float4> noiseBuf = ResourceDescriptorHeap[min(tab0_1472.z, NULL_VIEW_SLOT)];
    uint noiseIdx  = (pixX & 127u) | ((pixY << 7u) & 16256u) | ((frameIndex << 14u) & 114688u);
    uint noiseWord = asuint(noiseBuf[noiseIdx].x);
    float2 bnXY    = ((float2(noiseWord & 255u, (noiseWord >> 8u) & 255u) + 0.5f) * 0.00390625f) * 2.0f - 1.0f;
    uint   bnZBits = asuint(((float)((noiseWord >> 16u) & 255u) + 0.5f) * 0.00390625f);

    float  jitterScale = asfloat(cbMain.Load(min(cbMainBase + 104u, RAW_MAX_OFFSET))); // +96 .z
    float2 jitterDir   = bnXY * jitterScale;
    uint2  jitPix      = uint2(mad(cellSizeF, jitterDir, fullPixF));
    float2 jitNdc      = float2(
        mad(cam68.z + cam68.z, (float)jitPix.x + 0.5f, -1.0f),
        mad(-(cam68.w + cam68.w), (float)jitPix.y + 0.5f, 1.0f));
    float3 jitRay   = reconstruct_ray(jitNdc, cam8, cam24, cam40);
    float  jitDepth = useAltDepth
        ? abs(altDepthTex.Load(int3(jitPix, 0)).x)
        : depthTex.Load(int3(jitPix, 0)).x;
    float  jitZ     = cam8.x / ((cam8.y + 1.0f) - jitDepth);
    float3 jitPos   = jitRay * jitZ;

    float negPlaneD = -dot(posRel, N);
    float relPlaneD = abs(dot(jitPos, N) + negPlaneD) * invLinearZ;
    float jitAtten  = mad(exp2(-10000.0f * (relPlaneD * relPlaneD)), 0.75f, 0.25f);
    float2 gridPos  = mad(jitAtten, jitterDir, fullPixF / cellSizeF);

    // 6. Unified 6-pass probe-grid reservoir sampling (2x2 footprint + 2 fallback neighbors).
    uint3 tab0_1056 = t_tables.Load3(t0Base + 132u); // +1056 shBuf, +1120 probeBuf
    uint probeBase;
    ByteAddressBuffer probeBuf = open_raw_word(tab0_1056.z, probeBase);

    int4   topIdx    = int4(-1, -1, -1, -1);
    float4 topWeight = 0.0f;
    int    bestFallbackIdx   = -1;
    float  bestFallbackScore = 0.0f;
    int    risIdx            = -1;
    float  risWeightSum      = 0.0f;

    if (maxLayers > 0)
    {
        const int    maxGridX   = (int)gridW - 1;
        const int    maxGridY   = (int)gridH - 1;
        const uint   gridStride = gridW * gridH;
        const float2 gridSizeF  = float2((float)gridW, (float)gridH);
        const float  invSafeZ   = 1.0f / max(9.99999975e-06f, linearZ);
        const int    layerCap   = min(maxLayers, 4096);

        const int2   baseCell = int2(gridPos - 0.5f);
        const int2   curCell  = int2(gridPos);
        const float2 cellDiff = (0.5f - gridPos) + floor(gridPos);
        const int    stepX    = select(cellDiff.x < 0.0f, -1, select(cellDiff.x > 0.0f, 1, 0));
        const int    stepY    = select(cellDiff.y < 0.0f, -1, select(cellDiff.y > 0.0f, 1, 0));

        [loop]
        for (uint pass = 0u; pass < 6u; ++pass)
        {
            if ((pass >= 4u) & (risWeightSum != 0.0f))
            {
                break;
            }

            int cx = select(pass < 4u, baseCell.x + (int)(pass >> 1u), select(pass == 4u, curCell.x + stepX, curCell.x));
            int cy = select(pass < 4u, baseCell.y + (int)(pass & 1u),  select(pass == 4u, curCell.y,         curCell.y + stepY));
            uint cellIdx = (uint)clamp(cy, 0, maxGridY) * gridW + (uint)clamp(cx, 0, maxGridX);

            [loop]
            for (int layer = 0; layer < layerCap; ++layer)
            {
                uint probeIdx = (uint)layer * gridStride + cellIdx;
                uint3 pRaw = probeBuf.Load3(raw_off(probeBase, probeIdx * 12u));
                float pZ = asfloat(pRaw.y);
                if (pZ < 0.0f)
                {
                    break;
                }

                uint pWord0 = pRaw.x;
                float2 pUV  = (float2(pWord0 & 8191u, (pWord0 >> 13u) & 8191u) + 0.5f) * cam68.zw;
                float2 pNdc = float2(mad(pUV.x, 2.0f, -1.0f), mad(pUV.y, -2.0f, 1.0f));
                float3 pPos = reconstruct_ray(pNdc, cam8, cam24, cam40) * pZ;
                float3 pN   = decode_norm8x3(pRaw.z);

                float2 dGrid = mad(gridSizeF, pUV, -gridPos);
                float wSpatial = exp2(-2.88539004f * dot(dGrid, dGrid));
                float ndot     = max(0.0f, dot(pN, N));
                float pPlaneD  = abs(dot(pPos, N) + negPlaneD) * invLinearZ;
                float wPlane   = exp2(-500000.0f * (pPlaneD * pPlaneD));
                float absDz    = abs(pZ - linearZ);
                float wDepth   = saturate(mad(-1.33333337f, absDz * invSafeZ, 1.0f));
                float w        = ((ndot * ndot) * wSpatial) * wPlane * wDepth;

                float fbScore = max(0.5f, ndot) / (absDz + 1.0f);
                if (fbScore > bestFallbackScore)
                {
                    bestFallbackScore = fbScore;
                    bestFallbackIdx   = (int)probeIdx;
                }

                if (w > 0.0f)
                {
                    risWeightSum += w;
                    float u = hash24_to_unit(probeIdx + bnZBits);
                    if (u < (w / risWeightSum))
                    {
                        risIdx = (int)probeIdx;
                    }

                    uint  minSlot = 0u;
                    float minW    = topWeight.x;
                    if (topWeight.y < minW) { minSlot = 1u; minW = topWeight.y; }
                    if (topWeight.z < minW) { minSlot = 2u; minW = topWeight.z; }
                    if (topWeight.w < minW) { minSlot = 3u; minW = topWeight.w; }

                    float key = exp2(log2(u) / w);
                    if (key > minW)
                    {
                        topIdx    = select(uint4(0u, 1u, 2u, 3u) == minSlot, (int)probeIdx, topIdx);
                        topWeight = select(uint4(0u, 1u, 2u, 3u) == minSlot, w,             topWeight);
                    }
                }

                if ((pWord0 & 0x80000000u) == 0u)
                {
                    break;
                }
            }
        }
    }

    const bool noProbeFound  = (risWeightSum == 0.0f);
    const int  selectedProbe = select(risIdx != -1, risIdx, bestFallbackIdx);

    // 7. 5-tap bent-normal cross filter and cone-clamped L2 SH basis.
    Texture2D<float4> bentNormTex = ResourceDescriptorHeap[min(table_word_at(t0Base, 3200u), NULL_VIEW_SLOT)];
    float3 bnR = mad(bentNormTex.Load(int3(pixX + 1u, pixY,      0)).xyz, 2.0f, -1.0f);
    float3 bnL = mad(bentNormTex.Load(int3(pixX - 1u, pixY,      0)).xyz, 2.0f, -1.0f);
    float3 bnD = mad(bentNormTex.Load(int3(pixX,      pixY + 1u, 0)).xyz, 2.0f, -1.0f);
    float3 bnU = mad(bentNormTex.Load(int3(pixX,      pixY - 1u, 0)).xyz, 2.0f, -1.0f);
    float3 bnC = mad(bentNormTex.Load(int3(pixX,      pixY,      0)).xyz, 2.0f, -1.0f);

    float wR = select(dot(bnR, N) > 0.0f, 0.800000012f, 0.0f);
    float wL = select(dot(bnL, N) > 0.0f, 0.800000012f, 0.0f);
    float wD = select(dot(bnD, N) > 0.0f, 0.800000012f, 0.0f);
    float wU = select(dot(bnU, N) > 0.0f, 0.800000012f, 0.0f);

    float invBnW   = 1.0f / (1.0f + wR + wL + wD + wU);
    float3 bnAvg   = (bnC + wR * bnR + wL * bnL + wD * bnD + wU * bnU) * invBnW;
    float bnLenAvg = (length(bnC) + wR * length(bnR) + wL * length(bnL) + wD * length(bnD) + wU * length(bnU)) * invBnW;
    float3 bentVec = normalize(bnAvg) * bnLenAvg;
    float  bentLen = length(bentVec);

    float4 cbMain224 = asfloat(cbMain.Load4(min(cbMainBase + 224u, RAW_MAX_OFFSET)));
    float3 shDir   = N;
    float  aoFinal = bentLen;
    float  coneCos = -1.0f;
    if (bentLen < 1.0f)
    {
        float camScale = asfloat(cbCam.Load(min(cbCamBase + 84u, RAW_MAX_OFFSET))); // +80 .y
        float distT    = saturate(0.0500000007f * camScale * cam68.y * invLinearZ);
        float pExp     = lerp(cbMain224.x, select(isFoliage, cbMain224.y, bentPowDefault), distT);
        aoFinal        = exp2(pExp * log2(bentLen));

        float aoWeight = asfloat(cbMain.Load(min(cbMainBase + 220u, RAW_MAX_OFFSET))); // +208 .w
        if (hasTrans)
        {
            float aoWeightTrans = asfloat(cbMain.Load(min(cbMainBase + 248u, RAW_MAX_OFFSET))); // +240 .z
            aoWeight = lerp(aoWeight, aoWeightTrans, saturate(sssThick + sssThick));
        }
        float aoBlend = mad(aoWeight, aoFinal - 1.0f, 1.0f);
        coneCos       = saturate(1.0f - aoBlend);
        if (aoBlend > 0.0f)
        {
            float3 bentUnit = bentVec / aoFinal;
            shDir = normalize(lerp(bentUnit, N, aoBlend));
        }
    }

    float c2 = coneCos * coneCos;
    float oneMinusC2 = 1.0f - c2;
    float z1 = 0.488602519f * mad(-c2, coneCos, 1.0f);
    float z2 = mad(3.0f, mad(-c2, c2, 1.0f), -2.0f * oneMinusC2);

    SHBasis shB;
    shB.b0 = 0.886227012f * oneMinusC2;
    shB.b1 = (2.09439516f * shDir.x) * z1;
    shB.b2 = (2.09439516f * shDir.y) * z1;
    shB.b3 = (2.09439516f * shDir.z) * z1;
    shB.b4 = (0.858085513f * shDir.x * shDir.z) * z2;
    shB.b5 = (0.858085513f * shDir.y * shDir.z) * z2;
    shB.b6 = (0.858085513f * shDir.x * shDir.y) * z2;
    shB.b7 = (0.429042757f * (shDir.x * shDir.x - shDir.y * shDir.y)) * z2;
    shB.b8 = mad(shDir.z * shDir.z, 0.743123889f, -0.247707963f) * z2;

    // 8. Unified L2 SH evaluation across top-4 probes (plus single-probe fallback if sum == 0).
    uint shBase;
    ByteAddressBuffer shBuf = open_raw_word(tab0_1056.x, shBase);

    float3 shAcc      = 0.0f;
    float  shWSum     = 0.0f;
    float3 fallbackSh = 0.0f;

    [loop]
    for (uint k = 0u; k < 5u; ++k)
    {
        bool isFallback = (k == 4u);
        int pid = select(k == 0u, topIdx.x,
                  select(k == 1u, topIdx.y,
                  select(k == 2u, topIdx.z,
                  select(k == 3u, topIdx.w, selectedProbe))));
        float pw = select(k == 0u, topWeight.x,
                   select(k == 1u, topWeight.y,
                   select(k == 2u, topWeight.z,
                   select(k == 3u, topWeight.w, 0.0f))));
        bool active = select(isFallback, shWSum == 0.0f, (pw > 0.0f) & (pid != -1));
        if (active)
        {
            float3 rgb = eval_probe_sh(shBuf, shBase, pid, shB);
            if (isFallback)
            {
                fallbackSh = rgb;
            }
            else
            {
                float3 comp = select(rgb > 1.0f, sqrt(rgb), rgb);
                shAcc  = mad(comp, pw, shAcc);
                shWSum += pw;
            }
        }
    }

    uint expBase;
    ByteAddressBuffer expBuf = open_raw_word(table_word_at(t0Base, 736u), expBase);
    float2 expCur = asfloat(expBuf.Load2(raw_off(expBase, 0u)));

    float3 diffIrr;
    if (shWSum > 0.0f)
    {
        float3 avg = shAcc / shWSum;
        float3 expanded = select(avg > 1.0f, avg * avg, avg);
        diffIrr = (expanded * INV_PI) * expCur.x;
    }
    else
    {
        diffIrr = (fallbackSh * INV_PI) * expCur.x;
    }

    // 9. Translucent back-lit RGB9E5 probe radiance (only when hasTrans && non-zero transTint).
    [branch]
    if (hasTrans & any(transTint > 0.0f))
    {
        Buffer<float4> transProbeBuf = ResourceDescriptorHeap[min(tab1_128.x, NULL_VIEW_SLOT)];
        float3 transAcc  = 0.0f;
        float  transWSum = 0.0f;
        float3 transFb   = 0.0f;

        [loop]
        for (uint k = 0u; k < 5u; ++k)
        {
            bool isFb = (k == 4u);
            int pid = select(k == 0u, topIdx.x,
                      select(k == 1u, topIdx.y,
                      select(k == 2u, topIdx.z,
                      select(k == 3u, topIdx.w, selectedProbe))));
            float pw = select(k == 0u, topWeight.x,
                       select(k == 1u, topWeight.y,
                       select(k == 2u, topWeight.z,
                       select(k == 3u, topWeight.w, 0.0f))));
            bool active = select(isFb, transWSum == 0.0f, pw > 0.0f);
            if (active)
            {
                float3 rgb = unpack_rgb9e5(asuint(transProbeBuf[min(asuint(pid), BUF_MAX_INDEX)].x));
                if (isFb)
                {
                    transFb = rgb;
                }
                else
                {
                    transAcc  = mad(rgb, pw, transAcc);
                    transWSum += pw;
                }
            }
        }

        float3 transIrr = (transWSum > 0.0f) ? (transAcc / transWSum) : transFb;
        diffIrr = mad(transIrr * transTint, expCur.x, diffIrr);
    }

    // 10. Distant ambient tint and sky fallback.
    float4 cbMain416  = asfloat(cbMain.Load4(min(cbMainBase + 416u, RAW_MAX_OFFSET)));
    float  cbMain464z = asfloat(cbMain.Load(min(cbMainBase + 472u, RAW_MAX_OFFSET))); // +464 .z
    float  distFade   = lerp(
        saturate(mad(linearZ, cbMain416.x, cbMain416.y)),
        saturate(mad(linearZ, cbMain416.z, cbMain416.w)),
        cbMain464z);

    float3 ambientTint = asfloat(giBuf.Load3(raw_off(giBase, 2016u)));
    diffIrr = mad(ambientTint, distFade * foliageMask, diffIrr);

    float skyWeight = asfloat(giBuf.Load(raw_off(giBase, 1860u)));
    if (skyWeight > 0.0f)
    {
        float2 cbMain432  = asfloat(cbMain.Load2(min(cbMainBase + 432u, RAW_MAX_OFFSET)));
        float  skyExp     = asfloat(giBuf.Load(raw_off(giBase, 1868u)));
        float  skyLodMax  = asfloat(cbTile.Load(min(cbTileBase + 2220u, RAW_MAX_OFFSET))); // +2208 .w
        float4 skyUVXform = asfloat(cbTile.Load4(min(cbTileBase + 2224u, RAW_MAX_OFFSET)));
        float3 envSkyTint = asfloat(envBuf.Load3(raw_off(envBase, 1276u)));

        float hTerm  = exp2(skyExp * log2(saturate(mad(worldPos.z, cbMain432.x, cbMain432.y))));
        float skyLod = skyLodMax * saturate(1.0f - hTerm);
        float2 skyUV = mad(skyUVXform.zw, worldPos.xy, skyUVXform.xy);

        Texture2D<float4> skyMapTex = ResourceDescriptorHeap[min(tab0_2944.x, NULL_VIEW_SLOT)];
        float3 skySample = skyMapTex.SampleLevel(s1, skyUV, skyLod).xyz;

        float4 skyCircle = asfloat(cbTile.Load4(min(cbTileBase + 2256u, RAW_MAX_OFFSET)));
        float3 skyAdd    = asfloat(cbTile.Load3(min(cbTileBase + 2884u, RAW_MAX_OFFSET))); // +2880 .yzw

        float skyGain  = skyWeight * (distFade * aoFinal);
        float nzBias   = 0.100000001f - N.z;
        float nzWeight = mad(saturate(1.0f - nzBias), hTerm, saturate(nzBias));
        float3 skyContrib = (mad(skySample, skyGain, skyAdd) * envSkyTint) * nzWeight;

        float radialFade = 1.0f;
        if (skyCircle.z != -1.0f)
        {
            float dist2D = length(worldPos.xy - skyCircle.xy);
            float t = saturate(mad(skyCircle.z, dist2D, -skyCircle.w) / (1.0f - skyCircle.w));
            radialFade = mad(t * t, mad(-2.0f, t, 3.0f), 9.99999975e-05f);
        }
        diffIrr = mad(skyContrib, radialFade, diffIrr);
    }

    float3 diffFinal = (diffIrr * hfTint) * expCur.y;
    if (packFlag != 0u)
    {
        RWTexture2D<float4> outDiffP = ResourceDescriptorHeap[min(tab1_448.y, NULL_VIEW_SLOT)];
        outDiffP[pix] = asfloat(pack_rgb9e5(diffFinal)).xxxx;
    }
    else
    {
        RWTexture2D<float4> outDiffU = ResourceDescriptorHeap[min(tab1_448.x, NULL_VIEW_SLOT)];
        outDiffU[pix] = float4(diffFinal, 0.0f);
    }

    // 11. Store GI roughness/probe-age metadata.
    const uint probeMetaIdx = min(asuint(selectedProbe), BUF_MAX_INDEX);
    Buffer<float4> probeAgeBuf = ResourceDescriptorHeap[min(tab0_1472.x, NULL_VIEW_SLOT)];
    uint  ageByte = asuint(probeAgeBuf[probeMetaIdx].y);
    float agePow  = asfloat(cbMain.Load(min(cbMainBase + 128u, RAW_MAX_OFFSET)));
    float ageVal  = exp2(agePow * log2(mad(-0.00392156886f, (float)ageByte, 1.0f)));

    float bentDotN = saturate(1.17647052f * dot(shDir * bentLen, N));
    uint  metaWord = select(noProbeFound, 128u, 0u) | ((uint)(7.0f * bentDotN) << 4u) | (uint)(15.0f * ageVal);
    RWTexture2D<float4> outMetaTex = ResourceDescriptorHeap[min(tab1_320.y, NULL_VIEW_SLOT)];
    outMetaTex[pix] = float4(asfloat(metaWord), 0.0f, 0.0f, 0.0f);

    // 12. Specular octahedral probe atlas lookups (unified [loop] sharing tangent basis & probe header).
    Texture2D<float4> giFlagsTex = ResourceDescriptorHeap[min(table_word_at(t1Base, 256u), NULL_VIEW_SLOT)];
    uint giFlags = asuint(giFlagsTex.Load(int3(pix, 0)).y);
    const bool doSpec1   = (giFlags & 4u) != 0u;
    const bool doSpec2   = ((giFlags >> 3u) & 1u) != 0u;
    const bool isEvenPix = ((pixX | pixY) & 1u) == 0u;

    RWTexture2D<float4> outSpec1Tex = ResourceDescriptorHeap[min(tab1_320.z, NULL_VIEW_SLOT)];
    if (!doSpec1)
    {
        outSpec1Tex[pix] = 0.0f;
    }

    uint3 selProbeRaw = 0u;
    if (doSpec1 | doSpec2 | isEvenPix)
    {
        selProbeRaw = probeBuf.Load3(raw_off(probeBase, asuint(selectedProbe) * 12u));
    }

    if (doSpec1 | doSpec2)
    {
        Texture2D<float4> probeAtlasTex = ResourceDescriptorHeap[min(tab0_2496.y, NULL_VIEW_SLOT)];
        float2 invAtlasSize = asfloat(giBuf.Load2(raw_off(giBase, 1812u)));
        float  mipScale     = asfloat(cbMain.Load(min(cbMainBase + 260u, RAW_MAX_OFFSET))); // +256 .y
        float3 pN           = decode_norm8x3(selProbeRaw.z);

        // Shared Frisvad/Duff tangent basis and atlas tile origin for both specular lobes.
        float s        = select(pN.z >= 0.0f, 1.0f, -1.0f);
        float invDenom = 1.0f / (pN.z + s);
        float a        = pN.y * invDenom;
        float b        = pN.x * invDenom;
        float ab       = a * pN.x;
        float3 basisX  = float3(mad(b, s * pN.x, -1.0f), s * ab, s * pN.x);
        float3 basisY  = float3(ab, mad(a, pN.y, -s), pN.y);
        float2 tileXY  = float2((float)((asuint(selectedProbe) << 3u) & 2040u), (float)((asuint(selectedProbe) >> 5u) & 134217720u));

        [loop]
        for (uint sp = 0u; sp < 2u; ++sp)
        {
            if (select(sp == 0u, !doSpec1, !doSpec2))
            {
                continue;
            }

            float3 surfN = N;
            float  rSq   = roughSq;
            if (sp == 0u)
            {
                Texture2D<float4> gbufSpecNormTex = ResourceDescriptorHeap[min(tab1_320.x, NULL_VIEW_SLOT)];
                float4 specNR = gbufSpecNormTex.Load(int3(pix, 0));
                surfN = decode_oct24(specNR.xyz);
                rSq   = max(0.00100000005f, specNR.w * specNR.w);
            }

            float3 R  = mad(surfN, -2.0f * dot(viewDir, surfN), viewDir);
            float  lx = dot(R, basisX);
            float  ly = dot(R, basisY);
            float  lz = dot(R, pN);

            float ax = abs(lx);
            float ay = abs(ly);
            float t  = min(ax, ay) / (max(ax, ay) + 5.42101086e-20f);
            float poly = mad(t, -0.0251390971f, 0.0419038832f);
            poly = mad(poly, t, 0.08817707f);
            poly = mad(poly, t, -0.247333735f);
            poly = mad(poly, t, 0.00615720171f);
            poly = mad(poly, t, 0.636226535f);
            float phi = select(ax < ay, mad(-poly, t, 0.999995947f), mad(poly, t, 4.06758545e-06f));

            float r  = sqrt(1.0f - abs(lz));
            float v  = r * phi;
            float u  = mad(r, -phi, r);
            float eu = asfloat(asuint(select(lz < 0.0f, 1.0f - v, u)) ^ (asuint(lx) & 0x80000000u));
            float ev = asfloat(asuint(select(lz < 0.0f, 1.0f - u, v)) ^ (asuint(ly) & 0x80000000u));
            float2 octUV = mad(float2(eu + ev, eu - ev), 0.5f, 0.5f);

            float mipF    = min(2.0f, log2(mad(8.0f, max(0.0f, mad(mipScale, rSq, -0.125f)), 1.0f)));
            float mip0    = min(3.0f, floor(mipF));
            float mip1    = min(3.0f, mip0 + 1.0f);
            float mipFrac = frac(mipF);

            float res0 = (float)(8u >> ((uint)mip0 & 31u));
            float2 uv0 = mad(8.0f * clamp(octUV * res0, 0.5f, res0 - 0.5f), 1.0f / res0, tileXY) * invAtlasSize;
            float3 s0rgb = probeAtlasTex.SampleLevel(s0, uv0, mip0).xyz;

            float res1 = (float)(8u >> ((uint)mip1 & 31u));
            float2 uv1 = mad(8.0f * clamp(octUV * res1, 0.5f, res1 - 0.5f), 1.0f / res1, tileXY) * invAtlasSize;
            float3 s1rgb = probeAtlasTex.SampleLevel(s0, uv1, mip1).xyz;

            float3 specRGB = lerp(s0rgb, s1rgb, mipFrac);
            if (sp == 0u)
            {
                float x   = min(10.0f, 0.0199999996f * linearZ);
                float exP = exp2(1.44269502f * x);
                float exN = exp2(-1.44269502f * x);
                float th  = saturate((exP - exN) / (exP + exN));
                float2 specAo = isSub3
                    ? asfloat(cbMain.Load2(min(cbMainBase + 240u, RAW_MAX_OFFSET)))
                    : cbMain224.zw;
                float aoExp   = max(specAo.x, specAo.y * (th * th));
                float aoScale = exp2(log2(saturate(bentDotN)) * aoExp);
                outSpec1Tex[pix] = float4(specRGB * aoScale, 0.0f);
            }
            else
            {
                RWTexture2D<float4> outSpec2Tex = ResourceDescriptorHeap[min(tab1_320.w, NULL_VIEW_SLOT)];
                outSpec2Tex[pix] = float4(specRGB, 0.0f);
            }
        }
    }

    // 13. Half-resolution 6-5-5 probe depth-offset output (even pixels only).
    if (isEvenPix)
    {
        float2 pNdc = float2(
            mad(cam68.z + cam68.z, (float)(selProbeRaw.x & 8191u) + 0.5f, -1.0f),
            mad(-(cam68.w + cam68.w), (float)((selProbeRaw.x >> 13u) & 8191u) + 0.5f, 1.0f));
        float pRayZ = mad(cam40.x, pNdc.x, mad(cam40.y, pNdc.y, cam40.z));
        float dz    = mad(-pRayZ, asfloat(selProbeRaw.y), posRel.z);

        float invRange = asfloat(cbTile.Load(min(cbTileBase + 2764u, RAW_MAX_OFFSET))); // +2752 .w
        Buffer<float4> probeColorBuf = ResourceDescriptorHeap[min(tab1_000.x, NULL_VIEW_SLOT)];
        uint p16 = asuint(probeColorBuf[probeMetaIdx].x);

        float c0 = saturate((float)(p16 & 63u) * 0.0158730168f);
        float c1 = saturate((float)((p16 >> 6u) & 31u) * 0.0322580636f);
        float c2 = saturate((float)((p16 >> 11u) & 31u) * 0.0322580636f);
        c0 = saturate(mad(invRange, c0, dz) / invRange);

        uint packed16 = (uint)(63.0f * c0) | ((uint)(31.0f * c1) << 6u) | ((uint)(31.0f * c2) << 11u);
        RWTexture2D<float4> outHalfTex = ResourceDescriptorHeap[min(tab1_448.z, NULL_VIEW_SLOT)];
        outHalfTex[pix >> 1u] = asfloat(packed16).xxxx;
    }
}
