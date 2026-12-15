// 07c93bfb77fecebb (CS_TraceShadowRays_Full): the program with its two walks of the light's structure replaced by
// host ray queries.
//
// Starting text: the translation of the program patched (its fixed view loaded
// from the table, not through structure memory), decompiled. Changed from it:
// - each of the two copies of the trace (the structure in the view-heap slot of light record +0x60, and the
//   pass's fixed view when that slot is 0) is shadow_rays_trace (trace_shadow_rays.hlsli): a ray query with
//   the console walk's flags and mask whose candidate body is the program's own body code; the include says
//   where the bodies of the four programs differ and which one it keeps;
// - after X, the reads of the structure through the committed instance and triangle pointers (instance +52,
//   triangle +48, triangle +52 / +56) are the committed getters; the reads of instance +60 (the bottom
//   level's address) went with the addresses they fed;
// - the heap copy traces ResourceDescriptorHeap[slot], the fixed copy t248 (structure view 0, .views);
// - the descriptor-heap arrays are ResourceDescriptorHeap (README "Descriptors"); the structure memory
//   (t254), the fault list (u253) and user data 8 to 11 (the fixed view's address and the memory's slot)
//   are not read, so the interface (.interface) is user data 4 (slot 0), 5 (slot 1) and 7 (group base);
// - after X, the walk's cap flag (v53, which X counts as a hit when all ones) is the candidate loop's, all
//   ones where it stopped at the walk's cap (the include's stop);
// - code that only fed what is gone is removed.
// Departures from the console code: the include's (the t range, the stop counting candidates where the
// walk counts the wave's passes) and a heap slot past
// the title's area, which is not traced.
// Departure from the console code (issue #2806): the shadow-mask atlas byte is the layer's layout,
// round(63 sqrt(v)) << 2 | min(class, 3), where the console's is min(class, 3) << 6 | round(63 sqrt(v)), in every
// store and read of it here; the tiled lighting reads the byte as a plain visibility (byte / 255), which the
// console's layout breaks into blocks. The other replacements of the same atlas and its two translated writers
// (e6ac855a4cddb16d and eb9a057a81d18c42, crates/larp-shader/src/emit/by_hash/code.rs) take the same layout.
static uint _15973;

ByteAddressBuffer _54 : register(t252, space1);
RaytracingAccelerationStructure scene0 : register(t248, space1); // structure view 0 (.views): the pass's fixed view
ByteAddressBuffer _62 : register(t255, space1);
cbuffer _69_71 : register(b0, space0)
{
    float4 _71_m0[2] : packoffset(c0); // user data 0 to 7
};

SamplerState _74 : register(s0, space0);
SamplerState _75 : register(s1, space0);

static uint3 gl_WorkGroupID;
struct SPIRV_Cross_Input
{
    uint3 gl_WorkGroupID : SV_GroupID;
};

groupshared uint _79[1155];

#include "trace_shadow_rays.hlsli"

uint spvPackHalf2x16(float2 value)
{
    uint2 Packed = f32tof16(value);
    return Packed.x | (Packed.y << 16);
}

float2 spvUnpackHalf2x16(uint value)
{
    return f16tof32(uint2(value & 0xffff, value >> 16));
}

// The Full pass makes one atlas decision per 8x8 tile. Its two Wave32
// halves can each be constant yet disagree. Combine their statistics
// before the tile writer tests uniformity or divides the moments by 64.
struct ShadowTileStats
{
    uint2 visibilityRange;
    uint2 classRange;
    float2 moments;
    float nearest;
};
groupshared ShadowTileStats shadowHalves[2];

ShadowTileStats shadow_tile_stats(uint halfIndex, uint visibility, uint rayClass, float value, float distanceRatio)
{
    ShadowTileStats part;
    part.visibilityRange = uint2(WaveActiveMin(visibility), WaveActiveMax(visibility));
    part.classRange = uint2(WaveActiveMin(rayClass), WaveActiveMax(rayClass));
    part.moments = WaveActiveSum(float2(value, value * value));
    part.nearest = WaveActiveMin(distanceRatio);
    if (WaveIsFirstLane())
        shadowHalves[halfIndex] = part;
    GroupMemoryBarrierWithGroupSync();

    ShadowTileStats a = shadowHalves[0], b = shadowHalves[1];
    ShadowTileStats tile;
    tile.visibilityRange = uint2(min(a.visibilityRange.x, b.visibilityRange.x), max(a.visibilityRange.y, b.visibilityRange.y));
    tile.classRange = uint2(min(a.classRange.x, b.classRange.x), max(a.classRange.y, b.classRange.y));
    tile.moments = a.moments + b.moments;
    tile.nearest = min(a.nearest, b.nearest);
    return tile;
}

// The history flag also belongs to the whole tile. Do not clear the UAV
// while the other half may still be reading the previous frame's flags.
groupshared uint shadowVotes[2];

bool shadow_tile_any(uint halfIndex, bool condition)
{
    bool vote = WaveActiveAnyTrue(condition);
    if (WaveIsFirstLane())
        shadowVotes[halfIndex] = uint(vote);
    GroupMemoryBarrierWithGroupSync();
    return (shadowVotes[0] | shadowVotes[1]) != 0u;
}

void comp_main()
{
    uint4 _92 = asuint(_71_m0[1u]);
    _79[1154u] = 0u;
    GroupMemoryBarrierWithGroupSync();
    uint _107;
    InterlockedAdd(_79[1154u], (WaveGetLaneIndex() == 0u) ? 32u : 0u, _107);
    uint _108 = WaveReadLaneFirst(_107);
    uint _110 = (_108 + WaveGetLaneIndex()) % 8u;
    uint _113 = _108 + WaveGetLaneIndex();
    uint _115 = (_113 / 8u) % 8u;
    uint _116 = _92.y;
    uint _119 = _92.x;
    uint _126 = min((((_119 + 5696u) >> 5u) << 2u), 2147483584u);
    uint4 _140 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_126 >> 2u) * 4 + 0))), 8u));
    uint _141 = _140.z;
    uint _142 = 1u & _141;
    uint _150 = _113 & 63u;
    if (!(_142 == 1u))
    {
        uint _162 = min(asuint(asfloat(_54.Load<uint>((min((((_116 + 64u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
        uint _175 = min(asuint(asfloat(_54.Load<uint>((min((((_116 + 416u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
        uint _180 = min((((_119 + 864u) >> 5u) << 2u), 2147483584u);
        uint _186 = min(asuint(asfloat(_54.Load<uint>((_180 >> 2u) * 4 + 0))), 999999u);
        uint _188 = _110 >> 1u;
        uint _197 = (((_115 << 2u) & 4u) | (1u & _110)) + (2147483646u & _188);
        uint _200 = (_115 & 4294967294u) | (_188 & 1u);
        uint _207 = heap_uav_raw(_175).Load<uint>(shifted(_175, (min(((gl_WorkGroupID.x + _92.w) * 4u), 2147483584u) >> 2u) * 4 + 0));
        uint _210 = WaveReadLaneFirst(asuint(asfloat(_207)));
        uint _213 = (_210 >> 22u) & 511u;
        uint _217 = (_210 >> 11u) & 2047u;
        uint _219 = _213 << 9u;
        uint _221 = _210 & 2047u;
        uint _235 = asuint(asfloat(heap_srv_raw(_186).Load<uint>(shifted(_186, (min((_219 | 84u), 2147483584u) >> 2u) * 4 + 0)))) & 511u;
        uint _236 = _235 << 3u;
        uint _242 = asuint(asfloat(heap_srv_raw(_162).Load<uint>(shifted(_162, (min(_236, 2147483584u) >> 2u) * 4 + 0))));
        uint _249 = asuint(asfloat(heap_srv_raw(_162).Load<uint>(shifted(_162, (min((_236 + 4u), 2147483584u) >> 2u) * 4 + 0))));
        uint _254 = min((((_116 + 672u) >> 5u) << 2u), 2147483584u);
        uint _274 = uint(int(_242 + (uint(int(_242) >> int(31u)) >> 29u)) >> int(3u)) + _221;
        uint _275 = uint(int(_249 + (uint(int(_249) >> int(31u)) >> 29u)) >> int(3u)) + _217;
        float4 _276 = heap_rwtex2d_float(min(asuint(asfloat(_54.Load<uint>((_254 >> 2u) * 4 + 0))), 999999u))[uint2(_274, _275)].xxxx;
        float _302 = asfloat(heap_srv_raw(_186).Load<uint>(shifted(_186, (min(_219, 2147483584u) >> 2u) * 4 + 0)));
        float _308 = asfloat(heap_srv_raw(_186).Load<uint>(shifted(_186, (min((_219 + 4u), 2147483584u) >> 2u) * 4 + 0)));
        float _314 = asfloat(heap_srv_raw(_186).Load<uint>(shifted(_186, (min((_219 + 8u), 2147483584u) >> 2u) * 4 + 0)));
        uint _315 = WaveReadLaneFirst(asuint(_276.x));
        uint _321 = WaveReadLaneFirst(uint(asfloat(asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_126 >> 2u) * 4 + 0))), 12u)).y)));
        uint _324 = ((_315 & 2u) == 0u) ? _321 : 0u;
        uint _338 = (_217 << 3u) + _200;
        uint _340 = (_221 << 3u) + _197;
        uint _341 = 63u & _200;
        uint _342 = 63u & _197;
        float _343 = float(_338);
        float4 _354 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_119 + 4672u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_340, _338), 0u));
        uint _376 = min((((_119 + 4384u) >> 5u) << 2u), 2147483584u);
        uint _390 = min((((_119 + 3968u) >> 5u) << 2u), 2147483584u);
        float4 _407 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_119 + 4000u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_340, _338), 0u));
        float _409 = _407.x;
        uint _410 = asuint(_409);
        uint _420 = min((((_119 + 768u) >> 5u) << 2u), 2147483584u);
        uint _426 = min(asuint(asfloat(_54.Load<uint>((_420 >> 2u) * 4 + 0))), 999999u);
        uint _432 = min((((_119 + 1728u) >> 5u) << 2u), 2147483584u);
        float4 _474 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_119 + 5056u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_340, _338), 0u));
        float _476 = _474.x;
        float _477 = _474.y;
        float _479 = _474.z;
        uint _480 = asuint(_479);
        float _481 = _474.w;
        uint _482 = asuint(_481);
        float4 _483 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_119 + 3008u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_340, _338), 0u));
        float _485 = _483.y;
        float _486 = _483.z;
        float _487 = _483.w;
        uint _488 = asuint(_487);
        uint _492 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_432 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_340, _338), 0u)).y);
        uint _497 = min((((_116 + 192u) >> 5u) << 2u), 2147483584u);
        uint _503 = min(asuint(asfloat(_54.Load<uint>((_497 >> 2u) * 4 + 0))), 999999u);
        uint _511 = min(40u, 2147483584u);
        float _516 = asfloat(heap_srv_raw(_503).Load<uint>(shifted(_503, (_511 >> 2u) * 4 + 0)));
        uint _517 = min(44u, 2147483584u);
        float _522 = asfloat(heap_srv_raw(_503).Load<uint>(shifted(_503, (_517 >> 2u) * 4 + 0)));
        uint _523 = min(48u, 2147483584u);
        float _528 = asfloat(heap_srv_raw(_503).Load<uint>(shifted(_503, (_523 >> 2u) * 4 + 0)));
        uint _529 = min(68u, 2147483584u);
        float _534 = asfloat(heap_srv_raw(_503).Load<uint>(shifted(_503, (_529 >> 2u) * 4 + 0)));
        uint _535 = min(72u, 2147483584u);
        float _540 = asfloat(heap_srv_raw(_503).Load<uint>(shifted(_503, (_535 >> 2u) * 4 + 0)));
        uint _541 = min(76u, 2147483584u);
        float _546 = asfloat(heap_srv_raw(_503).Load<uint>(shifted(_503, (_541 >> 2u) * 4 + 0)));
        uint _547 = min(80u, 2147483584u);
        float _552 = asfloat(heap_srv_raw(_503).Load<uint>(shifted(_503, (_547 >> 2u) * 4 + 0)));
        uint _553 = min(8u, 2147483584u);
        uint _554 = min(12u, 2147483584u);
        uint _555 = min(16u, 2147483584u);
        uint _561 = min(20u, 2147483584u);
        uint _567 = min(24u, 2147483584u);
        uint _573 = min(28u, 2147483584u);
        uint _579 = min(32u, 2147483584u);
        uint _584 = min(36u, 2147483584u);
        float _591 = asfloat(heap_srv_raw(_426).Load<uint>(shifted(_426, (min(308u, 2147483584u) >> 2u) * 4 + 0))) * 0.5f;
        float _597 = 255.0f * _354.y;
        float _599 = 255.0f * _354.z;
        float _600 = 255.0f * _354.w;
        float _601 = _409 * 2.0f;
        float _603 = _601 + (-1.0f);
        float _607 = 255.0f * _407.w;
        float _609 = _603 * abs(_603);
        uint _611 = (uint(_599) << 8u) | uint(_597);
        float _617 = 255.0f * heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_119 + 2336u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_340, _338), 0u)).w;
        uint _621 = uint(_617);
        float _623 = 0.00024420025874860584735870361328125f * float(4095u & _611);
        float _629 = 0.00024420025874860584735870361328125f * float((((uint(_600) << 16u) | _611) >> 12u) & 4095u);
        float _630 = _623 * 2.0f;
        float _631 = _630 + (-1.0f);
        float _632 = frac(mad(0.61803400516510009765625f, float((_324 & 63u) & 255u), heap_tex2darray(min(asuint(asfloat(_54.Load<uint>((_376 >> 2u) * 4 + 0))), 999999u)).Load(int4(uint3(_342, _341, 0u), 0u)).x));
        float _635 = (_632 >= 1.0f) ? 0.999999940395355224609375f : _632;
        float _639 = _629 * 2.0f;
        float _640 = _639 + (-1.0f);
        float _642 = 1.0f - abs(_631);
        float _646 = _642 - abs(_640);
        float _647 = (-0.0f) - _646;
        float _655 = clamp(((asuint(_647) & 2147483647u) == 0u) ? _647 : max(_647, _647), 0.0f, 1.0f);
        float _656 = (-0.0f) - _655;
        float _659 = _640 + ((0.0f <= _640) ? _656 : _655);
        float _661 = float(_340);
        float _663 = 0.5f + _343;
        float _664 = _631 + ((0.0f <= _631) ? _656 : _655);
        float _665 = _659 * _659;
        float _666 = _552 * _663;
        float _667 = 0.5f + _661;
        float _668 = _664 * _664;
        float _669 = _668 + _665;
        float _670 = _666 * (-2.0f);
        float _672 = _670 + 1.0f;
        float _673 = _546 * _667;
        float _674 = _646 * _646;
        float _675 = _674 + _669;
        float _676 = _522 * _672;
        float _677 = _673 * 2.0f;
        float _678 = _677 + (-1.0f);
        float _679 = asfloat(heap_srv_raw(_503).Load<uint>(shifted(_503, (_579 >> 2u) * 4 + 0))) * _672;
        float _680 = asfloat(heap_srv_raw(_503).Load<uint>(shifted(_503, (_561 >> 2u) * 4 + 0))) * _672;
        float _681 = rsqrt(_675);
        float _682 = 255.0f * _407.z;
        float _684 = asfloat(heap_srv_raw(_503).Load<uint>(shifted(_503, (_573 >> 2u) * 4 + 0))) * _678;
        float _685 = _684 + _679;
        float _686 = asfloat(heap_srv_raw(_503).Load<uint>(shifted(_503, (_555 >> 2u) * 4 + 0))) * _678;
        float _687 = _686 + _680;
        float _688 = 5.75904178619384765625f * _591;
        float _691 = _516 * _678;
        float _692 = _691 + _676;
        uint _693 = 31u & _621;
        float _694 = asfloat(heap_srv_raw(_503).Load<uint>(shifted(_503, (_584 >> 2u) * 4 + 0))) + _685;
        float _695 = asfloat(heap_srv_raw(_503).Load<uint>(shifted(_503, (_567 >> 2u) * 4 + 0))) + _687;
        uint _697 = (uint(_607) << 8u) | uint(_682);
        float _698 = _528 + _692;
        float _699 = _609 * _688;
        uint _700 = asuint(_699);
        uint _702 = uint(_635);
        float _703 = _646 * _681;
        uint _704 = asuint(_703);
        float _705 = _659 * _681;
        uint _706 = asuint(_705);
        float _707 = _664 * _681;
        uint _708 = asuint(_707);
        uint _766;
        if (0u != _693)
        {
            uint _16450;
            if (1u != _693)
            {
                uint _16449;
                if (2u != _693)
                {
                    uint _16448;
                    if (3u != _693)
                    {
                        uint _16447;
                        if (4u != _693)
                        {
                            uint _16446;
                            if (5u != _693)
                            {
                                uint _16445;
                                if (6u != _693)
                                {
                                    uint _16444;
                                    if (7u != _693)
                                    {
                                        uint _16443;
                                        if (8u != _693)
                                        {
                                            uint _16442;
                                            if (9u != _693)
                                            {
                                                uint _16441;
                                                if (10u != _693)
                                                {
                                                    uint _16440;
                                                    if (11u != _693)
                                                    {
                                                        uint _16439;
                                                        if (12u != _693)
                                                        {
                                                            uint _16438;
                                                            if (28u != _693)
                                                            {
                                                                uint _16437;
                                                                if (29u != _693)
                                                                {
                                                                    uint _16436;
                                                                    if (13u != _693)
                                                                    {
                                                                        uint _16435;
                                                                        if (14u != _693)
                                                                        {
                                                                            uint _16434;
                                                                            if (15u != _693)
                                                                            {
                                                                                uint _16433;
                                                                                if (16u != _693)
                                                                                {
                                                                                    uint _16432;
                                                                                    if (17u != _693)
                                                                                    {
                                                                                        uint _16431;
                                                                                        if (18u != _693)
                                                                                        {
                                                                                            uint _16430;
                                                                                            if (19u != _693)
                                                                                            {
                                                                                                uint _16429;
                                                                                                if (20u != _693)
                                                                                                {
                                                                                                    uint _16428;
                                                                                                    if (21u != _693)
                                                                                                    {
                                                                                                        uint _16427;
                                                                                                        if (22u != _693)
                                                                                                        {
                                                                                                            uint _16426;
                                                                                                            if (23u != _693)
                                                                                                            {
                                                                                                                bool _745 = 24u != _693;
                                                                                                                bool _749 = 25u != _693;
                                                                                                                bool _753 = _745 && _749;
                                                                                                                _16426 = _753 ? ((_745 && (_749 && (26u != _693))) ? (_753 ? ((_745 && (_749 && (27u == _693))) ? 135184u : 0u) : asuint(_635)) : 135168u) : (_745 ? 33280u : 32832u);
                                                                                                            }
                                                                                                            else
                                                                                                            {
                                                                                                                _16426 = 576u;
                                                                                                            }
                                                                                                            _16427 = _16426;
                                                                                                        }
                                                                                                        else
                                                                                                        {
                                                                                                            _16427 = 1570u;
                                                                                                        }
                                                                                                        _16428 = _16427;
                                                                                                    }
                                                                                                    else
                                                                                                    {
                                                                                                        _16428 = 1058u;
                                                                                                    }
                                                                                                    _16429 = _16428;
                                                                                                }
                                                                                                else
                                                                                                {
                                                                                                    _16429 = 10u;
                                                                                                }
                                                                                                _16430 = _16429;
                                                                                            }
                                                                                            else
                                                                                            {
                                                                                                _16430 = 44u;
                                                                                            }
                                                                                            _16431 = _16430;
                                                                                        }
                                                                                        else
                                                                                        {
                                                                                            _16431 = 12u;
                                                                                        }
                                                                                        _16432 = _16431;
                                                                                    }
                                                                                    else
                                                                                    {
                                                                                        _16432 = 4097u;
                                                                                    }
                                                                                    _16433 = _16432;
                                                                                }
                                                                                else
                                                                                {
                                                                                    _16433 = 3u;
                                                                                }
                                                                                _16434 = _16433;
                                                                            }
                                                                            else
                                                                            {
                                                                                _16434 = 98305u;
                                                                            }
                                                                            _16435 = _16434;
                                                                        }
                                                                        else
                                                                        {
                                                                            _16435 = 32769u;
                                                                        }
                                                                        _16436 = _16435;
                                                                    }
                                                                    else
                                                                    {
                                                                        _16436 = 5u;
                                                                    }
                                                                    _16437 = _16436;
                                                                }
                                                                else
                                                                {
                                                                    _16437 = 8224u;
                                                                }
                                                                _16438 = _16437;
                                                            }
                                                            else
                                                            {
                                                                _16438 = 262144u;
                                                            }
                                                            _16439 = _16438;
                                                        }
                                                        else
                                                        {
                                                            _16439 = 98304u;
                                                        }
                                                        _16440 = _16439;
                                                    }
                                                    else
                                                    {
                                                        _16440 = 32768u;
                                                    }
                                                    _16441 = _16440;
                                                }
                                                else
                                                {
                                                    _16441 = 16384u;
                                                }
                                                _16442 = _16441;
                                            }
                                            else
                                            {
                                                _16442 = 512u;
                                            }
                                            _16443 = _16442;
                                        }
                                        else
                                        {
                                            _16443 = 4096u;
                                        }
                                        _16444 = _16443;
                                    }
                                    else
                                    {
                                        _16444 = 8u;
                                    }
                                    _16445 = _16444;
                                }
                                else
                                {
                                    _16445 = 128u;
                                }
                                _16446 = _16445;
                            }
                            else
                            {
                                _16446 = 16u;
                            }
                            _16447 = _16446;
                        }
                        else
                        {
                            _16447 = 64u;
                        }
                        _16448 = _16447;
                    }
                    else
                    {
                        _16448 = 2u;
                    }
                    _16449 = _16448;
                }
                else
                {
                    _16449 = 4u;
                }
                _16450 = _16449;
            }
            else
            {
                _16450 = 1u;
            }
            _766 = _16450;
        }
        else
        {
            _766 = 0u;
        }
        float _780 = float(int(_340));
        float _781 = _534 + (-1.0f);
        float _782 = float(int(_338));
        float _783 = _540 + (-1.0f);
        uint _789 = min(asuint(asfloat(_54.Load<uint>((_390 >> 2u) * 4 + 0))), 999999u);
        uint _793 = uint(int(_781));
        uint _794 = uint(int(_783));
        float _795 = 0.5f + _782;
        float _796 = 0.5f + _780;
        uint _797 = (_780 == _781) ? 4294967295u : 1u;
        uint _801 = (int(_338) < int(0u)) ? _338 : 0u;
        uint _803 = (int(_338) > int(0u)) ? _338 : 0u;
        uint _805 = (int(_803) < int(_794)) ? _803 : _794;
        float _808 = _552 * _795;
        float _809 = _546 * _796;
        uint _810 = _797 + _340;
        uint _811 = (_782 == _783) ? 4294967295u : 1u;
        uint4 _822 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_126 >> 2u) * 4 + 0))), 5u));
        uint _823 = _822.y;
        uint _838 = (int(_810) < int(0u)) ? _810 : 0u;
        uint _840 = (int(_810) > int(0u)) ? _810 : 0u;
        uint _842 = (int(_840) < int(_793)) ? _840 : _793;
        uint _845 = _811 + _338;
        uint _847 = (int(_340) < int(0u)) ? _340 : 0u;
        uint _849 = (int(_340) > int(0u)) ? _340 : 0u;
        uint _851 = (int(_849) < int(_793)) ? _849 : _793;
        float _854 = float(int(_811));
        float _855 = _808 * (-2.0f);
        float _856 = _855 + 1.0f;
        float _857 = _809 * 2.0f;
        float _858 = _857 + (-1.0f);
        uint _860 = (int(_845) < int(0u)) ? _845 : 0u;
        uint _862 = (int(_845) > int(0u)) ? _845 : 0u;
        uint _864 = (int(_862) < int(_794)) ? _862 : _794;
        float _870 = float(int(_797));
        float _871 = _854 + _854;
        float _872 = 0.0f * _552;
        float _873 = _872 + _856;
        float _877 = _870 + _870;
        float _878 = (-0.0f) - _871;
        float _879 = _552 * _878;
        float _880 = _879 + _856;
        float _881 = _546 * _877;
        float _882 = _881 + _858;
        float4 _883 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_119 + 3488u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_340, _338), 0u));
        float _888 = _883.w;
        uint _895 = min(asuint(asfloat(_54.Load<uint>((_497 >> 2u) * 4 + 0))), 999999u);
        float _900 = asfloat(heap_srv_raw(_895).Load<uint>(shifted(_895, (_553 >> 2u) * 4 + 0)));
        float _908 = asfloat(heap_srv_raw(_895).Load<uint>(shifted(_895, (_555 >> 2u) * 4 + 0)));
        float _912 = asfloat(heap_srv_raw(_895).Load<uint>(shifted(_895, (_561 >> 2u) * 4 + 0)));
        float _916 = asfloat(heap_srv_raw(_895).Load<uint>(shifted(_895, (_567 >> 2u) * 4 + 0)));
        float _920 = asfloat(heap_srv_raw(_895).Load<uint>(shifted(_895, (_573 >> 2u) * 4 + 0)));
        float _924 = asfloat(heap_srv_raw(_895).Load<uint>(shifted(_895, (_579 >> 2u) * 4 + 0)));
        float _928 = asfloat(heap_srv_raw(_895).Load<uint>(shifted(_895, (_584 >> 2u) * 4 + 0)));
        float _929 = (-0.0f) - _546;
        float _930 = 0.0f * _929;
        float _931 = _930 + _858;
        float _932 = asfloat(heap_srv_raw(_895).Load<uint>(shifted(_895, (_554 >> 2u) * 4 + 0))) + 1.0f;
        float _933 = _912 * _880;
        float _934 = _924 * _880;
        float _935 = _522 * _880;
        float _936 = _912 * _873;
        float _938 = _932 - asfloat(2147483647u & asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_390 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_340, _338), 0u)).x));
        float _939 = _908 * _931;
        float _940 = _939 + _933;
        float _941 = _920 * _931;
        float _942 = _941 + _934;
        float _943 = _516 * _931;
        float _944 = _943 + _935;
        float _945 = _924 * _873;
        float _946 = 1.0f / _938;
        float _947 = _522 * _873;
        float _948 = _908 * _882;
        float _949 = _948 + _936;
        float _950 = _916 + _940;
        float _951 = _920 * _882;
        float _952 = _951 + _945;
        float _953 = _928 + _942;
        float _954 = _516 * _882;
        float _955 = _954 + _947;
        float _956 = _916 + _949;
        float _957 = _928 + _952;
        float _958 = _900 * _946;
        uint _959 = asuint(_958);
        float _960 = _528 + _955;
        float _962 = _932 - abs(heap_tex2d(_789).Load(int3(uint2((int(_838) > int(_842)) ? _838 : _842, (int(_801) > int(_805)) ? _801 : _805), 0u)).x);
        float _964 = _932 - abs(heap_tex2d(_789).Load(int3(uint2((int(_847) > int(_851)) ? _847 : _851, (int(_860) > int(_864)) ? _860 : _864), 0u)).x);
        float _965 = 1.0f / _962;
        float _966 = _698 * _958;
        float _967 = _966 + 0.0f;
        float _968 = 1.0f / _964;
        float _969 = _695 * _958;
        float _970 = _969 + 0.0f;
        float _971 = 255.0f * _883.x;
        float _972 = 255.0f * _883.y;
        float _973 = 255.0f * _883.z;
        uint _978 = (uint(_972) << 8u) | uint(_971);
        float _979 = _900 * _965;
        float _980 = _900 * _968;
        float _981 = _528 + _944;
        float _982 = _694 * _958;
        float _983 = _982 + 0.0f;
        float _987 = (-0.0f) - _967;
        float _988 = _979 * _960;
        float _989 = _988 + _987;
        float _991 = (-0.0f) - _970;
        float _992 = _980 * _950;
        float _993 = _992 + _991;
        float _994 = _980 * _981;
        float _995 = _994 + _987;
        float _999 = (-0.0f) - _983;
        float _1000 = _979 * _957;
        float _1001 = _1000 + _999;
        float _1002 = _979 * _956;
        float _1003 = _1002 + _991;
        float _1004 = _989 * _993;
        float _1006 = 0.00024420025874860584735870361328125f * float(4095u & _978);
        float _1007 = _980 * _953;
        float _1008 = _1007 + _999;
        float _1009 = _1001 * _995;
        float _1010 = (-0.0f) - _1004;
        float _1011 = _1003 * _995;
        float _1012 = _1011 + _1010;
        float _1013 = 0.00024420025874860584735870361328125f * float((((uint(_973) << 16u) | _978) >> 12u) & 4095u);
        float _1014 = _1006 * 2.0f;
        float _1015 = _1014 + (-1.0f);
        float _1016 = _1003 * _1008;
        float _1017 = (-0.0f) - _1009;
        float _1018 = _989 * _1008;
        float _1019 = _1018 + _1017;
        float _1020 = _1012 * _1012;
        float _1021 = _1013 * 2.0f;
        float _1022 = _1021 + (-1.0f);
        float _1025 = 1.0f - abs(_1015);
        float _1026 = (-0.0f) - _1016;
        float _1027 = _1001 * _993;
        float _1028 = _1027 + _1026;
        uint _1029 = asuint(_1028);
        float _1030 = _1019 * _1019;
        float _1031 = _1030 + _1020;
        float _1034 = _1025 - abs(_1022);
        uint _1035 = asuint(_1034);
        float _1036 = _1028 * _1028;
        float _1037 = _1036 + _1031;
        float _1038 = rsqrt(_1037);
        float _1039 = (-0.0f) - _1034;
        float _1045 = clamp(((asuint(_1039) & 2147483647u) == 0u) ? _1039 : max(_1039, _1039), 0.0f, 1.0f);
        float _1047 = (-0.0f) - _1045;
        float _1048 = (0.0f <= _1022) ? _1047 : _1045;
        uint _1051 = 7u & _492;
        float _1052 = _1038 * _1012;
        float _1053 = _1022 + _1048;
        float _1058 = _1038 * _1019;
        float _1059 = _1038 * _1028;
        float _1061 = asfloat((_797 != _811) ? 3212836864u : 1065353216u);
        float _1062 = _1061 * _1052;
        float _1064 = _1061 * _1058;
        float _1065 = _1061 * _1059;
        bool _1066 = 4u == _1051;
        float _1067 = _1062 * _1062;
        float _1068 = _1015 + ((0.0f <= _1015) ? _1047 : _1045);
        float _1069 = _1053 * _1053;
        float _1070 = 1.0f - _888;
        uint _1071 = asuint(_1070);
        float _1072 = _1064 * _1064;
        float _1073 = _1072 + _1067;
        float _1074 = _1068 * _1068;
        float _1075 = _1074 + _1069;
        float _1076 = _1065 * _1065;
        float _1077 = _1076 + _1073;
        float _1078 = _1034 * _1034;
        float _1079 = _1078 + _1075;
        float _1080 = rsqrt(_1077);
        float _1081 = rsqrt(_1079);
        float _1082 = _1080 * _1062;
        float _1083 = _1080 * _1064;
        float _1084 = _1080 * _1065;
        float _1085 = _1068 * _1081;
        uint _1086 = asuint(_1085);
        float _1087 = _1053 * _1081;
        uint _1088 = asuint(_1087);
        float _1089 = _1034 * _1081;
        uint _1090 = asuint(_1089);
        bool _1091 = 0u == (128u & _766);
        uint _1815;
        uint _1816;
        uint _1817;
        uint _1818;
        uint _1819;
        uint _1820;
        uint _1821;
        uint _1822;
        uint _1823;
        uint _1824;
        uint _1825;
        uint _1826;
        if (_1091)
        {
            uint _1092 = 9216u & _766;
            bool _1094 = 0u == _1092;
            uint _1262;
            uint _1263;
            uint _1264;
            uint _1265;
            uint _1266;
            if (_1094)
            {
                uint _1095 = 5u & _766;
                bool _1096 = 5u == _1095;
                uint _1097 = _1096 ? _766 : _1035;
                uint _1098 = _1096 ? 0u : _1092;
                uint _1099 = _1096 ? 0u : _1095;
                uint _16391;
                uint _16395;
                uint _16399;
                uint _16403;
                uint _16407;
                if (_1096)
                {
                    _16391 = _1099;
                    _16395 = _1090;
                    _16399 = _1099;
                    _16403 = _1098;
                    _16407 = _1097;
                }
                else
                {
                    uint _1100 = 32769u & _766;
                    bool _1101 = 32769u == _1100;
                    uint _1102 = _1101 ? _766 : _1097;
                    uint _1103 = _1101 ? 0u : _1098;
                    uint _1104 = _1101 ? 0u : _1100;
                    uint _16390;
                    uint _16394;
                    uint _16398;
                    uint _16402;
                    uint _16406;
                    if (_1101)
                    {
                        _16390 = _1104;
                        _16394 = _1090;
                        _16398 = _1104;
                        _16402 = _1103;
                        _16406 = _1102;
                    }
                    else
                    {
                        uint _1105 = 3u & _766;
                        bool _1106 = 3u == _1105;
                        uint _1107 = _1106 ? _766 : _1102;
                        uint _1108 = _1106 ? 0u : _1103;
                        uint _1109 = _1106 ? 0u : _1105;
                        uint _16389;
                        uint _16393;
                        uint _16397;
                        uint _16401;
                        uint _16405;
                        if (_1106)
                        {
                            _16389 = _1109;
                            _16393 = _1090;
                            _16397 = _1109;
                            _16401 = _1108;
                            _16405 = _1107;
                        }
                        else
                        {
                            uint _1110 = 4097u & _766;
                            bool _1111 = 4097u == _1110;
                            uint _1112 = _1111 ? _766 : _1107;
                            uint _1113 = _1111 ? 0u : _1108;
                            uint _1114 = _1111 ? 0u : _1110;
                            uint _16388;
                            uint _16392;
                            uint _16396;
                            uint _16400;
                            uint _16404;
                            if (_1111)
                            {
                                _16388 = _1114;
                                _16392 = _1090;
                                _16396 = _1114;
                                _16400 = _1113;
                                _16404 = _1112;
                            }
                            else
                            {
                                bool _1116 = 12u == (12u & _766);
                                uint _1162;
                                uint _1163;
                                uint _1164;
                                if (_1116)
                                {
                                    bool _1118 = 0u == (32u & _766);
                                    uint _1119 = _1118 ? 0u : _1113;
                                    uint _1157;
                                    uint _1158;
                                    if (_1118)
                                    {
                                        _1157 = _1090;
                                        _1158 = _1119;
                                    }
                                    else
                                    {
                                        float _1120 = 255.0f * _479;
                                        float _1121 = 255.0f * _481;
                                        uint _1123 = uint(_1121);
                                        bool _1126 = 32767u < ((_1123 << 8u) + uint(_1120));
                                        uint _1142;
                                        if (_1126)
                                        {
                                            uint _1133 = min(asuint(asfloat(_54.Load<uint>((_420 >> 2u) * 4 + 0))), 999999u);
                                            _1142 = asuint(asfloat(heap_srv_raw(_1133).Load<uint>(shifted(_1133, (min(1504u, 2147483584u) >> 2u) * 4 + 0))));
                                        }
                                        else
                                        {
                                            _1142 = _1119;
                                        }
                                        uint _16424;
                                        uint _16425;
                                        if (_1126)
                                        {
                                            _16424 = _1123;
                                            _16425 = _1142;
                                        }
                                        else
                                        {
                                            uint _1148 = min(asuint(asfloat(_54.Load<uint>((_420 >> 2u) * 4 + 0))), 999999u);
                                            _16424 = _1123;
                                            _16425 = asuint(asfloat(heap_srv_raw(_1148).Load<uint>(shifted(_1148, (min(1508u, 2147483584u) >> 2u) * 4 + 0))));
                                        }
                                        _1157 = _16424;
                                        _1158 = _16425;
                                    }
                                    _1162 = _1157;
                                    _1163 = _1158;
                                    _1164 = (0.0f < _487) ? (16u | _766) : _766;
                                }
                                else
                                {
                                    _1162 = _1090;
                                    _1163 = _1113;
                                    _1164 = _1112;
                                }
                                uint _1254;
                                uint _1255;
                                uint _1256;
                                uint _1257;
                                if (_1116)
                                {
                                    _1254 = _1162;
                                    _1255 = _488;
                                    _1256 = _1163;
                                    _1257 = _1164;
                                }
                                else
                                {
                                    uint _1165 = 10u & _766;
                                    bool _1166 = 10u == _1165;
                                    uint _1167 = 16u | _766;
                                    bool _1169 = 0.0f < _487;
                                    uint _16408;
                                    uint _16409;
                                    uint _16411;
                                    if (_1166)
                                    {
                                        _16408 = _1162;
                                        _16409 = _488;
                                        _16411 = _1166 ? ((_1166 && _1169) ? (_1166 ? _1167 : _1165) : _766) : _1164;
                                    }
                                    else
                                    {
                                        uint _1173 = 32832u & _766;
                                        uint _1248;
                                        uint _1249;
                                        uint _1250;
                                        if (32832u != _1173)
                                        {
                                            uint _1175 = 4096u & _766;
                                            bool _1176 = 0u == _1175;
                                            uint _1222;
                                            uint _1223;
                                            uint _1224;
                                            if (_1176)
                                            {
                                                uint _1177 = 16u & _766;
                                                bool _1178 = 0u == _1177;
                                                uint _1198;
                                                uint _1199;
                                                uint _1200;
                                                if (_1178)
                                                {
                                                    uint _1179 = 16896u & _766;
                                                    uint _16421;
                                                    uint _16422;
                                                    uint _16423;
                                                    if (0u == _1179)
                                                    {
                                                        uint _1182 = 1u & _766;
                                                        bool _1183 = 0u == _1182;
                                                        uint _1185 = _1183 ? _1167 : _1179;
                                                        bool _1187 = _1183 && ((0u != _766) && _1169);
                                                        bool _1192 = !_1183;
                                                        _16421 = _1192 ? 0u : (_1183 ? (_1187 ? _488 : 0u) : _1182);
                                                        _16422 = _1185;
                                                        _16423 = _1192 ? _766 : (_1183 ? (_1187 ? _1185 : _766) : _766);
                                                    }
                                                    else
                                                    {
                                                        _16421 = 0u;
                                                        _16422 = _1179;
                                                        _16423 = _766;
                                                    }
                                                    _1198 = _16421;
                                                    _1199 = _16422;
                                                    _1200 = _16423;
                                                }
                                                else
                                                {
                                                    _1198 = _1177;
                                                    _1199 = _1173;
                                                    _1200 = _766;
                                                }
                                                uint _16418;
                                                uint _16419;
                                                uint _16420;
                                                if (_1178)
                                                {
                                                    _16418 = _1198;
                                                    _16419 = _1199;
                                                    _16420 = _1200;
                                                }
                                                else
                                                {
                                                    bool _1201 = 27u == _693;
                                                    float _1202 = 255.0f * _487;
                                                    float _1216 = 0.066666670143604278564453125f * asfloat(_1201 ? asuint(float((_1201 ? (((_1201 ? uint(asfloat(_1201 ? asuint(_1202) : _1198)) : _1198) >> 4u) & 15u) : _1198) & 255u)) : _1198);
                                                    _16418 = _1201 ? asuint(_1216) : _488;
                                                    _16419 = _1199;
                                                    _16420 = _766;
                                                }
                                                _1222 = _16418;
                                                _1223 = _16419;
                                                _1224 = _16420;
                                            }
                                            else
                                            {
                                                _1222 = _1175;
                                                _1223 = _1173;
                                                _1224 = _766;
                                            }
                                            uint _16413;
                                            uint _16415;
                                            uint _16417;
                                            if (_1176)
                                            {
                                                _16413 = _1222;
                                                _16415 = _1223;
                                                _16417 = _1224;
                                            }
                                            else
                                            {
                                                uint _1226 = 1u & (_766 >> 17u);
                                                uint _16412;
                                                uint _16414;
                                                uint _16416;
                                                if (1u == _1226)
                                                {
                                                    float _1228 = 255.0f * _487;
                                                    uint _1232 = uint((_487 == 0.0f) ? 0.0f : _1228);
                                                    bool _1234 = 1u == (1u & (_766 >> 4u));
                                                    float _1243 = 0.066666670143604278564453125f * asfloat(_1234 ? asuint(float((_1234 ? ((_1232 >> 4u) & 15u) : 0u) & 255u)) : 0u);
                                                    _16412 = _1234 ? asuint(_1243) : 0u;
                                                    _16414 = _1232;
                                                    _16416 = _766;
                                                }
                                                else
                                                {
                                                    _16412 = 0u;
                                                    _16414 = _1226;
                                                    _16416 = _766;
                                                }
                                                _16413 = _16412;
                                                _16415 = _16414;
                                                _16417 = _16416;
                                            }
                                            _1248 = _16413;
                                            _1249 = _16415;
                                            _1250 = _16417;
                                        }
                                        else
                                        {
                                            _1248 = 0u;
                                            _1249 = _1173;
                                            _1250 = _766;
                                        }
                                        _16408 = _1249;
                                        _16409 = _1248;
                                        _16411 = _1250;
                                    }
                                    _1254 = _16408;
                                    _1255 = _16409;
                                    _1256 = 0u;
                                    _1257 = _16411;
                                }
                                _16388 = _1255;
                                _16392 = _1254;
                                _16396 = _1255;
                                _16400 = _1256;
                                _16404 = _1257;
                            }
                            _16389 = _16388;
                            _16393 = _16392;
                            _16397 = _16396;
                            _16401 = _16400;
                            _16405 = _16404;
                        }
                        _16390 = _16389;
                        _16394 = _16393;
                        _16398 = _16397;
                        _16402 = _16401;
                        _16406 = _16405;
                    }
                    _16391 = _16390;
                    _16395 = _16394;
                    _16399 = _16398;
                    _16403 = _16402;
                    _16407 = _16406;
                }
                _1262 = _16391;
                _1263 = _16395;
                _1264 = _16399;
                _1265 = _16403;
                _1266 = _16407;
            }
            else
            {
                _1262 = _1086;
                _1263 = _1090;
                _1264 = _488;
                _1265 = _1092;
                _1266 = _1035;
            }
            uint _16336;
            uint _16337;
            uint _16338;
            uint _16339;
            uint _16340;
            uint _16342;
            uint _16343;
            uint _16344;
            uint _16346;
            if (_1094)
            {
                _16336 = _1266;
                _16337 = _700;
                _16338 = _704;
                _16339 = _706;
                _16340 = _708;
                _16342 = _480;
                _16343 = _1264;
                _16344 = _1265;
                _16346 = _1029;
            }
            else
            {
                float _1280 = _534 * _343;
                float _1281 = _1280 + _661;
                uint _1282 = uint(_1281);
                uint _1291 = (1u << (_1282 & 31u)) & asuint(heap_buf(min(asuint(asfloat(_54.Load<uint>((min((((_119 + 416u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(min((_1282 >> 5u), 134217727u)).x);
                uint _1292 = 8192u & _766;
                bool _1294 = 0u != _1291;
                bool _1295 = 0u == _1292;
                uint _1694;
                uint _1695;
                uint _1696;
                uint _1697;
                uint _1698;
                uint _1699;
                uint _1700;
                uint _1701;
                uint _1702;
                uint _1703;
                uint _1704;
                uint _1705;
                uint _1706;
                uint _1707;
                uint _1708;
                if (_1295)
                {
                    uint _16359;
                    uint _16360;
                    uint _16361;
                    uint _16362;
                    uint _16364;
                    uint _16365;
                    uint _16366;
                    uint _16367;
                    uint _16368;
                    uint _16369;
                    uint _16370;
                    uint _16371;
                    uint _16372;
                    uint _16373;
                    if (1u == (1u & (_766 >> 10u)))
                    {
                        uint _1304 = min(asuint(asfloat(_54.Load<uint>((_420 >> 2u) * 4 + 0))), 999999u);
                        float _1306 = 255.0f * _409;
                        float _1307 = 255.0f * _477;
                        float _1309 = 255.0f * _476;
                        uint _1310 = uint(_1307);
                        uint _1317 = ((_1310 << 8u) & 1792u) | uint(_1309);
                        bool _1328 = 2047u != _1317;
                        uint _1506;
                        uint _1507;
                        uint _1508;
                        uint _1509;
                        uint _1510;
                        uint _1511;
                        uint _1512;
                        uint _1513;
                        uint _1514;
                        uint _1515;
                        uint _1516;
                        uint _1517;
                        uint _1518;
                        uint _1519;
                        if (_1328)
                        {
                            uint _1339 = min(asuint(asfloat(_54.Load<uint>((min((((_119 + 992u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
                            uint _1340 = _1317 * 32u;
                            uint _1343 = min(_1340, 2147483584u) >> 2u;
                            float3 _1354 = asfloat(uint3(heap_srv_raw(_1339).Load<uint>(shifted(_1339, _1343 * 4 + 0)), heap_srv_raw(_1339).Load<uint>(shifted(_1339, (_1343 + 1u) * 4 + 0)), heap_srv_raw(_1339).Load<uint>(shifted(_1339, (_1343 + 2u) * 4 + 0))));
                            float _1355 = _1354.x;
                            float _1356 = _1354.y;
                            float _1357 = _1354.z;
                            uint _1360 = min((_1340 + 12u), 2147483584u) >> 2u;
                            float3 _1370 = asfloat(uint3(heap_srv_raw(_1339).Load<uint>(shifted(_1339, _1360 * 4 + 0)), heap_srv_raw(_1339).Load<uint>(shifted(_1339, (_1360 + 1u) * 4 + 0)), heap_srv_raw(_1339).Load<uint>(shifted(_1339, (_1360 + 2u) * 4 + 0))));
                            float _1371 = _1370.x;
                            uint _1372 = asuint(_1371);
                            float _1373 = _1370.y;
                            uint _1374 = asuint(_1373);
                            float _1375 = _1370.z;
                            uint _1376 = asuint(_1375);
                            float _1377 = _1356 * _1373;
                            float _1378 = _1356 * _1371;
                            float _1379 = _1355 * _1371;
                            float _1380 = _1379 + _1377;
                            float _1381 = (-0.0f) - _1378;
                            float _1382 = _1355 * _1373;
                            float _1383 = _1382 + _1381;
                            float _1384 = _1357 * _1375;
                            float _1385 = _1384 + _1380;
                            float _1386 = (-0.0f) - _1373;
                            float _1387 = _1386 * _1385;
                            float _1388 = _1387 + _1356;
                            uint _1389 = asuint(_1388);
                            float _1390 = (-0.0f) - _1371;
                            float _1391 = _1390 * _1385;
                            float _1392 = _1391 + _1355;
                            float _1393 = (-0.0f) - _1375;
                            float _1394 = _1393 * _1385;
                            float _1395 = _1394 + _1357;
                            float _1396 = _1355 * _1375;
                            float _1397 = _1388 * _1388;
                            float _1398 = (-0.0f) - _1396;
                            float _1399 = _1357 * _1371;
                            float _1400 = _1399 + _1398;
                            float _1401 = _1392 * _1392;
                            float _1402 = _1401 + _1397;
                            float _1403 = _1395 * _1395;
                            float _1404 = _1403 + _1402;
                            float _1405 = rsqrt(_1404);
                            float _1406 = _1392 * _1405;
                            uint _1407 = asuint(_1406);
                            float _1408 = _1388 * _1405;
                            uint _1409 = asuint(_1408);
                            float _1410 = _1395 * _1405;
                            uint _1411 = asuint(_1410);
                            float _1412 = _1357 * _1373;
                            float _1413 = (-0.0f) - _1412;
                            float _1414 = _1356 * _1375;
                            float _1415 = _1414 + _1413;
                            float _1416 = _1400 * _1400;
                            float _1417 = _1415 * _1415;
                            float _1418 = _1417 + _1416;
                            float _1419 = _1383 * _1383;
                            float _1420 = _1419 + _1418;
                            float _1421 = rsqrt(_1420);
                            float _1422 = _1421 * _1415;
                            uint _1423 = asuint(_1422);
                            float _1424 = _1421 * _1400;
                            uint _1425 = asuint(_1424);
                            float _1426 = _1421 * _1383;
                            uint _1427 = asuint(_1426);
                            uint _16374;
                            uint _16375;
                            uint _16376;
                            uint _16377;
                            uint _16378;
                            uint _16379;
                            uint _16380;
                            uint _16381;
                            uint _16382;
                            uint _16383;
                            uint _16384;
                            uint _16385;
                            uint _16386;
                            uint _16387;
                            if (1.0f > _479)
                            {
                                uint4 _1443 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((min((((_119 + 5568u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 3u));
                                float _1459 = 1.0f - _479;
                                float _1460 = asfloat(_1443.w);
                                float _1461 = _1460 * _485;
                                float _1462 = _1460 * _486;
                                float4 _1466 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_119 + 1472u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).SampleLevel(_74, float2(_1461, _1462), 0.0f);
                                float _1471 = _1466.y * 2.0f;
                                float _1472 = _1471 + (-1.0f);
                                float _1473 = _1466.x * 2.0f;
                                float _1474 = _1473 + (-1.0f);
                                float _1475 = asfloat(_1443.z);
                                float _1476 = _1475 * _1472;
                                float _1477 = _1475 * _1474;
                                float _1478 = _1424 * _1476;
                                float _1479 = _1422 * _1476;
                                float _1480 = _1426 * _1476;
                                float _1481 = _1408 * _1477;
                                float _1482 = _1481 + _1478;
                                float _1483 = _1406 * _1477;
                                float _1484 = _1483 + _1479;
                                float _1485 = _1410 * _1477;
                                float _1486 = _1485 + _1480;
                                float _1487 = _1459 * _1482;
                                float _1488 = _1487 + _705;
                                float _1489 = _1459 * _1484;
                                float _1490 = _1489 + _707;
                                float _1491 = _1459 * _1486;
                                float _1492 = _1491 + _703;
                                float _1494 = _1488 * _1488;
                                float _1495 = _1490 * _1490;
                                float _1496 = _1495 + _1494;
                                float _1497 = _1492 * _1492;
                                float _1498 = _1497 + _1496;
                                float _1499 = rsqrt(_1498);
                                float _1500 = _1499 * _1490;
                                float _1502 = _1499 * _1488;
                                float _1504 = _1499 * _1492;
                                _16374 = asuint(_1492);
                                _16375 = _1411;
                                _16376 = _1389;
                                _16377 = asuint(_1504);
                                _16378 = _1372;
                                _16379 = _1374;
                                _16380 = _1376;
                                _16381 = _1423;
                                _16382 = _1425;
                                _16383 = asuint(_1502);
                                _16384 = asuint(_1500);
                                _16385 = _1409;
                                _16386 = _1407;
                                _16387 = _1427;
                            }
                            else
                            {
                                _16374 = _480;
                                _16375 = _1411;
                                _16376 = _1389;
                                _16377 = _704;
                                _16378 = _1372;
                                _16379 = _1374;
                                _16380 = _1376;
                                _16381 = _1423;
                                _16382 = _1425;
                                _16383 = _706;
                                _16384 = _708;
                                _16385 = _1409;
                                _16386 = _1407;
                                _16387 = _1427;
                            }
                            _1506 = _16374;
                            _1507 = _16375;
                            _1508 = _16376;
                            _1509 = _16377;
                            _1510 = _16378;
                            _1511 = _16379;
                            _1512 = _16380;
                            _1513 = _16381;
                            _1514 = _16382;
                            _1515 = _16383;
                            _1516 = _16384;
                            _1517 = _16385;
                            _1518 = _16386;
                            _1519 = _16387;
                        }
                        else
                        {
                            _1506 = _480;
                            _1507 = 0u;
                            _1508 = _410;
                            _1509 = _704;
                            _1510 = 0u;
                            _1511 = 0u;
                            _1512 = 1065353216u;
                            _1513 = 0u;
                            _1514 = 1065353216u;
                            _1515 = _706;
                            _1516 = _708;
                            _1517 = 0u;
                            _1518 = 1065353216u;
                            _1519 = 0u;
                        }
                        float _1520 = asfloat(_1515);
                        float _1521 = _1087 - _1520;
                        float _1523 = asfloat(_1516);
                        float _1524 = asfloat(_1262) - _1523;
                        float _1526 = asfloat(_1509);
                        float _1527 = asfloat(_1263) - _1526;
                        float _1528 = asfloat((0u == (8u & _1310)) ? _480 : 0u);
                        float _1531 = _1070 * _1521;
                        float _1532 = _1531 + _1520;
                        float _1533 = _1070 * _1524;
                        float _1534 = _1533 + _1523;
                        float _1535 = _1070 * _1527;
                        float _1536 = _1535 + _1526;
                        float _1538 = _1532 * _1532;
                        float _1539 = _1534 * _1534;
                        float _1540 = _1539 + _1538;
                        float _1541 = _1536 * _1536;
                        float _1542 = _1541 + _1540;
                        float _1543 = rsqrt(_1542);
                        float _1544 = _1534 * _1543;
                        float _1546 = _1532 * _1543;
                        float _1548 = _1536 * _1543;
                        uint _1673;
                        uint _1674;
                        uint _1675;
                        uint _1676;
                        uint _1677;
                        uint _1678;
                        uint _1679;
                        if ((0.01960784383118152618408203125f < _1528) ? (!_1328) : true)
                        {
                            _1673 = _1506;
                            _1674 = _1508;
                            _1675 = _704;
                            _1676 = _1513;
                            _1677 = _708;
                            _1678 = _706;
                            _1679 = 1u | _766;
                        }
                        else
                        {
                            float _1553 = _486 * 2.0f;
                            float _1554 = _1553 + (-1.0f);
                            float _1556 = _485 * 2.0f;
                            float _1557 = _1556 + (-1.0f);
                            uint4 _1571 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((min((((_119 + 5568u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 5u));
                            float _1578 = _1554 * asfloat(_1514);
                            float _1579 = _1554 * _1554;
                            float _1581 = _1554 * asfloat(_1513);
                            float _1583 = _1554 * asfloat(_1519);
                            float _1585 = _1557 * asfloat(_1517);
                            float _1586 = _1585 + _1578;
                            float _1587 = _1557 * _1557;
                            float _1588 = _1587 + _1579;
                            float _1590 = _1557 * asfloat(_1518);
                            float _1591 = _1590 + _1581;
                            float _1593 = _1557 * asfloat(_1507);
                            float _1594 = _1593 + _1583;
                            float _1595 = _1586 * _1586;
                            float _1597 = _1591 * _1591;
                            float _1598 = _1597 + _1595;
                            float _1599 = _1594 * _1594;
                            float _1600 = _1599 + _1598;
                            float _1602 = sqrt(_1588) * asfloat(_1571.x);
                            float _1606 = (-0.0f) - rsqrt(_1600);
                            float _1607 = asfloat(_1511);
                            float _1608 = (-0.0f) - _1607;
                            float _1609 = _1586 * _1606;
                            float _1610 = _1609 + _1608;
                            float _1611 = asfloat(_1510);
                            float _1612 = (-0.0f) - _1611;
                            float _1613 = _1591 * _1606;
                            float _1614 = _1613 + _1612;
                            float _1615 = asfloat(_1512);
                            float _1616 = (-0.0f) - _1615;
                            float _1617 = _1594 * _1606;
                            float _1618 = _1617 + _1616;
                            float _1620 = asfloat(_1571.z) * log2(clamp(_1602, 0.0f, 1.0f));
                            float _1621 = asfloat(_1571.y);
                            float _1622 = _1621 * _1610;
                            float _1623 = _1622 + _1607;
                            float _1624 = _1621 * _1614;
                            float _1625 = _1624 + _1611;
                            float _1626 = _1621 * _1618;
                            float _1627 = _1626 + _1615;
                            float _1628 = exp2(_1620);
                            float _1629 = _1607 - _1623;
                            float _1630 = _1611 - _1625;
                            float _1631 = _1615 - _1627;
                            float _1632 = _1629 * _1628;
                            float _1633 = _1632 + _1623;
                            float _1635 = _1630 * _1628;
                            float _1636 = _1635 + _1625;
                            float _1637 = _1631 * _1628;
                            float _1638 = _1637 + _1627;
                            float _1639 = _1633 * _1633;
                            float _1640 = _1636 * _1636;
                            float _1641 = _1640 + _1639;
                            float _1642 = _1638 * _1638;
                            float _1643 = _1642 + _1641;
                            float _1644 = rsqrt(_1643);
                            float _1645 = (-0.0f) - _705;
                            float _1646 = _1633 * _1644;
                            float _1647 = _1646 + _1645;
                            float _1648 = (-0.0f) - _707;
                            float _1649 = _1636 * _1644;
                            float _1650 = _1649 + _1648;
                            float _1651 = (-0.0f) - _703;
                            float _1652 = _1638 * _1644;
                            float _1653 = _1652 + _1651;
                            float _1654 = _1528 * _1647;
                            float _1655 = _1654 + _705;
                            float _1656 = _1528 * _1650;
                            float _1657 = _1656 + _707;
                            float _1658 = _1655 * _1655;
                            float _1659 = _1528 * _1653;
                            float _1660 = _1659 + _703;
                            float _1661 = _1657 * _1657;
                            float _1662 = _1661 + _1658;
                            float _1663 = _1660 * _1660;
                            float _1664 = _1663 + _1662;
                            float _1666 = rsqrt(_1664);
                            float _1667 = _1666 * _1657;
                            float _1669 = _1666 * _1655;
                            float _1671 = _1666 * _1660;
                            _1673 = asuint(_1664);
                            _1674 = asuint(_1554);
                            _1675 = asuint(_1671);
                            _1676 = asuint(_1633);
                            _1677 = asuint(_1667);
                            _1678 = asuint(_1669);
                            _1679 = 2053u | _766;
                        }
                        _16359 = asuint(_1544);
                        _16360 = asuint(_1548);
                        _16361 = 0u;
                        _16362 = _1673;
                        _16364 = asuint(asfloat(heap_srv_raw(_1304).Load<uint>(shifted(_1304, (min(1500u, 2147483584u) >> 2u) * 4 + 0))));
                        _16365 = _1674;
                        _16366 = asuint(_1546);
                        _16367 = (uint(_1306) >> 6u) & 1u;
                        _16368 = _1675;
                        _16369 = _1071;
                        _16370 = _1676;
                        _16371 = _1677;
                        _16372 = _1678;
                        _16373 = _1679;
                    }
                    else
                    {
                        _16359 = _1262;
                        _16360 = _1263;
                        _16361 = _700;
                        _16362 = _480;
                        _16364 = 0u;
                        _16365 = _410;
                        _16366 = _1088;
                        _16367 = 0u;
                        _16368 = _704;
                        _16369 = 0u;
                        _16370 = _1029;
                        _16371 = _708;
                        _16372 = _706;
                        _16373 = _766;
                    }
                    _1694 = _16359;
                    _1695 = _16360;
                    _1696 = _16361;
                    _1697 = _16362;
                    _1698 = 0u;
                    _1699 = _16364;
                    _1700 = _16365;
                    _1701 = _16366;
                    _1702 = _16367;
                    _1703 = _16368;
                    _1704 = _16369;
                    _1705 = _16370;
                    _1706 = _16371;
                    _1707 = _16372;
                    _1708 = _16373;
                }
                else
                {
                    _1694 = _1262;
                    _1695 = _1263;
                    _1696 = _700;
                    _1697 = _480;
                    _1698 = _1292;
                    _1699 = _1265;
                    _1700 = _410;
                    _1701 = _1088;
                    _1702 = asuint(_1045);
                    _1703 = asuint(_989);
                    _1704 = asuint(_1048);
                    _1705 = _1029;
                    _1706 = 0u;
                    _1707 = asuint(_1022);
                    _1708 = _1266;
                }
                uint _1757;
                uint _1758;
                uint _1759;
                uint _1760;
                uint _1761;
                uint _1762;
                uint _1763;
                uint _1764;
                uint _1765;
                uint _1766;
                uint _1767;
                uint _1768;
                if (_1295)
                {
                    _1757 = _1694;
                    _1758 = _1695;
                    _1759 = _1696;
                    _1760 = _1698;
                    _1761 = _1699;
                    _1762 = _1701;
                    _1763 = _1702;
                    _1764 = _1703;
                    _1765 = _1704;
                    _1766 = _1706;
                    _1767 = _1707;
                    _1768 = _1708;
                }
                else
                {
                    float _1709 = 255.0f * _476;
                    uint _1710 = 16u | _766;
                    uint _1711 = uint(_1709);
                    uint _1713 = 127u & _1711;
                    bool _1717 = 0u != ((_1711 & 128u) | _1291);
                    float _1719 = 255.0f * asfloat(_1700);
                    uint _1727 = _1717 ? (((_1717 ? uint(asfloat(_1717 ? asuint(_1719) : _766)) : _766) >> 6u) & 1u) : 0u;
                    uint _16347;
                    uint _16348;
                    uint _16350;
                    uint _16351;
                    uint _16352;
                    uint _16353;
                    uint _16354;
                    uint _16355;
                    uint _16356;
                    uint _16357;
                    uint _16358;
                    if (_1294)
                    {
                        float _1729 = asfloat(_1701) - _705;
                        float _1731 = asfloat(_1694) - _707;
                        float _1733 = asfloat(_1695) - _703;
                        float _1734 = asfloat(_1294 ? _1071 : 0u);
                        float _1735 = _1729 * _1734;
                        float _1736 = _1735 + _705;
                        float _1737 = _1731 * _1734;
                        float _1738 = _1737 + _707;
                        float _1739 = _1733 * _1734;
                        float _1740 = _1739 + _703;
                        float _1741 = _1736 * _1736;
                        float _1742 = _1738 * _1738;
                        float _1743 = _1742 + _1741;
                        float _1744 = _1740 * _1740;
                        float _1745 = _1744 + _1743;
                        float _1746 = rsqrt(_1745);
                        float _1747 = _1738 * _1746;
                        float _1749 = _1736 * _1746;
                        float _1751 = _1740 * _1746;
                        _16347 = asuint(_1747);
                        _16348 = asuint(_1751);
                        _16350 = _482;
                        _16351 = _1713;
                        _16352 = asuint(_1749);
                        _16353 = _1727;
                        _16354 = _704;
                        _16355 = _1071;
                        _16356 = _708;
                        _16357 = _706;
                        _16358 = _1710;
                    }
                    else
                    {
                        _16347 = _1694;
                        _16348 = _1695;
                        _16350 = _482;
                        _16351 = _1713;
                        _16352 = _1701;
                        _16353 = _1727;
                        _16354 = _704;
                        _16355 = 0u;
                        _16356 = _708;
                        _16357 = _706;
                        _16358 = _1710;
                    }
                    _1757 = _16347;
                    _1758 = _16348;
                    _1759 = 0u;
                    _1760 = _16350;
                    _1761 = _16351;
                    _1762 = _16352;
                    _1763 = _16353;
                    _1764 = _16354;
                    _1765 = _16355;
                    _1766 = _16356;
                    _1767 = _16357;
                    _1768 = _16358;
                }
                uint _1803;
                uint _1804;
                uint _1805;
                if ((0u == _1763) || (0u == ((_1768 & 1024u) | _1291)))
                {
                    _1803 = _1764;
                    _1804 = _1766;
                    _1805 = _1767;
                }
                else
                {
                    float _1776 = asfloat(_1767);
                    float _1777 = asfloat(_1762) - _1776;
                    float _1779 = asfloat(_1766);
                    float _1780 = asfloat(_1757) - _1779;
                    float _1782 = asfloat(_1764);
                    float _1783 = asfloat(_1758) - _1782;
                    float _1784 = asfloat(_1765);
                    float _1785 = _1777 * _1784;
                    float _1786 = _1785 + _1776;
                    float _1787 = _1780 * _1784;
                    float _1788 = _1787 + _1779;
                    float _1789 = _1783 * _1784;
                    float _1790 = _1789 + _1782;
                    float _1791 = _1786 * _1786;
                    float _1792 = _1788 * _1788;
                    float _1793 = _1792 + _1791;
                    float _1794 = _1790 * _1790;
                    float _1795 = _1794 + _1793;
                    float _1796 = rsqrt(_1795);
                    float _1797 = _1788 * _1796;
                    float _1799 = _1786 * _1796;
                    float _1801 = _1790 * _1796;
                    _1803 = asuint(_1801);
                    _1804 = asuint(_1797);
                    _1805 = asuint(_1799);
                }
                _16336 = _1768;
                _16337 = _1759;
                _16338 = _1803;
                _16339 = _1805;
                _16340 = _1804;
                _16342 = _1697;
                _16343 = _1760;
                _16344 = _1761;
                _16346 = _1705;
            }
            _1815 = 0u;
            _1816 = _16336;
            _1817 = _16337;
            _1818 = _16338;
            _1819 = _16339;
            _1820 = _16340;
            _1821 = 0u;
            _1822 = _16342;
            _1823 = _16343;
            _1824 = _16344;
            _1825 = 1065353216u;
            _1826 = _16346;
        }
        else
        {
            _1815 = _1086;
            _1816 = _766;
            _1817 = _700;
            _1818 = _704;
            _1819 = _706;
            _1820 = _708;
            _1821 = asuint(_477);
            _1822 = _480;
            _1823 = _488;
            _1824 = asuint(_888);
            _1825 = _1071;
            _1826 = _1029;
        }
        uint _1862;
        uint _1863;
        uint _1864;
        uint _1865;
        if (_1091)
        {
            _1862 = _1815;
            _1863 = _1821;
            _1864 = _1824;
            _1865 = _1825;
        }
        else
        {
            float _1828 = asfloat(_1822) * 2.0f;
            float _1829 = _1828 + (-1.0f);
            float _1830 = _481 * 2.0f;
            float _1831 = _1830 + (-1.0f);
            float _1833 = 1.0f - abs(_1829);
            float _1836 = _1833 - abs(_1831);
            float _1837 = (-0.0f) - _1836;
            float _1843 = clamp(((asuint(_1837) & 2147483647u) == 0u) ? _1837 : max(_1837, _1837), 0.0f, 1.0f);
            float _1844 = (-0.0f) - _1843;
            float _1847 = _1831 + ((0.0f <= _1831) ? _1844 : _1843);
            float _1849 = _1829 + ((0.0f <= _1829) ? _1844 : _1843);
            float _1850 = _1847 * _1847;
            float _1851 = _1849 * _1849;
            float _1852 = _1851 + _1850;
            float _1853 = _1836 * _1836;
            float _1854 = _1853 + _1852;
            float _1855 = rsqrt(_1854);
            float _1856 = _1849 * _1855;
            float _1858 = _1847 * _1855;
            float _1860 = _1836 * _1855;
            _1862 = asuint(_1858);
            _1863 = asuint(_1856);
            _1864 = 0u;
            _1865 = asuint(_1860);
        }
        uint _1866 = 128u & _1816;
        bool _1867 = 5u == _1051;
        bool _1871 = _1867 || (0u == _1866);
        uint _1872 = _1871 ? _1819 : _1862;
        uint _1873 = _1871 ? _1818 : _1865;
        uint _1874 = _1871 ? _1820 : _1863;
        GroupMemoryBarrierWithGroupSync();
        uint _13533;
        uint _13534;
        uint _13535;
        uint _13536;
        uint _13537;
        uint _13538;
        if ((_540 <= _343) || (_534 <= _661))
        {
            _13533 = asuint(_343);
            _13534 = asuint(_661);
            _13535 = _1862;
            _13536 = 3296329728u;
            _13537 = 0u;
            _13538 = 0u;
        }
        else
        {
            uint _1881 = min(asuint(asfloat(_54.Load<uint>((_180 >> 2u) * 4 + 0))), 999999u);
            uint _1883 = _219 + 104u;
            float _1885 = _314 - _966;
            float _1887 = _308 - _982;
            float _1889 = _302 - _969;
            uint _1903 = asuint(asfloat(heap_srv_raw(_1881).Load<uint>(shifted(_1881, (min((_1883 + 4u), 2147483584u) >> 2u) * 4 + 0))));
            uint _15980;
            uint _15988;
            uint _15996;
            uint _16004;
            uint _16012;
            uint _16020;
            if (((_1903 >> 21u) & 1u) == 0u)
            {
                _15980 = asuint(_1889);
                _15988 = asuint(_1887);
                _15996 = asuint(_1885);
                _16004 = 3296329728u;
                _16012 = 0u;
                _16020 = 1065353216u;
            }
            else
            {
                uint _1912 = min(asuint(asfloat(_54.Load<uint>((_180 >> 2u) * 4 + 0))), 999999u);
                uint _1914 = _219 + 20u;
                uint _1920 = asuint(asfloat(heap_srv_raw(_1912).Load<uint>(shifted(_1912, (min(_1914, 2147483584u) >> 2u) * 4 + 0))));
                uint _1927 = asuint(asfloat(heap_srv_raw(_1912).Load<uint>(shifted(_1912, (min((_1914 + 4u), 2147483584u) >> 2u) * 4 + 0))));
                uint _15979;
                uint _15987;
                uint _15995;
                uint _16003;
                uint _16011;
                uint _16019;
                if ((_1927 & 268435456u) == 0u)
                {
                    _15979 = 0u;
                    _15987 = 0u;
                    _15995 = 0u;
                    _16003 = 3296329728u;
                    _16011 = 0u;
                    _16019 = 1065353216u;
                }
                else
                {
                    uint _1936 = min(asuint(asfloat(_54.Load<uint>((_180 >> 2u) * 4 + 0))), 999999u);
                    uint _1938 = _219 + 32u;
                    float _1964 = 0.5f * _958;
                    float2 _1968 = spvUnpackHalf2x16(asuint(asfloat(heap_srv_raw(_1881).Load<uint>(shifted(_1881, (min(_1883, 2147483584u) >> 2u) * 4 + 0)))) & 65535u);
                    float _1969 = _1968.x;
                    float _1972 = 0.004999999888241291046142578125f * _1964;
                    float _1974 = _1972 + 0.0f;
                    uint _1981 = asuint(asfloat(heap_srv_raw(_1936).Load<uint>(shifted(_1936, (min(_1938, 2147483584u) >> 2u) * 4 + 0))));
                    uint _1988 = asuint(asfloat(heap_srv_raw(_1936).Load<uint>(shifted(_1936, (min((_1938 + 4u), 2147483584u) >> 2u) * 4 + 0))));
                    uint _2013 = min((((_119 + 1344u) >> 5u) << 2u), 2147483584u);
                    uint _2027 = asuint(heap_buf(min(asuint(asfloat(_54.Load<uint>((min((((_119 + 1312u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(min((((16256u & (uint(_663) << 7u)) | (127u & uint(_667))) | ((_324 << 14u) & 114688u)), 134217727u)).x);
                    uint _2032 = min((((_119 + 224u) >> 5u) << 2u), 2147483584u);
                    uint _2043 = min(asuint(asfloat(_54.Load<uint>((min((((_119 + 320u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
                    uint _2050 = asuint(asfloat(heap_srv_raw(_1936).Load<uint>(shifted(_1936, (min((_219 + 128u), 2147483584u) >> 2u) * 4 + 0))));
                    bool _2056 = 1u == (3u & _492);
                    uint _2057 = _2056 ? 0u : asuint(_1974);
                    float _2066 = 0.5f + float((_2027 >> 16u) & 255u);
                    float _2067 = 0.5f + float((_2027 >> 8u) & 255u);
                    float _2068 = 0.5f + float(_2027 & 255u);
                    float _2069 = 0.00390625f * _2066;
                    float _2071 = 0.00390625f * _2067;
                    float _2072 = 0.00390625f * _2068;
                    uint _2111;
                    if (65535u != _697)
                    {
                        uint _2081 = min(asuint(asfloat(_54.Load<uint>((_2013 >> 2u) * 4 + 0))), 999999u);
                        uint _2097 = min(asuint(asfloat(_54.Load<uint>((_2032 >> 2u) * 4 + 0))), 999999u);
                        float _2108 = 0.0039215688593685626983642578125f * float((asuint(asfloat(heap_srv_raw(_2097).Load<uint>(shifted(_2097, (min((((asuint(asfloat(heap_srv_raw(_2081).Load<uint>((min(((_697 * 48u) + 12u), 2147483584u) >> 2u) * 4 + 0))) >> 16u) * 32u) + 24u), 2147483584u) >> 2u) * 4 + 0)))) >> 24u) & 255u);
                        _2111 = asuint(_2108);
                    }
                    else
                    {
                        _2111 = 0u;
                    }
                    float _2115 = _1082 * asfloat(_1819);
                    float _2116 = asfloat(_1823);
                    uint _2118 = ((_1988 << 5u) & 4292870144u) | (_1903 & 2097151u);
                    float _2121 = _1083 * asfloat(_1820);
                    float _2122 = _2121 + _2115;
                    uint _2123 = ((((_1903 >> 23u) & 1u) != 0u) ? 2147483648u : 0u) | ((asuint(asfloat(heap_srv_raw(_1936).Load<uint>(shifted(_1936, (min((_219 + 140u), 2147483584u) >> 2u) * 4 + 0)))) >> 3u) & 2097151u);
                    float _2126 = _1084 * asfloat(_1818);
                    float _2127 = _2126 + _2122;
                    float2 _2129 = spvUnpackHalf2x16(_1988 & 65535u);
                    float _2130 = _2129.x;
                    uint _2131 = asuint(_2130);
                    float2 _2133 = spvUnpackHalf2x16(_2050 & 65535u);
                    float _2134 = _2133.x;
                    uint _2135 = asuint(_2134);
                    float _2136 = _2127 * _2127;
                    float _2152 = (((1008981770u | _2135) & 2147483647u) == 0u) ? asfloat(1008981770u & _2135) : max(0.00999999977648258209228515625f, _2134);
                    float _2153 = (-0.0f) - _2136;
                    float _2154 = _2153 * _2136;
                    float _2155 = _2154 + 1.0f;
                    float _2157 = asfloat(((0.0f < _2116) && ((0u == (3104u & _1816)) && (5u != _1051))) ? 1000593162u : 981668463u);
                    float _2158 = _2069 * _2157;
                    float _2159 = _2158 + _2157;
                    float _2160 = clamp(_2155, 0.0f, 1.0f) * _2159;
                    uint _2161 = asuint(_2160);
                    float _2169 = (((_2161 | _2057) & 2147483647u) == 0u) ? asfloat(_2161 & _2057) : max(_2160, asfloat(_2057));
                    float2 _2177 = spvUnpackHalf2x16((_2050 >> 16u) & 65535u);
                    float _2178 = _2177.x;
                    uint _2179 = asuint(_2178);
                    uint _2182 = 1028443341u | asuint(_2169);
                    float2 _2190 = spvUnpackHalf2x16((_1920 >> 16u) & 65535u);
                    float _2191 = _2190.x;
                    float _2194 = (((_2182 & 2147483647u) == 0u) ? asfloat(_2182) : min(0.0500000007450580596923828125f, _2169)) + asfloat(((1u == (1u & (_621 >> 7u))) ? _1066 : (_1066 && (75.0f < _958))) ? 1042200658u : 0u);
                    uint _2195 = asuint(_2194);
                    float2 _2197 = spvUnpackHalf2x16(_1927 & 65535u);
                    float _2198 = _2197.x;
                    float2 _2200 = spvUnpackHalf2x16((_1981 >> 16u) & 65535u);
                    float _2201 = _2200.x;
                    float _2208 = (((1008981770u | _2179) & 2147483647u) == 0u) ? asfloat(1008981770u & _2179) : max(0.00999999977648258209228515625f, _2178);
                    uint _2209 = _1927 >> 30u;
                    float _2219 = (((_2195 | _2111) & 2147483647u) == 0u) ? asfloat(_2195 & _2111) : max(_2194, asfloat(_2111));
                    uint _2220 = asuint(_2219);
                    float _2221 = _2191 * _2191;
                    float2 _2223 = spvUnpackHalf2x16(_1920 & 65535u);
                    float _2224 = _2223.x;
                    float _2225 = asfloat(_1874);
                    float _2226 = _2225 * _2219;
                    float _2227 = _2226 + _970;
                    uint _2228 = asuint(_2227);
                    float _2229 = asfloat(_1872);
                    float _2230 = _2229 * _2219;
                    float _2231 = _2230 + _983;
                    uint _2232 = asuint(_2231);
                    float _2233 = _2224 * _2224;
                    float _2234 = _2233 + _2221;
                    float _2235 = asfloat(_1873);
                    float _2236 = _2235 * _2219;
                    float _2237 = _2236 + _967;
                    uint _2238 = asuint(_2237);
                    float _2239 = _2198 * _2198;
                    float _2240 = _2239 + _2234;
                    float _2241 = rsqrt(_2240);
                    float _2242 = _2201 * _2201;
                    float _2243 = _2224 * _2241;
                    float2 _2245 = spvUnpackHalf2x16(_1981 & 65535u);
                    float _2246 = _2245.x;
                    float _2247 = _2198 * _2241;
                    float _2248 = _2191 * _2241;
                    float _2249 = _2246 * _2246;
                    float _2250 = _2249 + _2242;
                    float _2251 = _2130 * _2130;
                    float _2252 = _2251 + _2250;
                    float _2253 = rsqrt(_2252);
                    float _2254 = _2130 * _2253;
                    float _2255 = _2246 * _2253;
                    float _2256 = _2243 * _2254;
                    float _2257 = _2248 * _2255;
                    float _2258 = (-0.0f) - _2256;
                    float _2259 = _2247 * _2255;
                    float _2260 = _2259 + _2258;
                    float _2261 = _2201 * _2253;
                    float _2262 = _2247 * _2261;
                    float _2263 = (-0.0f) - _2257;
                    float _2264 = _2243 * _2261;
                    float _2265 = _2264 + _2263;
                    uint _2266 = asuint(_2265);
                    float _2267 = (-0.0f) - _2262;
                    float _2268 = _2248 * _2254;
                    float _2269 = _2268 + _2267;
                    uint _2270 = asuint(_2269);
                    uint _2707;
                    uint _2708;
                    uint _2709;
                    uint _2710;
                    uint _2711;
                    uint _2712;
                    if (_2209 != 0u)
                    {
                        uint _16319;
                        uint _16322;
                        uint _16325;
                        uint _16328;
                        uint _16331;
                        uint _16334;
                        if (_2209 != 3u)
                        {
                            uint _16318;
                            uint _16321;
                            uint _16324;
                            uint _16327;
                            uint _16330;
                            uint _16333;
                            if (_2209 != 1u)
                            {
                                uint _16317;
                                uint _16320;
                                uint _16323;
                                uint _16326;
                                uint _16329;
                                uint _16332;
                                if (_2209 != 2u)
                                {
                                    _16317 = 0u;
                                    _16320 = 0u;
                                    _16323 = 0u;
                                    _16326 = _2266;
                                    _16329 = _2270;
                                    _16332 = _1826;
                                }
                                else
                                {
                                    float _2552 = 0.5f * _2208;
                                    float _2553 = (-0.0f) - _2552;
                                    float _2554 = _2553 * _2248;
                                    float _2555 = _2554 + _308;
                                    float _2556 = _2553 * _2243;
                                    float _2557 = _2556 + _302;
                                    float _2558 = _2553 * _2247;
                                    float _2559 = _2558 + _314;
                                    float _2560 = _2555 - _2231;
                                    float _2561 = _2557 - _2227;
                                    float _2562 = _2559 - _2237;
                                    float _2563 = _2560 * _2560;
                                    float _2564 = _2248 * _2560;
                                    float _2565 = _2561 * _2561;
                                    float _2566 = _2565 + _2563;
                                    float _2567 = _2243 * _2561;
                                    float _2568 = _2567 + _2564;
                                    float _2569 = _2562 * _2562;
                                    float _2570 = _2569 + _2566;
                                    float _2571 = _2247 * _2562;
                                    float _2572 = _2571 + _2568;
                                    float _2573 = (-0.0f) - _2572;
                                    float _2574 = _2573 * _2572;
                                    float _2575 = _2574 + _2570;
                                    float _2576 = _2208 + _2572;
                                    float _2578 = rsqrt(_2575);
                                    float _2579 = _2576 * _2576;
                                    float _2580 = _2579 + _2575;
                                    float _2581 = _2572 * rsqrt(_2570);
                                    float _2583 = (-0.0f) - _2581;
                                    float _2584 = _2576 * rsqrt(_2580);
                                    float _2585 = _2584 + _2583;
                                    float _2586 = (-0.0f) - _2243;
                                    float _2587 = _2586 * _2572;
                                    float _2588 = _2587 + _2561;
                                    float _2589 = _2072 * _2585;
                                    float _2590 = _2589 + _2581;
                                    float _2591 = (-0.0f) - _2248;
                                    float _2592 = _2591 * _2572;
                                    float _2593 = _2592 + _2560;
                                    float _2594 = (-0.0f) - _2247;
                                    float _2595 = _2594 * _2572;
                                    float _2596 = _2595 + _2562;
                                    float _2597 = _2578 * _2588;
                                    float _2598 = (-0.0f) - _2590;
                                    float _2599 = _2598 * _2590;
                                    float _2600 = _2599 + 1.0f;
                                    float _2601 = _2578 * _2593;
                                    float _2602 = _2248 * _2590;
                                    float _2603 = _2243 * _2590;
                                    float _2604 = _2578 * _2596;
                                    float _2606 = sqrt(_2600);
                                    float _2607 = _2247 * _2590;
                                    float _2608 = _2601 * _2606;
                                    float _2609 = _2608 + _2602;
                                    float _2610 = _2597 * _2606;
                                    float _2611 = _2610 + _2603;
                                    float _2612 = _2604 * _2606;
                                    float _2613 = _2612 + _2607;
                                    float _2614 = _2609 * _2248;
                                    float _2615 = (-0.0f) - _2611;
                                    float _2616 = (-0.0f) - _2614;
                                    float _2617 = _2615 * _2243;
                                    float _2618 = _2617 + _2616;
                                    float _2619 = (-0.0f) - _2613;
                                    float _2620 = _2247 * _2619;
                                    float _2621 = _2620 + _2618;
                                    float _2622 = (-0.0f) - _2609;
                                    float _2623 = _2591 * _2621;
                                    float _2624 = _2623 + _2622;
                                    float _2625 = _2586 * _2621;
                                    float _2626 = _2625 + _2615;
                                    float _2627 = _2594 * _2621;
                                    float _2628 = _2627 + _2619;
                                    float _2629 = _2624 * _2624;
                                    float _2630 = _2626 * _2626;
                                    float _2631 = _2630 + _2629;
                                    float _2632 = _2628 * _2628;
                                    float _2633 = _2632 + _2631;
                                    float _2634 = rsqrt(_2633);
                                    float _2635 = _2634 * _2624;
                                    float _2636 = _2634 * _2626;
                                    float _2638 = _2634 * _2628;
                                    float _2639 = _2635 * _2609;
                                    float _2640 = _2636 * _2611;
                                    float _2641 = _2640 + _2639;
                                    float _2642 = _2638 * _2613;
                                    float _2643 = _2642 + _2641;
                                    bool _2645 = 9.9999997473787516355514526367188e-05f < abs(_2643);
                                    uint _2662;
                                    uint _2663;
                                    if (_2645)
                                    {
                                        float _2646 = _2152 * _2635;
                                        float _2647 = _2646 + _2560;
                                        float _2648 = _2152 * _2636;
                                        float _2649 = _2648 + _2561;
                                        float _2650 = _2152 * _2638;
                                        float _2651 = _2650 + _2562;
                                        float _2652 = 1.0f / _2643;
                                        float _2653 = _2647 * _2635;
                                        float _2654 = _2649 * _2636;
                                        float _2655 = _2654 + _2653;
                                        float _2656 = _2651 * _2638;
                                        float _2657 = _2656 + _2655;
                                        float _2658 = _2657 * _2652;
                                        _2662 = uint(!(0.0f <= _2658));
                                        _2663 = asuint(_2658);
                                    }
                                    else
                                    {
                                        _2662 = 0u;
                                        _2663 = asuint(_2636);
                                    }
                                    uint _2667 = (0u != ((!_2645) ? 1u : _2662)) ? 3212836864u : _2663;
                                    float _2668 = _2247 * _2611;
                                    float _2669 = _2248 * _2613;
                                    float _2670 = _2243 * _2609;
                                    float _2671 = (-0.0f) - _2668;
                                    float _2672 = _2243 * _2613;
                                    float _2673 = _2672 + _2671;
                                    float _2674 = (-0.0f) - _2669;
                                    float _2675 = _2247 * _2609;
                                    float _2676 = _2675 + _2674;
                                    float _2677 = (-0.0f) - _2670;
                                    float _2678 = _2248 * _2611;
                                    float _2679 = _2678 + _2677;
                                    float _2680 = _2673 * _2673;
                                    float _2681 = _2676 * _2676;
                                    float _2682 = _2681 + _2680;
                                    float _2683 = _2679 * _2679;
                                    float _2684 = _2683 + _2682;
                                    float _2685 = rsqrt(_2684);
                                    float _2686 = _2071 * 2.0f;
                                    float _2687 = _2686 + (-1.0f);
                                    float _2688 = _2676 * _2685;
                                    float _2689 = _2679 * _2685;
                                    float _2690 = _2673 * _2685;
                                    float _2691 = _2687 * _2688;
                                    float _2692 = _2687 * _2689;
                                    float _2693 = _2687 * _2690;
                                    float _2694 = _2152 * _2691;
                                    float _2695 = _2152 * _2692;
                                    float _2696 = _2152 * _2693;
                                    float _2697 = asfloat(_2667);
                                    float _2698 = _2611 * _2697;
                                    float _2699 = _2698 + _2694;
                                    float _2701 = _2613 * _2697;
                                    float _2702 = _2701 + _2695;
                                    float _2704 = _2609 * _2697;
                                    float _2705 = _2704 + _2696;
                                    _16317 = asuint(_2699);
                                    _16320 = asuint(_2705);
                                    _16323 = asuint(_2702);
                                    _16326 = _2667;
                                    _16329 = asuint(_2604);
                                    _16332 = _1826;
                                }
                                _16318 = _16317;
                                _16321 = _16320;
                                _16324 = _16323;
                                _16327 = _16326;
                                _16330 = _16329;
                                _16333 = _16332;
                            }
                            else
                            {
                                float _2475 = _2072 * 2.0f;
                                float _2476 = _2475 + (-1.0f);
                                uint _2477 = asuint(_2476);
                                float _2478 = _2071 * 2.0f;
                                float _2479 = _2478 + (-1.0f);
                                bool _2483 = abs(_2476) > abs(_2479);
                                float _2484 = 1.0f / _2476;
                                float _2488 = _2479 * asfloat(_2483 ? asuint(_2484) : _2131);
                                uint _2490 = _2483 ? asuint(_2488) : asuint(_2479);
                                float _2491 = asfloat(_2490);
                                float _2492 = 0.785398185253143310546875f * _2491;
                                uint _2494 = _2483 ? asuint(_2492) : _2131;
                                bool _2495 = !_2483;
                                float _2496 = 1.0f / _2491;
                                float _2500 = _2476 * asfloat(_2495 ? asuint(_2496) : _2494);
                                float _2504 = asfloat(_2495 ? asuint(_2500) : _2477) * (-0.785398185253143310546875f);
                                float _2505 = _2504 + 1.57079637050628662109375f;
                                float _2509 = asfloat(_2495 ? asuint(_2505) : _2494);
                                float _2510 = 0.15915493667125701904296875f * _2509;
                                float _2512 = (-0.0f) - trunc(_2510);
                                float _2513 = _2509 * 0.15915493667125701904296875f;
                                float _2514 = _2513 + _2512;
                                float _2516 = _2514 - round(_2514);
                                float _2518 = (_2514 == 0.0f) ? _2514 : _2516;
                                float _2519 = _2518 * 6.283185482025146484375f;
                                float _2521 = abs(_2518);
                                float _2527 = asfloat(_2495 ? _2490 : _2477);
                                float _2528 = _2527 * ((_2521 == 0.5f) ? 0.0f : sin(_2519));
                                float _2529 = _2527 * ((_2521 == 0.25f) ? 0.0f : cos(_2519));
                                float _2530 = _2269 * _2528;
                                float _2531 = _2260 * _2528;
                                float _2532 = _2265 * _2528;
                                float _2533 = _2255 * _2529;
                                float _2534 = _2533 + _2530;
                                float _2535 = _2261 * _2529;
                                float _2536 = _2535 + _2531;
                                float _2537 = _2254 * _2529;
                                float _2538 = _2537 + _2532;
                                float _2539 = _2152 * _2534;
                                float _2540 = _2539 + _302;
                                float _2541 = _2152 * _2536;
                                float _2542 = _2541 + _308;
                                float _2543 = _2152 * _2538;
                                float _2544 = _2543 + _314;
                                float _2545 = _2540 - _2227;
                                float _2547 = _2542 - _2231;
                                float _2549 = _2544 - _2237;
                                _16318 = asuint(_2545);
                                _16321 = asuint(_2547);
                                _16324 = asuint(_2549);
                                _16327 = _2266;
                                _16330 = _2270;
                                _16333 = _1826;
                            }
                            _16319 = _16318;
                            _16322 = _16321;
                            _16325 = _16324;
                            _16328 = _16327;
                            _16331 = _16330;
                            _16334 = _16333;
                        }
                        else
                        {
                            float _2446 = _2072 * 2.0f;
                            float _2447 = _2446 + (-1.0f);
                            float _2448 = _2071 * 2.0f;
                            float _2449 = _2448 + (-1.0f);
                            float _2450 = _2447 * _2255;
                            float _2451 = _2447 * _2261;
                            float _2452 = _2447 * _2254;
                            float _2453 = _2449 * _2269;
                            float _2454 = _2449 * _2260;
                            float _2455 = _2152 * _2450;
                            float _2456 = _2455 + _302;
                            float _2457 = _2152 * _2451;
                            float _2458 = _2457 + _308;
                            float _2459 = _2449 * _2265;
                            float _2460 = _2152 * _2452;
                            float _2461 = _2460 + _314;
                            float _2462 = _2208 * _2453;
                            float _2463 = _2462 + _2456;
                            float _2464 = _2208 * _2454;
                            float _2465 = _2464 + _2458;
                            float _2466 = _2208 * _2459;
                            float _2467 = _2466 + _2461;
                            float _2468 = _2463 - _2227;
                            float _2470 = _2465 - _2231;
                            float _2472 = _2467 - _2237;
                            _16319 = asuint(_2468);
                            _16322 = asuint(_2470);
                            _16325 = asuint(_2472);
                            _16328 = _2266;
                            _16331 = _2270;
                            _16334 = _1826;
                        }
                        _2707 = _16319;
                        _2708 = _16322;
                        _2709 = _16325;
                        _2710 = _16328;
                        _2711 = _16331;
                        _2712 = _16334;
                    }
                    else
                    {
                        float _2271 = _308 - _2231;
                        float _2272 = _302 - _2227;
                        float _2273 = _314 - _2237;
                        float _2274 = _2152 * _2152;
                        float _2275 = _2271 * _2271;
                        float _2276 = _2272 * _2272;
                        float _2277 = _2276 + _2275;
                        float _2278 = _2273 * _2273;
                        float _2279 = _2278 + _2277;
                        uint _2280 = asuint(_2279);
                        float _2281 = sqrt(_2279);
                        float _2291 = 1.0f / ((((953267991u | _2280) & 2147483647u) == 0u) ? asfloat(953267991u & _2280) : max(9.9999997473787516355514526367188e-05f, _2279));
                        float _2292 = 1.0f / _2281;
                        float _2293 = _2273 * _2292;
                        float _2294 = _2272 * _2292;
                        float _2295 = _2271 * _2292;
                        bool _2297 = 0.9900000095367431640625f > abs(_2293);
                        float _2301 = asfloat(_2297 ? 0u : 1065353216u);
                        float _2302 = _2293 * _2301;
                        float _2303 = asfloat(_2297 ? 1065353216u : 0u);
                        float _2304 = _2295 * _2303;
                        float _2305 = (-0.0f) - _2302;
                        float _2306 = _2294 * _2303;
                        float _2307 = _2306 + _2305;
                        float _2308 = (-0.0f) * _2294;
                        float _2309 = (-0.0f) - _2304;
                        float _2310 = _2293 * 0.0f;
                        float _2311 = _2310 + _2309;
                        float _2312 = _2307 * _2307;
                        float _2313 = _2295 * _2301;
                        float _2314 = _2313 + _2308;
                        float _2315 = _2311 * _2311;
                        float _2316 = _2315 + _2312;
                        float _2317 = _2314 * _2314;
                        float _2318 = _2317 + _2316;
                        float _2319 = rsqrt(_2318);
                        float _2320 = _2274 * _2291;
                        float _2321 = sqrt(_2320);
                        float _2322 = _2071 * 2.0f;
                        float _2323 = _2322 + (-1.0f);
                        float _2325 = _2319 * _2311;
                        float _2327 = _2319 * _2314;
                        float _2328 = _2319 * _2307;
                        float _2329 = _2072 * 2.0f;
                        float _2330 = _2329 + (-1.0f);
                        uint _2331 = asuint(_2330);
                        float _2332 = _2295 * _2325;
                        float _2333 = _2294 * _2327;
                        uint _2334 = asuint(_2333);
                        float _2335 = _2293 * _2328;
                        float _2336 = (-0.0f) - _2332;
                        float _2337 = _2294 * _2328;
                        float _2338 = _2337 + _2336;
                        float _2339 = (-0.0f) - _2333;
                        float _2340 = _2293 * _2325;
                        float _2341 = _2340 + _2339;
                        float _2342 = (-0.0f) - _2335;
                        float _2343 = _2295 * _2327;
                        float _2344 = _2343 + _2342;
                        bool _2347 = abs(_2330) > abs(_2323);
                        float _2348 = 1.0f / _2330;
                        float _2352 = _2323 * asfloat(_2347 ? asuint(_2348) : _2334);
                        uint _2354 = _2347 ? asuint(_2352) : asuint(_2323);
                        float _2355 = asfloat(_2354);
                        float _2356 = 0.785398185253143310546875f * _2355;
                        uint _2359 = _2347 ? asuint(_2356) : _2334;
                        bool _2360 = !_2347;
                        float _2361 = 1.0f / _2355;
                        float _2365 = _2330 * asfloat(_2360 ? asuint(_2361) : _2359);
                        float _2369 = asfloat(_2360 ? asuint(_2365) : _2331) * (-0.785398185253143310546875f);
                        float _2371 = _2369 + 1.57079637050628662109375f;
                        float _2376 = asfloat(_2360 ? asuint(_2371) : _2359);
                        float _2377 = 0.15915493667125701904296875f * _2376;
                        float _2380 = (-0.0f) - trunc(_2377);
                        float _2381 = _2376 * 0.15915493667125701904296875f;
                        float _2382 = _2381 + _2380;
                        float _2384 = _2382 - round(_2382);
                        float _2386 = (_2382 == 0.0f) ? _2382 : _2384;
                        float _2387 = _2386 * 6.283185482025146484375f;
                        float _2390 = abs(_2386);
                        float _2397 = asfloat(_2360 ? _2354 : _2331);
                        float _2398 = _2397 * ((_2390 == 0.5f) ? 0.0f : sin(_2387));
                        float _2399 = _2397 * ((_2390 == 0.25f) ? 0.0f : cos(_2387));
                        float _2400 = _2321 * _2398;
                        float _2402 = _2321 * _2399;
                        float _2403 = _2400 * _2400;
                        float _2404 = _2402 * _2402;
                        float _2405 = _2404 + _2403;
                        float _2406 = 1.0f - _2405;
                        float _2407 = sqrt(_2406);
                        float _2408 = _2295 * _2407;
                        float _2409 = _2294 * _2407;
                        float _2410 = _2293 * _2407;
                        float _2411 = _2328 * _2402;
                        float _2412 = _2411 + _2408;
                        float _2413 = _2325 * _2402;
                        float _2414 = _2413 + _2409;
                        float _2415 = _2327 * _2402;
                        float _2416 = _2415 + _2410;
                        float _2417 = _2341 * _2400;
                        float _2418 = _2417 + _2412;
                        float _2419 = _2344 * _2400;
                        float _2420 = _2419 + _2414;
                        float _2421 = _2338 * _2400;
                        float _2422 = _2421 + _2416;
                        float _2424 = _2418 * _2295;
                        float _2425 = _2420 * _2294;
                        float _2426 = _2425 + _2424;
                        float _2427 = _2422 * _2293;
                        float _2428 = _2427 + _2426;
                        uint _2429 = asuint(_2428);
                        float _2437 = 1.0f / ((((953267991u | _2429) & 2147483647u) == 0u) ? asfloat(953267991u & _2429) : max(9.9999997473787516355514526367188e-05f, _2428));
                        float _2438 = _2281 * _2437;
                        float _2439 = _2420 * _2438;
                        float _2441 = _2418 * _2438;
                        float _2443 = _2422 * _2438;
                        _2707 = asuint(_2439);
                        _2708 = asuint(_2441);
                        _2709 = asuint(_2443);
                        _2710 = asuint(_2422);
                        _2711 = asuint(_2400);
                        _2712 = asuint(_2325);
                    }
                    float _2713 = _308 - _983;
                    float _2714 = _302 - _970;
                    float _2715 = _314 - _967;
                    float _2717 = abs(asfloat(_1817));
                    uint _2720 = asuint(_2717) | asuint(_591);
                    float _2731 = (((_2135 | _2179) & 2147483647u) == 0u) ? asfloat(_2135 & _2179) : max(_2134, _2178);
                    uint _2733 = asuint(_2731);
                    float _2739 = (((_2733 | 953267991u) & 2147483647u) == 0u) ? asfloat(_2733 & 953267991u) : max(_2731, 9.9999997473787516355514526367188e-05f);
                    float _2741 = _2713 * _2713;
                    float _2744 = 3.0f * (((_2720 & 2147483647u) == 0u) ? asfloat(_2720) : min(_2717, _591));
                    float _2747 = _2714 * _2714;
                    float _2748 = _2747 + _2741;
                    float _2749 = asfloat(_2708);
                    float _2750 = _2749 * _2749;
                    float _2751 = _2715 * _2715;
                    float _2752 = _2751 + _2748;
                    float _2753 = asfloat(_2707);
                    float _2754 = _2753 * _2753;
                    float _2755 = _2754 + _2750;
                    float _2757 = asfloat(_2709);
                    float _2758 = _2757 * _2757;
                    float _2759 = _2758 + _2755;
                    float _2760 = rsqrt(_2759);
                    float _2761 = 0.001000000047497451305389404296875f * _2069;
                    float _2763 = _2761 + 0.001000000047497451305389404296875f;
                    float _2765 = 1.0f / sqrt(_2752);
                    float _2766 = sqrt(_2759);
                    float _2767 = _2753 * _2760;
                    uint _2768 = asuint(_2767);
                    float _2769 = _2749 * _2760;
                    uint _2770 = asuint(_2769);
                    float _2771 = _2757 * _2760;
                    uint _2772 = asuint(_2771);
                    float _2773 = _2739 * _2765;
                    uint _2878;
                    uint _2879;
                    uint _2880;
                    uint _2881;
                    if (_1867 || (!(0.0f < _2116)))
                    {
                        _2878 = _2228;
                        _2879 = _2232;
                        _2880 = _2238;
                        _2881 = _2220;
                    }
                    else
                    {
                        float _2775 = _2229 * _2769;
                        float _2776 = _2225 * _2767;
                        float _2777 = _2776 + _2775;
                        float _2778 = _2235 * _2771;
                        float _2779 = _2778 + _2777;
                        uint _16310;
                        uint _16312;
                        uint _16314;
                        uint _16316;
                        if (0.0f > _2779)
                        {
                            uint _2817;
                            if (0u == _1051)
                            {
                                uint _2789 = min(asuint(asfloat(_54.Load<uint>((_2013 >> 2u) * 4 + 0))), 999999u);
                                uint _2805 = min(asuint(asfloat(_54.Load<uint>((_2032 >> 2u) * 4 + 0))), 999999u);
                                _2817 = (1u == (1u & (asuint(asfloat(heap_srv_raw(_2805).Load<uint>(shifted(_2805, (min((((asuint(asfloat(heap_srv_raw(_2789).Load<uint>((min(((_697 * 48u) + 12u), 2147483584u) >> 2u) * 4 + 0))) >> 16u) * 32u) + 24u), 2147483584u) >> 2u) * 4 + 0)))) >> 20u))) ? 4294967295u : 0u;
                            }
                            else
                            {
                                _2817 = 0u;
                            }
                            uint _16309;
                            uint _16311;
                            uint _16313;
                            uint _16315;
                            if (4294967295u == _2817)
                            {
                                _16309 = _2228;
                                _16311 = _2232;
                                _16313 = _2238;
                                _16315 = _2220;
                            }
                            else
                            {
                                uint _2862;
                                if (0u != _1864)
                                {
                                    uint _2833 = min(asuint(asfloat(_54.Load<uint>((min((((_119 + 1440u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
                                    float _2834 = 1.0f - _2116;
                                    uint _2836 = _1864 * 48u;
                                    float _2849 = asfloat(heap_srv_raw(_2833).Load<uint>(shifted(_2833, (min((_2836 + 40u), 2147483584u) >> 2u) * 4 + 0)));
                                    float _2856 = asfloat(heap_srv_raw(_2833).Load<uint>(shifted(_2833, (min((_2836 + 36u), 2147483584u) >> 2u) * 4 + 0))) * log2(_2834);
                                    float _2857 = asfloat(heap_srv_raw(_2833).Load<uint>(shifted(_2833, (min((_2836 + 44u), 2147483584u) >> 2u) * 4 + 0))) - _2849;
                                    float _2859 = exp2(_2856) * _2857;
                                    float _2860 = _2859 + _2849;
                                    _2862 = asuint(_2860);
                                }
                                else
                                {
                                    _2862 = _2056 ? 1022739087u : 1036831949u;
                                }
                                float _2863 = (-0.0f) - _2225;
                                float _2864 = asfloat(_2862);
                                float _2865 = _2863 * _2864;
                                float _2866 = _2865 + _970;
                                float _2868 = (-0.0f) - _2229;
                                float _2869 = _2868 * _2864;
                                float _2870 = _2869 + _983;
                                float _2872 = (-0.0f) - _2235;
                                float _2873 = _2872 * _2864;
                                float _2874 = _2873 + _967;
                                float _2876 = 0.0f - _2864;
                                _16309 = asuint(_2866);
                                _16311 = asuint(_2870);
                                _16313 = asuint(_2874);
                                _16315 = asuint(_2876);
                            }
                            _16310 = _16309;
                            _16312 = _16311;
                            _16314 = _16313;
                            _16316 = _16315;
                        }
                        else
                        {
                            _16310 = _2228;
                            _16312 = _2232;
                            _16314 = _2238;
                            _16316 = _2220;
                        }
                        _2878 = _16310;
                        _2879 = _16312;
                        _2880 = _16314;
                        _2881 = _16316;
                    }
                    float _2882 = _2766 - _1969;
                    float _2887 = _2882 - asfloat(heap_srv_raw(_2043).Load<uint>(shifted(_2043, (min(((_213 << 3u) | 4u), 2147483584u) >> 2u) * 4 + 0)));
                    uint _2907;
                    if ((_1927 & 3221225472u) != 1073741824u)
                    {
                        _2907 = 0u;
                    }
                    else
                    {
                        uint _2893 = min(asuint(asfloat(_54.Load<uint>((_180 >> 2u) * 4 + 0))), 999999u);
                        float _2905 = 0.0039215688593685626983642578125f * float((asuint(asfloat(heap_srv_raw(_2893).Load<uint>(shifted(_2893, (min((_219 + 64u), 2147483584u) >> 2u) * 4 + 0)))) >> 24u) & 255u);
                        _2907 = asuint(_2905);
                    }
                    float _2908 = _2769 * _2229;
                    float _2910 = _2887 - asfloat(_2907);
                    float _2912 = _2763 + asfloat((6u != _693) ? asuint(_2744) : 0u);
                    uint _2913 = asuint(_2912);
                    float _2915 = _2767 * _2225;
                    float _2916 = _2915 + _2908;
                    float _2918 = _2771 * _2235;
                    float _2919 = _2918 + _2916;
                    float _2922 = (-0.0f) - asfloat(_2881);
                    float _2923 = abs(_2919) * _2922;
                    float _2924 = _2923 + _2910;
                    uint _2925 = asuint(_2924);
                    uint _2934 = asuint((((_2925 | _2913) & 2147483647u) == 0u) ? asfloat(_2925 & _2913) : max(_2924, _2912));
                    uint _13470;
                    uint _13471;
                    uint _13472;
                    uint _13473;
                    uint _13474;
                    uint _13475;
                    int _15958;
                    uint _15977;
                    uint _15985;
                    uint _15993;
                    uint _16001;
                    uint _16009;
                    uint _16017;
                    uint _16031;
                    uint _16042;
                    bool _16461;
                    if ((asuint(asfloat(heap_srv_raw(_1936).Load<uint>(shifted(_1936, (min((_219 + 96u), 2147483584u) >> 2u) * 4 + 0)))) & 16777215u) == 0u)
                    {
                        // The walk of the fixed copy, replaced by a host ray query (trace_shadow_rays.hlsli); its result in
                        // the registers the code after X reads ("Live at X"). The site: console view 0x4748, E 0x4808, W [0x4800, 0x6D98), X 0x6D98.
                        ShadowRaysPass _rpF;
                        _rpF.records = min(asuint(asfloat(_54.Load<uint>((min((((_119 + 640u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
                        _rpF.palette = min(asuint(asfloat(_54.Load<uint>((min((((_119 + 448u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
                        _rpF.key52 = _2118;
                        _rpF.key53 = _2123;
                        _rpF.lod_scale = _2773;
                        _rpF.zero_term = float3(asfloat(_2878), asfloat(_2879), asfloat(_2880));
                        // The pass's fixed view: root parameter 1 +0x60 on the console (0x4748), t248 on the host.
                        ShadowRaysHit _rhF = shadow_rays_trace(scene0, float3(asfloat(_2878), asfloat(_2879), asfloat(_2880)), _2912, float3(asfloat(_2768), asfloat(_2770), asfloat(_2772)), asfloat(_2934), _rpF, _74);
                        uint _8303 = asuint(_rhF.t); // t, else t max
                        uint _8309 = asuint(_rhF.i); // I
                        uint _8307 = asuint(_rhF.j); // J
                        // The committed triangle and instance pointers: after X only tested (!= 0, the kind & 4 / & 7) and
                        // used as the addresses of the structure reads, which are the committed getters below.
                        uint _8311 = _rhF.hit ? 1u : 0u;
                        uint _8313 = _rhF.hit ? 1u : 0u;
                        // The cap flag (v53, all ones where the walk stopped at its cap), which X counts as a hit: the
                        // candidate loop's (trace_shadow_rays.hlsli, shadow_rays_trace_at).
                        uint _8664 = _rhF.cap;
                        bool _15960 = true; // the walk's normal exit
                        int _16468 = -1; // the walk's normal exit
                        uint _15976;
                        uint _15984;
                        uint _15992;
                        uint _16000;
                        uint _16008;
                        uint _16016;
                        uint _16030;
                        uint _16041;
                        uint _16052;
                        uint _16062;
                        uint _16072;
                        uint _16082;
                        uint _16092;
                        uint _16102;
                        bool _16460;
                        int _16473;
                        if (_15960)
                        {
                            bool _12723 = 4294967295u == _8664;
                            bool _12726 = 0u != _8311;
                            bool _12728 = 0u != (_12726 ? ((4u > (4u & _8311)) ? 1u : 2u) : 0u);
                            uint _15975;
                            uint _15983;
                            uint _15991;
                            uint _15999;
                            uint _16007;
                            uint _16015;
                            uint _16029;
                            uint _16040;
                            uint _16051;
                            uint _16061;
                            uint _16071;
                            uint _16081;
                            uint _16091;
                            uint _16101;
                            bool _16459;
                            int _16472;
                            if (_12723 ? false : (!_12728))
                            {
                                _15975 = _2707;
                                _15983 = _2708;
                                _15991 = _2709;
                                _15999 = 3296329728u;
                                _16007 = 0u;
                                _16015 = 1065353216u;
                                _16029 = _15973;
                                _16040 = _15973;
                                _16051 = _15973;
                                _16061 = _15973;
                                _16071 = _15973;
                                _16081 = _15973;
                                _16091 = _15973;
                                _16101 = _15973;
                                _16459 = false;
                                _16472 = _16468;
                            }
                            else
                            {
                                bool _12744 = 0u != _8313;
                                uint _12780 = _rhF.contribution; // instance +52 through the committed instance: CommittedInstanceContributionToHitGroupIndex
                                bool _12785 = _12726 ? (!_12744) : true;
                                bool _12787 = _12723 ? _12785 : (_12728 ? _12785 : true);
                                uint _12883;
                                if (_12787)
                                {
                                    _12883 = 0u;
                                }
                                else
                                {
                                    _12883 = _rhF.geometry; // triangle +48 >> 8 through the committed triangle: CommittedGeometryIndex
                                }
                                uint _12887 = min((((_119 + 640u) >> 5u) << 2u), 2147483584u);
                                uint _12893 = min(asuint(asfloat(_54.Load<uint>((_12887 >> 2u) * 4 + 0))), 999999u);
                                uint _12900 = min(asuint(asfloat(_54.Load<uint>((_420 >> 2u) * 4 + 0))), 999999u);
                                float _12903 = 0.0f + asfloat(_8303);
                                uint _12904 = asuint(_12903);
                                uint _12905 = (_12883 + (16383u & asuint(asfloat(_12780)))) * 116u;
                                bool _12920 = asuint(asfloat(heap_srv_raw(_12900).Load<uint>(shifted(_12900, (min(1808u, 2147483584u) >> 2u) * 4 + 0)))) == asuint(asfloat(heap_srv_raw(_12893).Load<uint>(shifted(_12893, (min((_12905 + 8u), 2147483584u) >> 2u) * 4 + 0))));
                                bool _12921 = !_12920;
                                uint _16028;
                                uint _16039;
                                uint _16050;
                                uint _16060;
                                uint _16070;
                                uint _16080;
                                uint _16090;
                                uint _16100;
                                bool _16458;
                                int _16471;
                                if (_12723 ? _12921 : (_12728 ? _12921 : true))
                                {
                                    _16028 = _12904;
                                    _16039 = 0u;
                                    _16050 = _15973;
                                    _16060 = _15973;
                                    _16070 = _15973;
                                    _16080 = _15973;
                                    _16090 = _15973;
                                    _16100 = _15973;
                                    _16458 = true;
                                    _16471 = _16468;
                                }
                                else
                                {
                                    uint _12929 = min(asuint(asfloat(_54.Load<uint>((_12887 >> 2u) * 4 + 0))), 999999u);
                                    uint _12937 = asuint(asfloat(heap_srv_raw(_12929).Load<uint>(shifted(_12929, (min((_12905 + 88u), 2147483584u) >> 2u) * 4 + 0))));
                                    uint _12947 = _12937 >> 9u;
                                    uint _12948 = _12937 >> 18u;
                                    bool _12959 = _12920 && (1u == (1u & _12937));
                                    float _12963 = exp2(float(int((_12937 >> 27u) - 24u)));
                                    float _12967 = float(510u & _12937) * _12963;
                                    float _12968 = float(510u & _12947) * _12963;
                                    float _12970 = float(510u & _12948) * _12963;
                                    bool _12971 = _12920 && (1u == (1u & _12947));
                                    float _12977 = asfloat((_12723 ? _12959 : (_12728 && _12959)) ? 3212836864u : 1065353216u) * _12967;
                                    float _12979 = asfloat((_12723 ? _12971 : (_12728 && _12971)) ? 3212836864u : 1065353216u) * _12968;
                                    bool _12980 = _12920 && (1u == (1u & _12948));
                                    float _12985 = asfloat((_12723 ? _12980 : (_12728 && _12980)) ? 3212836864u : 1065353216u) * _12970;
                                    bool _12986 = 0u == (8u & asuint(asfloat(heap_srv_raw(_12929).Load<uint>(shifted(_12929, (min((_12905 + 4u), 2147483584u) >> 2u) * 4 + 0)))));
                                    bool _12987 = !_12986;
                                    uint _16027;
                                    uint _16038;
                                    uint _16049;
                                    uint _16059;
                                    uint _16069;
                                    uint _16079;
                                    uint _16089;
                                    uint _16099;
                                    bool _16457;
                                    int _16470;
                                    if (_12723 ? _12987 : (_12728 ? _12987 : true))
                                    {
                                        _16027 = _12904;
                                        _16038 = 1065353216u;
                                        _16049 = _15973;
                                        _16059 = _15973;
                                        _16069 = _15973;
                                        _16079 = _15973;
                                        _16089 = _15973;
                                        _16099 = _15973;
                                        _16457 = true;
                                        _16470 = _16468;
                                    }
                                    else
                                    {
                                        uint _12995 = min(asuint(asfloat(_54.Load<uint>((_12887 >> 2u) * 4 + 0))), 999999u);
                                        float _12996 = _12979 * _12979;
                                        float _12997 = _12977 * _12977;
                                        float _12998 = _12997 + _12996;
                                        float _12999 = _12985 * _12985;
                                        float _13000 = _12999 + _12998;
                                        uint _13011 = asuint(asfloat(heap_srv_raw(_12995).Load<uint>(shifted(_12995, (min((_12905 + 20u), 2147483584u) >> 2u) * 4 + 0))));
                                        bool _13012 = 0u != _13011;
                                        bool _13013 = !_13012;
                                        uint _16026;
                                        uint _16037;
                                        uint _16048;
                                        uint _16058;
                                        uint _16068;
                                        uint _16078;
                                        uint _16088;
                                        uint _16098;
                                        bool _16456;
                                        int _16469;
                                        if (_12723 ? _13013 : (_12728 ? _13013 : true))
                                        {
                                            _16026 = _12904;
                                            _16037 = asuint(clamp(sqrt(_13000), 0.0f, 1.0f));
                                            _16048 = _15973;
                                            _16058 = _15973;
                                            _16068 = _15973;
                                            _16078 = _15973;
                                            _16088 = _15973;
                                            _16098 = _15973;
                                            _16456 = true;
                                            _16469 = _16468;
                                        }
                                        else
                                        {
                                            float _13016 = asfloat(_8309);
                                            float _13017 = 1.0f - _13016;
                                            float _13019 = _13017 - asfloat(_8307);
                                            uint _13139;
                                            uint _13140;
                                            if (_12787)
                                            {
                                                _13139 = 4294967295u;
                                                _13140 = asuint(_12968);
                                            }
                                            else
                                            {
                                                uint _13021 = 7u & _8311;
                                                uint _13059 = (_13021 << 2u) + 52u;
                                                _13139 = _rhF.primitive; // triangle +52 / +56 by the pointer's kind: CommittedPrimitiveIndex
                                                _13140 = _13059;
                                            }
                                            uint _13146 = min(asuint(asfloat(_54.Load<uint>((_12887 >> 2u) * 4 + 0))), 999999u);
                                            uint _13161 = asuint(asfloat(heap_srv_raw(_13146).Load<uint>(shifted(_13146, (min((_12905 + 24u), 2147483584u) >> 2u) * 4 + 0))));
                                            uint _13162 = asuint(asfloat(heap_srv_raw(_13146).Load<uint>(shifted(_13146, (min((_12905 + 12u), 2147483584u) >> 2u) * 4 + 0)))) << 5u;
                                            bool _13163 = int(0u) > int(_13161);
                                            bool _13164 = !_13163;
                                            uint _13285;
                                            uint _13286;
                                            uint _13287;
                                            uint _13288;
                                            if (_12723 ? _13164 : (_12728 ? _13164 : true))
                                            {
                                                _13285 = _13162;
                                                _13286 = _13161;
                                                _13287 = _13139;
                                                _13288 = _13140;
                                            }
                                            else
                                            {
                                                uint _13169 = min(min((_13162 >> 5u), 606782u), 999999u);
                                                uint _13172 = min(0u, 2147483584u) >> 2u;
                                                float2 _13179 = asfloat(uint2(heap_srv_raw(NonUniformResourceIndex(_13169)).Load<uint>(shifted(_13169, _13172 * 4 + 0)), heap_srv_raw(NonUniformResourceIndex(_13169)).Load<uint>(shifted(_13169, (_13172 + 1u) * 4 + 0))));
                                                uint _13186 = ((asuint(_13179.x) << 4u) & 2097136u) | 12u;
                                                uint _13194 = asuint(asfloat(heap_srv_raw(NonUniformResourceIndex(_13169)).Load<uint>(shifted(_13169, (min(((_13139 << 2u) + _13186), 2147483584u) >> 2u) * 4 + 0))));
                                                uint _13199 = min((12u + (32752u & (_13194 >> 17u))), 2147483584u) >> 2u;
                                                float2 _13206 = asfloat(uint2(heap_srv_raw(NonUniformResourceIndex(_13169)).Load<uint>(shifted(_13169, _13199 * 4 + 0)), heap_srv_raw(NonUniformResourceIndex(_13169)).Load<uint>(shifted(_13169, (_13199 + 1u) * 4 + 0))));
                                                uint _13219 = (_13186 + (asuint(_13179.y) << 2u)) + ((((asuint(_13206.x) << 2u) & 65536u) | (65535u & asuint(_13206.y))) << 1u);
                                                uint _13221 = _13219 + (254u & (_13194 << 1u));
                                                uint _13228 = asuint(asfloat(heap_srv_raw(NonUniformResourceIndex(_13169)).Load<uint>(shifted(_13169, (min((2147483644u & _13221), 2147483584u) >> 2u) * 4 + 0))));
                                                uint _13235 = _13219 + (254u & (_13194 >> 6u));
                                                bool _13240 = _12920 && (_12986 && (_13012 && (_13163 && (1u == (1u & (_13221 >> 1u))))));
                                                uint _13250 = asuint(asfloat(heap_srv_raw(NonUniformResourceIndex(_13169)).Load<uint>(shifted(_13169, (min((2147483644u & _13235), 2147483584u) >> 2u) * 4 + 0))));
                                                uint _13257 = _13219 + (254u & (_13194 >> 13u));
                                                bool _13263 = _12920 && (_12986 && (_13012 && (_13163 && (1u == (1u & (_13235 >> 1u))))));
                                                uint _13272 = asuint(asfloat(heap_srv_raw(NonUniformResourceIndex(_13169)).Load<uint>(shifted(_13169, (min((2147483644u & _13257), 2147483584u) >> 2u) * 4 + 0))));
                                                uint _13276 = 1u & (_13257 >> 1u);
                                                bool _13281 = _12920 && (_12986 && (_13012 && (_13163 && (1u == _13276))));
                                                _13285 = _13276;
                                                _13286 = (_12723 ? _13240 : (_12728 && _13240)) ? (_13228 >> 16u) : (65535u & _13228);
                                                _13287 = (_12723 ? _13281 : (_12728 && _13281)) ? (_13272 >> 16u) : (65535u & _13272);
                                                _13288 = (_12723 ? _13263 : (_12728 && _13263)) ? (_13250 >> 16u) : (65535u & _13250);
                                            }
                                            uint _13314;
                                            uint _13315;
                                            uint _13316;
                                            if (_12723 ? _13163 : (_12728 ? _13163 : true))
                                            {
                                                _13314 = _13286;
                                                _13315 = _13287;
                                                _13316 = _13288;
                                            }
                                            else
                                            {
                                                uint _13294 = ((_13287 << 1u) + _13287) + (2147483647u & _13286);
                                                uint _13297 = min(min((_13285 >> 5u), 606782u), 999999u);
                                                _13314 = asuint(heap_buf(NonUniformResourceIndex(_13297)).Load(min(_13294, 134217727u)).x);
                                                _13315 = asuint(heap_buf(NonUniformResourceIndex(_13297)).Load(min((2u + _13294), 134217727u)).x);
                                                _13316 = asuint(heap_buf(NonUniformResourceIndex(_13297)).Load(min((1u + _13294), 134217727u)).x);
                                            }
                                            uint _13322 = min(asuint(asfloat(_54.Load<uint>((_12887 >> 2u) * 4 + 0))), 999999u);
                                            uint _13326 = min((_12905 + 28u), 2147483584u) >> 2u;
                                            float2 _13333 = asfloat(uint2(heap_srv_raw(_13322).Load<uint>(shifted(_13322, _13326 * 4 + 0)), heap_srv_raw(_13322).Load<uint>(shifted(_13322, (_13326 + 1u) * 4 + 0))));
                                            uint _13335 = asuint(_13333.x);
                                            uint _13337 = asuint(_13333.y);
                                            uint _13344 = min(min(((_13011 << 5u) >> 5u), 606782u), 999999u);
                                            uint _13350 = asuint(heap_buf(NonUniformResourceIndex(_13344)).Load(min((1u + ((_13314 + _13335) * _13337)), 134217727u)).x);
                                            uint _13353 = _13350 >> 9u;
                                            uint _13354 = _13350 >> 18u;
                                            bool _13367 = _12920 && (_12986 && (_13012 && (1u == (1u & _13350))));
                                            float _13371 = exp2(float(int((_13350 >> 27u) - 24u)));
                                            bool _13377 = _12920 && (_12986 && (_13012 && (1u == (1u & _13353))));
                                            float _13383 = _13371 * float(510u & _13350);
                                            float _13384 = _13371 * float(510u & _13353);
                                            bool _13387 = _12920 && (_12986 && (_13012 && (1u == (1u & _13354))));
                                            float _13391 = _13371 * float(510u & _13354);
                                            float _13393 = _13383 * asfloat((_12723 ? _13367 : (_12728 && _13367)) ? 3212836864u : 1065353216u);
                                            float _13395 = asfloat((_12723 ? _13377 : (_12728 && _13377)) ? 3212836864u : 1065353216u) * _13384;
                                            float _13397 = asfloat((_12723 ? _13387 : (_12728 && _13387)) ? 3212836864u : 1065353216u) * _13391;
                                            float _13398 = _13019 * _13393;
                                            float _13399 = _13398 + 0.0f;
                                            float _13400 = _13019 * _13395;
                                            float _13401 = _13400 + 0.0f;
                                            float _13403 = _13019 * _13397;
                                            float _13404 = _13403 + 0.0f;
                                            uint _13408 = asuint(heap_buf(NonUniformResourceIndex(_13344)).Load(min((1u + ((_13316 + _13335) * _13337)), 134217727u)).x);
                                            uint _13411 = _13408 >> 18u;
                                            uint _13412 = _13408 >> 9u;
                                            bool _13425 = _12920 && (_12986 && (_13012 && (1u == (1u & _13408))));
                                            float _13429 = exp2(float(int((_13408 >> 27u) - 24u)));
                                            bool _13436 = _12920 && (_12986 && (_13012 && (1u == (1u & _13412))));
                                            float _13441 = _13429 * float(510u & _13408);
                                            float _13442 = _13429 * float(510u & _13412);
                                            bool _13445 = _12920 && (_12986 && (_13012 && (1u == (1u & _13411))));
                                            float _13449 = _13429 * float(510u & _13411);
                                            float _13452 = _13441 * asfloat((_12723 ? _13425 : (_12728 && _13425)) ? 3212836864u : 1065353216u);
                                            float _13454 = asfloat((_12723 ? _13436 : (_12728 && _13436)) ? 3212836864u : 1065353216u) * _13442;
                                            float _13456 = asfloat((_12723 ? _13445 : (_12728 && _13445)) ? 3212836864u : 1065353216u) * _13449;
                                            float _13457 = _13016 * _13452;
                                            float _13458 = _13457 + _13399;
                                            float _13460 = _13016 * _13454;
                                            float _13461 = _13460 + _13401;
                                            float _13463 = _13016 * _13456;
                                            float _13464 = _13463 + _13404;
                                            _16026 = _15973;
                                            _16037 = _15973;
                                            _16048 = _12904;
                                            _16058 = asuint(_13464);
                                            _16068 = asuint(_13458);
                                            _16078 = asuint(heap_buf(NonUniformResourceIndex(_13344)).Load(min((1u + ((_13315 + _13335) * _13337)), 134217727u)).x);
                                            _16088 = _8307;
                                            _16098 = asuint(_13461);
                                            _16456 = false;
                                            _16469 = 0;
                                        }
                                        _16027 = _16026;
                                        _16038 = _16037;
                                        _16049 = _16048;
                                        _16059 = _16058;
                                        _16069 = _16068;
                                        _16079 = _16078;
                                        _16089 = _16088;
                                        _16099 = _16098;
                                        _16457 = _16456;
                                        _16470 = _16469;
                                    }
                                    _16028 = _16027;
                                    _16039 = _16038;
                                    _16050 = _16049;
                                    _16060 = _16059;
                                    _16070 = _16069;
                                    _16080 = _16079;
                                    _16090 = _16089;
                                    _16100 = _16099;
                                    _16458 = _16457;
                                    _16471 = _16470;
                                }
                                _15975 = _15973;
                                _15983 = _15973;
                                _15991 = _15973;
                                _15999 = _15973;
                                _16007 = _15973;
                                _16015 = _15973;
                                _16029 = _16028;
                                _16040 = _16039;
                                _16051 = _16050;
                                _16061 = _16060;
                                _16071 = _16070;
                                _16081 = _16080;
                                _16091 = _16090;
                                _16101 = _16100;
                                _16459 = _16458;
                                _16472 = _16471;
                            }
                            _15976 = _15975;
                            _15984 = _15983;
                            _15992 = _15991;
                            _16000 = _15999;
                            _16008 = _16007;
                            _16016 = _16015;
                            _16030 = _16029;
                            _16041 = _16040;
                            _16052 = _16051;
                            _16062 = _16061;
                            _16072 = _16071;
                            _16082 = _16081;
                            _16092 = _16091;
                            _16102 = _16101;
                            _16460 = _16459;
                            _16473 = _16472;
                        }
                        else
                        {
                            _15976 = _15973;
                            _15984 = _15973;
                            _15992 = _15973;
                            _16000 = _15973;
                            _16008 = _15973;
                            _16016 = _15973;
                            _16030 = _15973;
                            _16041 = _15973;
                            _16052 = _15973;
                            _16062 = _15973;
                            _16072 = _15973;
                            _16082 = _15973;
                            _16092 = _15973;
                            _16102 = _15973;
                            _16460 = false;
                            _16473 = _16468;
                        }
                        _15977 = _15976;
                        _15985 = _15984;
                        _15993 = _15992;
                        _16001 = _16000;
                        _16009 = _16008;
                        _16017 = _16016;
                        _16031 = _16030;
                        _16042 = _16041;
                        _13470 = _16052;
                        _13471 = _16062;
                        _13472 = _16072;
                        _13473 = _16082;
                        _13474 = _16092;
                        _13475 = _16102;
                        _16461 = _16460;
                        _15958 = _16473;
                    }
                    else
                    {
                        // The walk of the heap copy, replaced by a host ray query (trace_shadow_rays.hlsli); its result in
                        // the registers the code after X reads ("Live at X"). The site: console view 0x1D44, E 0x1E08, W [0x1E00, 0x4398), X 0x4398.
                        ShadowRaysPass _rpH;
                        _rpH.records = min(asuint(asfloat(_54.Load<uint>((min((((_119 + 640u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
                        _rpH.palette = min(asuint(asfloat(_54.Load<uint>((min((((_119 + 448u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
                        _rpH.key52 = _2118;
                        _rpH.key53 = _2123;
                        _rpH.lod_scale = _2773;
                        _rpH.zero_term = float3(asfloat(_2878), asfloat(_2879), asfloat(_2880));
                        // The structure in the view-heap slot of light record +0x60 bits 0-23 (0x1D44); title slot i is host
                        // slot i. Departure: a slot past the title's area (606782, where the
                        // translation clamps view slots) is not traced: the ray misses.
                        uint _rsH = asuint(asfloat(heap_srv_raw(_1936).Load<uint>(shifted(_1936, (min((_219 + 96u), 2147483584u) >> 2u) * 4 + 0)))) & 16777215u;
                        ShadowRaysHit _rhH = shadow_rays_miss(asfloat(_2934));
                        if (shows_structure(_rsH))
                        {
                            RaytracingAccelerationStructure _rsS = ResourceDescriptorHeap[_rsH];
                            _rhH = shadow_rays_trace(_rsS, float3(asfloat(_2878), asfloat(_2879), asfloat(_2880)), _2912, float3(asfloat(_2768), asfloat(_2770), asfloat(_2772)), asfloat(_2934), _rpH, _74);
                        }
                        uint _3010 = asuint(_rhH.t); // t, else t max
                        uint _3016 = asuint(_rhH.i); // I
                        uint _3014 = asuint(_rhH.j); // J
                        // The committed triangle and instance pointers: after X only tested (!= 0, the kind & 4 / & 7) and
                        // used as the addresses of the structure reads, which are the committed getters below.
                        uint _3018 = _rhH.hit ? 1u : 0u;
                        uint _3020 = _rhH.hit ? 1u : 0u;
                        // The cap flag (v53, all ones where the walk stopped at its cap), which X counts as a hit: the
                        // candidate loop's (trace_shadow_rays.hlsli, shadow_rays_trace_at).
                        uint _3378 = _rhH.cap;
                        bool _15964 = true; // the walk's normal exit
                        int _16462 = -1; // the walk's normal exit
                        uint _15974;
                        uint _15982;
                        uint _15990;
                        uint _15998;
                        uint _16006;
                        uint _16014;
                        uint _16025;
                        uint _16036;
                        uint _16047;
                        uint _16057;
                        uint _16067;
                        uint _16077;
                        uint _16087;
                        uint _16097;
                        bool _16455;
                        int _16467;
                        if (_15964)
                        {
                            bool _7483 = 4294967295u == _3378;
                            bool _7486 = 0u != _3018;
                            bool _7488 = 0u != (_7486 ? ((4u > (4u & _3018)) ? 1u : 2u) : 0u);
                            uint _15972;
                            uint _15981;
                            uint _15989;
                            uint _15997;
                            uint _16005;
                            uint _16013;
                            uint _16024;
                            uint _16035;
                            uint _16046;
                            uint _16056;
                            uint _16066;
                            uint _16076;
                            uint _16086;
                            uint _16096;
                            bool _16454;
                            int _16466;
                            if (_7483 ? false : (!_7488))
                            {
                                _15972 = _2707;
                                _15981 = _2708;
                                _15989 = _2709;
                                _15997 = 3296329728u;
                                _16005 = 0u;
                                _16013 = 1065353216u;
                                _16024 = _15973;
                                _16035 = _15973;
                                _16046 = _15973;
                                _16056 = _15973;
                                _16066 = _15973;
                                _16076 = _15973;
                                _16086 = _15973;
                                _16096 = _15973;
                                _16454 = false;
                                _16466 = _16462;
                            }
                            else
                            {
                                bool _7504 = 0u != _3020;
                                uint _7540 = _rhH.contribution; // instance +52 through the committed instance: CommittedInstanceContributionToHitGroupIndex
                                bool _7545 = _7486 ? (!_7504) : true;
                                bool _7547 = _7483 ? _7545 : (_7488 ? _7545 : true);
                                uint _7643;
                                if (_7547)
                                {
                                    _7643 = 0u;
                                }
                                else
                                {
                                    _7643 = _rhH.geometry; // triangle +48 >> 8 through the committed triangle: CommittedGeometryIndex
                                }
                                uint _7647 = min((((_119 + 640u) >> 5u) << 2u), 2147483584u);
                                uint _7653 = min(asuint(asfloat(_54.Load<uint>((_7647 >> 2u) * 4 + 0))), 999999u);
                                uint _7660 = min(asuint(asfloat(_54.Load<uint>((_420 >> 2u) * 4 + 0))), 999999u);
                                float _7663 = 0.0f + asfloat(_3010);
                                uint _7664 = asuint(_7663);
                                uint _7665 = (_7643 + (16383u & asuint(asfloat(_7540)))) * 116u;
                                bool _7681 = asuint(asfloat(heap_srv_raw(_7660).Load<uint>(shifted(_7660, (min(1808u, 2147483584u) >> 2u) * 4 + 0)))) == asuint(asfloat(heap_srv_raw(_7653).Load<uint>(shifted(_7653, (min((_7665 + 8u), 2147483584u) >> 2u) * 4 + 0))));
                                bool _7682 = !_7681;
                                uint _16023;
                                uint _16034;
                                uint _16045;
                                uint _16055;
                                uint _16065;
                                uint _16075;
                                uint _16085;
                                uint _16095;
                                bool _16453;
                                int _16465;
                                if (_7483 ? _7682 : (_7488 ? _7682 : true))
                                {
                                    _16023 = _7664;
                                    _16034 = 0u;
                                    _16045 = _15973;
                                    _16055 = _15973;
                                    _16065 = _15973;
                                    _16075 = _15973;
                                    _16085 = _15973;
                                    _16095 = _15973;
                                    _16453 = true;
                                    _16465 = _16462;
                                }
                                else
                                {
                                    uint _7690 = min(asuint(asfloat(_54.Load<uint>((_7647 >> 2u) * 4 + 0))), 999999u);
                                    uint _7698 = asuint(asfloat(heap_srv_raw(_7690).Load<uint>(shifted(_7690, (min((_7665 + 88u), 2147483584u) >> 2u) * 4 + 0))));
                                    uint _7709 = _7698 >> 9u;
                                    uint _7710 = _7698 >> 18u;
                                    bool _7721 = _7681 && (1u == (1u & _7698));
                                    float _7725 = exp2(float(int((_7698 >> 27u) - 24u)));
                                    float _7729 = float(510u & _7698) * _7725;
                                    float _7730 = float(510u & _7709) * _7725;
                                    float _7732 = float(510u & _7710) * _7725;
                                    bool _7733 = _7681 && (1u == (1u & _7709));
                                    float _7739 = asfloat((_7483 ? _7721 : (_7488 && _7721)) ? 3212836864u : 1065353216u) * _7729;
                                    float _7741 = asfloat((_7483 ? _7733 : (_7488 && _7733)) ? 3212836864u : 1065353216u) * _7730;
                                    bool _7742 = _7681 && (1u == (1u & _7710));
                                    float _7747 = asfloat((_7483 ? _7742 : (_7488 && _7742)) ? 3212836864u : 1065353216u) * _7732;
                                    bool _7748 = 0u == (8u & asuint(asfloat(heap_srv_raw(_7690).Load<uint>(shifted(_7690, (min((_7665 + 4u), 2147483584u) >> 2u) * 4 + 0)))));
                                    bool _7749 = !_7748;
                                    uint _16022;
                                    uint _16033;
                                    uint _16044;
                                    uint _16054;
                                    uint _16064;
                                    uint _16074;
                                    uint _16084;
                                    uint _16094;
                                    bool _16452;
                                    int _16464;
                                    if (_7483 ? _7749 : (_7488 ? _7749 : true))
                                    {
                                        _16022 = _7664;
                                        _16033 = 1065353216u;
                                        _16044 = _15973;
                                        _16054 = _15973;
                                        _16064 = _15973;
                                        _16074 = _15973;
                                        _16084 = _15973;
                                        _16094 = _15973;
                                        _16452 = true;
                                        _16464 = _16462;
                                    }
                                    else
                                    {
                                        uint _7757 = min(asuint(asfloat(_54.Load<uint>((_7647 >> 2u) * 4 + 0))), 999999u);
                                        float _7758 = _7741 * _7741;
                                        float _7759 = _7739 * _7739;
                                        float _7760 = _7759 + _7758;
                                        float _7761 = _7747 * _7747;
                                        float _7762 = _7761 + _7760;
                                        uint _7773 = asuint(asfloat(heap_srv_raw(_7757).Load<uint>(shifted(_7757, (min((_7665 + 20u), 2147483584u) >> 2u) * 4 + 0))));
                                        bool _7774 = 0u != _7773;
                                        bool _7775 = !_7774;
                                        uint _16021;
                                        uint _16032;
                                        uint _16043;
                                        uint _16053;
                                        uint _16063;
                                        uint _16073;
                                        uint _16083;
                                        uint _16093;
                                        bool _16451;
                                        int _16463;
                                        if (_7483 ? _7775 : (_7488 ? _7775 : true))
                                        {
                                            _16021 = _7664;
                                            _16032 = asuint(clamp(sqrt(_7762), 0.0f, 1.0f));
                                            _16043 = _15973;
                                            _16053 = _15973;
                                            _16063 = _15973;
                                            _16073 = _15973;
                                            _16083 = _15973;
                                            _16093 = _15973;
                                            _16451 = true;
                                            _16463 = _16462;
                                        }
                                        else
                                        {
                                            float _7778 = asfloat(_3016);
                                            float _7779 = 1.0f - _7778;
                                            float _7781 = _7779 - asfloat(_3014);
                                            uint _7901;
                                            uint _7902;
                                            if (_7547)
                                            {
                                                _7901 = 4294967295u;
                                                _7902 = asuint(_7730);
                                            }
                                            else
                                            {
                                                uint _7783 = 7u & _3018;
                                                uint _7821 = (_7783 << 2u) + 52u;
                                                _7901 = _rhH.primitive; // triangle +52 / +56 by the pointer's kind: CommittedPrimitiveIndex
                                                _7902 = _7821;
                                            }
                                            uint _7908 = min(asuint(asfloat(_54.Load<uint>((_7647 >> 2u) * 4 + 0))), 999999u);
                                            uint _7923 = asuint(asfloat(heap_srv_raw(_7908).Load<uint>(shifted(_7908, (min((_7665 + 24u), 2147483584u) >> 2u) * 4 + 0))));
                                            uint _7924 = asuint(asfloat(heap_srv_raw(_7908).Load<uint>(shifted(_7908, (min((_7665 + 12u), 2147483584u) >> 2u) * 4 + 0)))) << 5u;
                                            bool _7925 = int(0u) > int(_7923);
                                            bool _7926 = !_7925;
                                            uint _8047;
                                            uint _8048;
                                            uint _8049;
                                            uint _8050;
                                            if (_7483 ? _7926 : (_7488 ? _7926 : true))
                                            {
                                                _8047 = _7924;
                                                _8048 = _7923;
                                                _8049 = _7901;
                                                _8050 = _7902;
                                            }
                                            else
                                            {
                                                uint _7931 = min(min((_7924 >> 5u), 606782u), 999999u);
                                                uint _7934 = min(0u, 2147483584u) >> 2u;
                                                float2 _7941 = asfloat(uint2(heap_srv_raw(NonUniformResourceIndex(_7931)).Load<uint>(shifted(_7931, _7934 * 4 + 0)), heap_srv_raw(NonUniformResourceIndex(_7931)).Load<uint>(shifted(_7931, (_7934 + 1u) * 4 + 0))));
                                                uint _7948 = ((asuint(_7941.x) << 4u) & 2097136u) | 12u;
                                                uint _7956 = asuint(asfloat(heap_srv_raw(NonUniformResourceIndex(_7931)).Load<uint>(shifted(_7931, (min(((_7901 << 2u) + _7948), 2147483584u) >> 2u) * 4 + 0))));
                                                uint _7961 = min((12u + (32752u & (_7956 >> 17u))), 2147483584u) >> 2u;
                                                float2 _7968 = asfloat(uint2(heap_srv_raw(NonUniformResourceIndex(_7931)).Load<uint>(shifted(_7931, _7961 * 4 + 0)), heap_srv_raw(NonUniformResourceIndex(_7931)).Load<uint>(shifted(_7931, (_7961 + 1u) * 4 + 0))));
                                                uint _7981 = (_7948 + (asuint(_7941.y) << 2u)) + ((((asuint(_7968.x) << 2u) & 65536u) | (65535u & asuint(_7968.y))) << 1u);
                                                uint _7983 = _7981 + (254u & (_7956 << 1u));
                                                uint _7990 = asuint(asfloat(heap_srv_raw(NonUniformResourceIndex(_7931)).Load<uint>(shifted(_7931, (min((2147483644u & _7983), 2147483584u) >> 2u) * 4 + 0))));
                                                uint _7997 = _7981 + (254u & (_7956 >> 6u));
                                                bool _8002 = _7681 && (_7748 && (_7774 && (_7925 && (1u == (1u & (_7983 >> 1u))))));
                                                uint _8012 = asuint(asfloat(heap_srv_raw(NonUniformResourceIndex(_7931)).Load<uint>(shifted(_7931, (min((2147483644u & _7997), 2147483584u) >> 2u) * 4 + 0))));
                                                uint _8019 = _7981 + (254u & (_7956 >> 13u));
                                                bool _8025 = _7681 && (_7748 && (_7774 && (_7925 && (1u == (1u & (_7997 >> 1u))))));
                                                uint _8034 = asuint(asfloat(heap_srv_raw(NonUniformResourceIndex(_7931)).Load<uint>(shifted(_7931, (min((2147483644u & _8019), 2147483584u) >> 2u) * 4 + 0))));
                                                uint _8038 = 1u & (_8019 >> 1u);
                                                bool _8043 = _7681 && (_7748 && (_7774 && (_7925 && (1u == _8038))));
                                                _8047 = _8038;
                                                _8048 = (_7483 ? _8002 : (_7488 && _8002)) ? (_7990 >> 16u) : (65535u & _7990);
                                                _8049 = (_7483 ? _8043 : (_7488 && _8043)) ? (_8034 >> 16u) : (65535u & _8034);
                                                _8050 = (_7483 ? _8025 : (_7488 && _8025)) ? (_8012 >> 16u) : (65535u & _8012);
                                            }
                                            uint _8076;
                                            uint _8077;
                                            uint _8078;
                                            if (_7483 ? _7925 : (_7488 ? _7925 : true))
                                            {
                                                _8076 = _8048;
                                                _8077 = _8049;
                                                _8078 = _8050;
                                            }
                                            else
                                            {
                                                uint _8056 = ((_8049 << 1u) + _8049) + (2147483647u & _8048);
                                                uint _8059 = min(min((_8047 >> 5u), 606782u), 999999u);
                                                _8076 = asuint(heap_buf(NonUniformResourceIndex(_8059)).Load(min(_8056, 134217727u)).x);
                                                _8077 = asuint(heap_buf(NonUniformResourceIndex(_8059)).Load(min((2u + _8056), 134217727u)).x);
                                                _8078 = asuint(heap_buf(NonUniformResourceIndex(_8059)).Load(min((1u + _8056), 134217727u)).x);
                                            }
                                            uint _8084 = min(asuint(asfloat(_54.Load<uint>((_7647 >> 2u) * 4 + 0))), 999999u);
                                            uint _8088 = min((_7665 + 28u), 2147483584u) >> 2u;
                                            float2 _8095 = asfloat(uint2(heap_srv_raw(_8084).Load<uint>(shifted(_8084, _8088 * 4 + 0)), heap_srv_raw(_8084).Load<uint>(shifted(_8084, (_8088 + 1u) * 4 + 0))));
                                            uint _8097 = asuint(_8095.x);
                                            uint _8099 = asuint(_8095.y);
                                            uint _8106 = min(min(((_7773 << 5u) >> 5u), 606782u), 999999u);
                                            uint _8112 = asuint(heap_buf(NonUniformResourceIndex(_8106)).Load(min((1u + ((_8076 + _8097) * _8099)), 134217727u)).x);
                                            uint _8115 = _8112 >> 9u;
                                            uint _8116 = _8112 >> 18u;
                                            bool _8129 = _7681 && (_7748 && (_7774 && (1u == (1u & _8112))));
                                            float _8133 = exp2(float(int((_8112 >> 27u) - 24u)));
                                            bool _8139 = _7681 && (_7748 && (_7774 && (1u == (1u & _8115))));
                                            float _8145 = _8133 * float(510u & _8112);
                                            float _8146 = _8133 * float(510u & _8115);
                                            bool _8149 = _7681 && (_7748 && (_7774 && (1u == (1u & _8116))));
                                            float _8153 = _8133 * float(510u & _8116);
                                            float _8155 = _8145 * asfloat((_7483 ? _8129 : (_7488 && _8129)) ? 3212836864u : 1065353216u);
                                            float _8157 = asfloat((_7483 ? _8139 : (_7488 && _8139)) ? 3212836864u : 1065353216u) * _8146;
                                            float _8159 = asfloat((_7483 ? _8149 : (_7488 && _8149)) ? 3212836864u : 1065353216u) * _8153;
                                            float _8160 = _7781 * _8155;
                                            float _8161 = _8160 + 0.0f;
                                            float _8162 = _7781 * _8157;
                                            float _8163 = _8162 + 0.0f;
                                            float _8165 = _7781 * _8159;
                                            float _8166 = _8165 + 0.0f;
                                            uint _8170 = asuint(heap_buf(NonUniformResourceIndex(_8106)).Load(min((1u + ((_8078 + _8097) * _8099)), 134217727u)).x);
                                            uint _8173 = _8170 >> 18u;
                                            uint _8174 = _8170 >> 9u;
                                            bool _8187 = _7681 && (_7748 && (_7774 && (1u == (1u & _8170))));
                                            float _8191 = exp2(float(int((_8170 >> 27u) - 24u)));
                                            bool _8198 = _7681 && (_7748 && (_7774 && (1u == (1u & _8174))));
                                            float _8203 = _8191 * float(510u & _8170);
                                            float _8204 = _8191 * float(510u & _8174);
                                            bool _8207 = _7681 && (_7748 && (_7774 && (1u == (1u & _8173))));
                                            float _8211 = _8191 * float(510u & _8173);
                                            float _8214 = _8203 * asfloat((_7483 ? _8187 : (_7488 && _8187)) ? 3212836864u : 1065353216u);
                                            float _8216 = asfloat((_7483 ? _8198 : (_7488 && _8198)) ? 3212836864u : 1065353216u) * _8204;
                                            float _8218 = asfloat((_7483 ? _8207 : (_7488 && _8207)) ? 3212836864u : 1065353216u) * _8211;
                                            float _8219 = _7778 * _8214;
                                            float _8220 = _8219 + _8161;
                                            float _8222 = _7778 * _8216;
                                            float _8223 = _8222 + _8163;
                                            float _8225 = _7778 * _8218;
                                            float _8226 = _8225 + _8166;
                                            _16021 = _15973;
                                            _16032 = _15973;
                                            _16043 = _7664;
                                            _16053 = asuint(_8226);
                                            _16063 = asuint(_8220);
                                            _16073 = asuint(heap_buf(NonUniformResourceIndex(_8106)).Load(min((1u + ((_8077 + _8097) * _8099)), 134217727u)).x);
                                            _16083 = _3014;
                                            _16093 = asuint(_8223);
                                            _16451 = false;
                                            _16463 = 0;
                                        }
                                        _16022 = _16021;
                                        _16033 = _16032;
                                        _16044 = _16043;
                                        _16054 = _16053;
                                        _16064 = _16063;
                                        _16074 = _16073;
                                        _16084 = _16083;
                                        _16094 = _16093;
                                        _16452 = _16451;
                                        _16464 = _16463;
                                    }
                                    _16023 = _16022;
                                    _16034 = _16033;
                                    _16045 = _16044;
                                    _16055 = _16054;
                                    _16065 = _16064;
                                    _16075 = _16074;
                                    _16085 = _16084;
                                    _16095 = _16094;
                                    _16453 = _16452;
                                    _16465 = _16464;
                                }
                                _15972 = _15973;
                                _15981 = _15973;
                                _15989 = _15973;
                                _15997 = _15973;
                                _16005 = _15973;
                                _16013 = _15973;
                                _16024 = _16023;
                                _16035 = _16034;
                                _16046 = _16045;
                                _16056 = _16055;
                                _16066 = _16065;
                                _16076 = _16075;
                                _16086 = _16085;
                                _16096 = _16095;
                                _16454 = _16453;
                                _16466 = _16465;
                            }
                            _15974 = _15972;
                            _15982 = _15981;
                            _15990 = _15989;
                            _15998 = _15997;
                            _16006 = _16005;
                            _16014 = _16013;
                            _16025 = _16024;
                            _16036 = _16035;
                            _16047 = _16046;
                            _16057 = _16056;
                            _16067 = _16066;
                            _16077 = _16076;
                            _16087 = _16086;
                            _16097 = _16096;
                            _16455 = _16454;
                            _16467 = _16466;
                        }
                        else
                        {
                            _15974 = _15973;
                            _15982 = _15973;
                            _15990 = _15973;
                            _15998 = _15973;
                            _16006 = _15973;
                            _16014 = _15973;
                            _16025 = _15973;
                            _16036 = _15973;
                            _16047 = _15973;
                            _16057 = _15973;
                            _16067 = _15973;
                            _16077 = _15973;
                            _16087 = _15973;
                            _16097 = _15973;
                            _16455 = false;
                            _16467 = _16462;
                        }
                        _15977 = _15974;
                        _15985 = _15982;
                        _15993 = _15990;
                        _16001 = _15998;
                        _16009 = _16006;
                        _16017 = _16014;
                        _16031 = _16025;
                        _16042 = _16036;
                        _13470 = _16047;
                        _13471 = _16057;
                        _13472 = _16067;
                        _13473 = _16077;
                        _13474 = _16087;
                        _13475 = _16097;
                        _16461 = _16455;
                        _15958 = _16467;
                    }
                    uint _13524;
                    uint _13525;
                    bool _15953;
                    switch (_15958)
                    {
                        case 0:
                        {
                            uint _13477 = _13473 >> 9u;
                            uint _13479 = _13473 >> 18u;
                            float _13491 = exp2(float(int((_13473 >> 27u) - 24u)));
                            float _13496 = _13491 * float(510u & _13477);
                            float _13497 = _13491 * float(510u & _13473);
                            float _13498 = _13491 * float(510u & _13479);
                            float _13501 = asfloat((1u == (1u & _13477)) ? 3212836864u : 1065353216u) * _13496;
                            float _13503 = _13497 * asfloat((1u == (1u & _13473)) ? 3212836864u : 1065353216u);
                            float _13505 = asfloat((1u == (1u & _13479)) ? 3212836864u : 1065353216u) * _13498;
                            float _13506 = asfloat(_13474);
                            float _13508 = _13506 * _13501;
                            float _13509 = _13508 + asfloat(_13475);
                            float _13511 = _13506 * _13503;
                            float _13512 = _13511 + asfloat(_13472);
                            float _13514 = _13506 * _13505;
                            float _13515 = _13514 + asfloat(_13471);
                            float _13516 = _13509 * _13509;
                            float _13517 = _13512 * _13512;
                            float _13518 = _13517 + _13516;
                            float _13519 = _13515 * _13515;
                            float _13520 = _13519 + _13518;
                            _13524 = _13470;
                            _13525 = asuint(clamp(sqrt(_13520), 0.0f, 1.0f));
                            _15953 = true;
                            break;
                        }
                        case 1:
                        {
                            return;
                        }
                        default:
                        {
                            _13524 = _16031;
                            _13525 = _16042;
                            _15953 = _16461;
                            break;
                        }
                    }
                    uint _15978;
                    uint _15986;
                    uint _15994;
                    uint _16002;
                    uint _16010;
                    uint _16018;
                    if (_15953)
                    {
                        float _13527 = 0.0f + asfloat(_13525);
                        _15978 = _2707;
                        _15986 = _2708;
                        _15994 = _2709;
                        _16002 = _13524;
                        _16010 = asuint(_13527);
                        _16018 = 0u;
                    }
                    else
                    {
                        _15978 = _15977;
                        _15986 = _15985;
                        _15994 = _15993;
                        _16002 = _16001;
                        _16010 = _16009;
                        _16018 = _16017;
                    }
                    _15979 = _15978;
                    _15987 = _15986;
                    _15995 = _15994;
                    _16003 = _16002;
                    _16011 = _16010;
                    _16019 = _16018;
                }
                _15980 = _15979;
                _15988 = _15987;
                _15996 = _15995;
                _16004 = _16003;
                _16012 = _16011;
                _16020 = _16019;
            }
            _13533 = _15980;
            _13534 = _15988;
            _13535 = _15996;
            _13536 = _16004;
            _13537 = _16012;
            _13538 = _16020;
        }
        GroupMemoryBarrierWithGroupSync();
        uint _13544 = min(asuint(asfloat(_54.Load<uint>((_180 >> 2u) * 4 + 0))), 999999u);
        float _13545 = _308 - _983;
        float _13546 = _302 - _970;
        float _13547 = _314 - _967;
        float _13548 = _13545 * _13545;
        uint _13549 = _219 + 128u;
        float _13550 = _13546 * _13546;
        float _13551 = _13550 + _13548;
        float _13552 = _13547 * _13547;
        float _13553 = _13552 + _13551;
        uint _13568 = asuint(asfloat(heap_srv_raw(_13544).Load<uint>(shifted(_13544, (min(_13549, 2147483584u) >> 2u) * 4 + 0))));
        uint4 _13586 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_126 >> 2u) * 4 + 0))), 12u));
        float _13589 = 1.0f / sqrt(_13553);
        float2 _13592 = spvUnpackHalf2x16(_13568 & 65535u);
        float _13593 = _13592.x;
        uint _13594 = asuint(_13593);
        float2 _13596 = spvUnpackHalf2x16((_13568 >> 16u) & 65535u);
        float _13597 = _13596.x;
        uint _13598 = asuint(_13597);
        float _13599 = asfloat(_13536);
        float _13600 = _13599 * _13589;
        float _13607 = (((_13594 | _13598) & 2147483647u) == 0u) ? asfloat(_13594 & _13598) : max(_13593, _13597);
        uint _13609 = asuint(_13607);
        float _13616 = ((((_13609 | 953267991u) & 2147483647u) == 0u) ? asfloat(_13609 & 953267991u) : max(_13607, 9.9999997473787516355514526367188e-05f)) * _13600;
        float _13625 = ((asuint(_13616) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _13616);
        float _13626 = 0.0199999995529651641845703125f * _13625;
        uint _13628 = asuint(_13626);
        uint _13636 = WaveReadLaneFirst(asuint(asfloat(heap_srv_raw(_13544).Load<uint>(shifted(_13544, (min(((_213 * 512u) + 108u), 2147483584u) >> 2u) * 4 + 0)))));
        float _13642 = asfloat(_13586.x) * _958;
        float _13645 = asfloat(_13537) + asfloat((((_13636 >> 22u) & 1u) != 0u) ? asuint(spvUnpackHalf2x16(asuint(asfloat(heap_srv_raw(_13544).Load<uint>(shifted(_13544, (min((_13549 + 4u), 2147483584u) >> 2u) * 4 + 0)))) & 65535u).x) : 0u);
        uint _13667;
        if ((_13645 > ((((981668463u | _13628) & 2147483647u) == 0u) ? asfloat(981668463u & _13628) : max(0.001000000047497451305389404296875f, _13626))) && (_13645 > _13642))
        {
            _13667 = 4294967295u;
        }
        else
        {
            _13667 = (asuint(table_cbv(asuint(asfloat(_54.Load<uint>((min((((_119 + 5824u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 13u)).y != 0u) ? 4294967295u : 0u;
        }
        bool _13676 = _150 >= 32u;
        bool _13684 = shadow_tile_any(_150 >> 5u, _13667 == 4294967295u);
        uint _13690 = min(asuint(asfloat(_54.Load<uint>((_180 >> 2u) * 4 + 0))), 999999u);
        uint _13697 = min(asuint(asfloat(_54.Load<uint>((_254 >> 2u) * 4 + 0))), 999999u);
        uint _13703 = (_13636 >> 21u) & 1u;
        uint _13721 = (asuint(asfloat(heap_srv_raw(_13690).Load<uint>(shifted(_13690, (min((_219 + 52u), 2147483584u) >> 2u) * 4 + 0)))) >> 16u) & 511u;
        uint _13733 = _13684 ? 0u : 1065353216u;
        uint _13737 = (WaveGetLaneIndex() & 3u) << 1u;
        uint _13741 = WaveGetLaneIndex() & 4294967292u;
        uint _13743 = _13741 | ((177u >> _13737) & 3u);
        uint _13744 = WaveReadLaneAt(_13538, _13743);
        uint _13747 = _13741 | ((27u >> _13737) & 3u);
        uint _13748 = WaveReadLaneAt(_13538, _13747);
        uint _13753 = _13741 | ((78u >> _13737) & 3u);
        uint _13754 = WaveReadLaneAt(_13538, _13753);
        uint _13755 = WaveReadLaneAt(_959, _13743);
        uint _13756 = WaveReadLaneAt(_959, _13747);
        uint _13757 = WaveReadLaneAt(_959, _13753);
        uint _13758 = WaveReadLaneAt(_13733, _13743);
        uint _13759 = WaveReadLaneAt(_13733, _13753);
        uint _13763 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_432 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_340, _338), 0u)).y);
        float4 _13772 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_119 + 3520u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_340, _338), 0u));
        float _13774 = _13772.x;
        bool _13779 = 1u == (3u & _13763);
        bool _13780 = 2u == (7u & _13763);
        uint _13781 = WaveReadLaneAt(_13733, _13747);
        bool _13782 = 1u == (1u & (_13763 >> 6u));
        uint _14767;
        uint _14768;
        if (_13684 || ((_13703 == 0u) || (_13721 > 510u)))
        {
            uint _14618 = min(asuint(asfloat(_54.Load<uint>((_497 >> 2u) * 4 + 0))), 999999u);
            float _14624 = asfloat(heap_srv_raw(_14618).Load<uint>(shifted(_14618, (_553 >> 2u) * 4 + 0)));
            float _14629 = asfloat(heap_srv_raw(_14618).Load<uint>(shifted(_14618, (_554 >> 2u) * 4 + 0))) + 1.0f;
            float _14630 = _14629 - _13774;
            float _14631 = 1.0f / _14630;
            float _14632 = _14624 * _14631;
            float _14636 = ((_14624 == 0.0f) || (_14631 == 0.0f)) ? 0.0f : _14632;
            float _14639 = (-0.0f) - _14636;
            float _14640 = (_13779 || (_13780 || _13782)) ? _14639 : _14636;
            uint _14641 = asuint(_14640);
            float _14643 = 1.0f / abs(_14640);
            float _14646 = (-0.0f) - abs(_958);
            float _14647 = mad(_14646, _14643, 1.0f);
            bool _14650 = 0.0199999995529651641845703125f > abs(_14647);
            uint _15966;
            uint _15967;
            if (4294967295u == (_14650 ? ((_14650 && ((_14650 ? ((_14650 ? ((_14650 && (0.0f > _14640)) ? 4294967295u : 0u) : 4294967295u) + uint(_14650 && (0.0f < _14640))) : _14641) != (_14650 ? ((_14650 ? ((_14650 && (0.0f > _958)) ? 4294967295u : 0u) : asuint(_14647)) + uint(_14650 && (0.0f < _958))) : 4294967295u))) ? 4294967295u : 0u) : 4294967295u))
            {
                float _14675 = 1.0f / asfloat(2147483647u & _959);
                float _14676 = asfloat(_13744);
                float _14677 = 0.25f * _14676;
                bool _14678 = _14676 == 0.0f;
                float _14682 = 1.0f / abs(asfloat(_13755));
                float _14683 = asfloat(_13538);
                float _14687 = 1.0f / abs(asfloat(_13757));
                float _14689 = (-0.0f) - asfloat(2147483647u & _14641);
                float _14691 = asfloat(_13754);
                float _14695 = 1.0f / abs(asfloat(_13756));
                bool _14698 = 0.02500000037252902984619140625f > abs(mad(_14689, _14675, 1.0f));
                float _14699 = asfloat(_13748);
                bool _14704 = 0.02500000037252902984619140625f > abs(mad(_14689, _14682, 1.0f));
                bool _14707 = 0.02500000037252902984619140625f > abs(mad(_14689, _14687, 1.0f));
                bool _14711 = 0.02500000037252902984619140625f > abs(mad(_14689, _14695, 1.0f));
                uint _14763;
                uint _14764;
                if (_14698 ? false : (_14704 ? false : (_14707 ? false : (!_14711))))
                {
                    _14763 = 0u;
                    _14764 = asuint(mad(0.25f, _14699, mad(0.25f, _14691, mad(0.25f, _14683, _14678 ? 0.0f : _14677))));
                }
                else
                {
                    float _14718 = asfloat(_14698 ? 1065353216u : 0u);
                    float _14719 = asfloat(_14704 ? 1065353216u : 0u);
                    float _14720 = _14718 + _14719;
                    float _14721 = asfloat(_14711 ? 1065353216u : 0u);
                    float _14722 = asfloat(_14707 ? 1065353216u : 0u);
                    float _14723 = _14721 + _14722;
                    float _14724 = _14720 + _14723;
                    float _14725 = 1.0f / _14724;
                    float _14726 = _14725 * _14719;
                    bool _14727 = _14725 == 0.0f;
                    float _14730 = (_14727 || (_14719 == 0.0f)) ? 0.0f : _14726;
                    float _14731 = _14725 * _14718;
                    float _14734 = (_14727 || (_14718 == 0.0f)) ? 0.0f : _14731;
                    float _14735 = _14725 * _14722;
                    float _14738 = (_14727 || (_14722 == 0.0f)) ? 0.0f : _14735;
                    float _14739 = _14725 * _14721;
                    float _14742 = (_14727 || (_14721 == 0.0f)) ? 0.0f : _14739;
                    float _14743 = asfloat(_13758);
                    float _14744 = _14743 * _14730;
                    bool _14746 = _14730 == 0.0f;
                    float _14749 = _14676 * _14730;
                    _14763 = uint(mad(asfloat(_13781), _14742, mad(asfloat(_13759), _14738, mad(asfloat(_13733), _14734, ((_14743 == 0.0f) || _14746) ? 0.0f : _14744))));
                    _14764 = asuint(mad(_14699, _14742, mad(_14691, _14738, mad(_14683, _14734, (_14678 || _14746) ? 0.0f : _14749))));
                }
                _15966 = _14763;
                _15967 = _14764;
            }
            else
            {
                _15966 = 0u;
                _15967 = _13538;
            }
            _14767 = _15966;
            _14768 = _15967;
        }
        else
        {
            float _13806 = asfloat(_13534);
            float _13807 = _13806 * _13806;
            bool _13808 = _13806 == 0.0f;
            float _13812 = asfloat(_13533);
            float _13814 = asfloat(_13535);
            float _13816 = rsqrt(mad(_13814, _13814, mad(_13812, _13812, _13808 ? 0.0f : _13807)));
            float4 _13817 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_116 + 288u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_340, _338), 0u));
            uint _13833 = min(asuint(asfloat(_54.Load<uint>((min((((_116 + 128u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
            uint _13840 = min(asuint(asfloat(_54.Load<uint>((_497 >> 2u) * 4 + 0))), 999999u);
            float _13846 = asfloat(heap_srv_raw(_13840).Load<uint>(shifted(_13840, (min(4u, 2147483584u) >> 2u) * 4 + 0)));
            float _13850 = asfloat(heap_srv_raw(_13840).Load<uint>(shifted(_13840, (_553 >> 2u) * 4 + 0)));
            float _13862 = asfloat(heap_srv_raw(_13840).Load<uint>(shifted(_13840, (_535 >> 2u) * 4 + 0)));
            float _13866 = asfloat(heap_srv_raw(_13840).Load<uint>(shifted(_13840, (_541 >> 2u) * 4 + 0)));
            float _13870 = asfloat(heap_srv_raw(_13840).Load<uint>(shifted(_13840, (_547 >> 2u) * 4 + 0)));
            uint _13871 = _13721 << 3u;
            uint _13872 = min(_13871, 2147483584u);
            uint _13879 = min((_13871 + 4u), 2147483584u);
            uint _13885 = WaveReadLaneFirst(uint(asfloat(_13586.y)));
            float _13889 = asfloat(heap_srv_raw(_13840).Load<uint>(shifted(_13840, (_554 >> 2u) * 4 + 0))) + 1.0f;
            float _13890 = _13889 - _13774;
            float _13891 = 1.0f / _13890;
            float _13892 = _13817.x + _667;
            float _13893 = _13817.y + _663;
            float _13894 = _13850 * _13891;
            float _13898 = ((_13850 == 0.0f) || (_13891 == 0.0f)) ? 0.0f : _13894;
            float _13900 = _13816 * _13812;
            bool _13901 = _13816 == 0.0f;
            float _13905 = _13866 * _13892;
            bool _13906 = _13866 == 0.0f;
            float _13910 = _13870 * _13893;
            bool _13911 = _13870 == 0.0f;
            float _13915 = _13816 * _13806;
            float _13917 = (_13901 || _13808) ? 0.0f : _13915;
            float _13918 = frac(mad(0.61803400516510009765625f, float((_13885 & 63u) & 255u), heap_tex2darray(min(asuint(asfloat(_54.Load<uint>((_376 >> 2u) * 4 + 0))), 999999u)).Load(int4(uint3(_342, _341, 0u), 0u)).x));
            float _13920 = (_13918 >= 1.0f) ? 0.999999940395355224609375f : _13918;
            float _13921 = mad(asfloat(heap_srv_raw(_13840).Load<uint>(shifted(_13840, (_529 >> 2u) * 4 + 0))), (_13906 || (_13892 == 0.0f)) ? 0.0f : _13905, -0.5f);
            float _13923 = mad(_13862, (_13911 || (_13893 == 0.0f)) ? 0.0f : _13910, -0.5f);
            float _13924 = _13816 * _13814;
            float _13930 = (-0.0f) - _13898;
            float _13931 = (_13779 || (_13780 || _13782)) ? _13930 : _13898;
            uint _13932 = uint(_13921);
            uint _13933 = uint(_13923);
            uint _14494;
            uint _14495;
            uint _14496;
            uint _14497;
            if ((asuint(asfloat(heap_srv_raw(_13833).Load<uint>(shifted(_13833, (_13879 >> 2u) * 4 + 0)))) < _13932) || (asuint(asfloat(heap_srv_raw(_13833).Load<uint>(shifted(_13833, (_13872 >> 2u) * 4 + 0)))) > _13932))
            {
                _14494 = _702;
                _14495 = _13538;
                _14496 = 1065353216u;
                _14497 = 0u;
            }
            else
            {
                uint _13937 = _142 + 1u;
                uint _13948 = min(asuint(asfloat(_54.Load<uint>((min((((_116 + 160u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
                float _13953 = frac(_13921);
                float _13955 = (_13953 >= 1.0f) ? 0.999999940395355224609375f : _13953;
                float _13956 = frac(_13923);
                float _13958 = (_13956 >= 1.0f) ? 0.999999940395355224609375f : _13956;
                float _13960 = 1.0f / float(_13937 & 255u);
                float _13961 = 1.0f - _13955;
                float _13963 = 4294966784.0f * _13960;
                uint _13968 = WaveReadLaneFirst(uint((_13960 == 0.0f) ? 0.0f : _13963));
                uint _13980 = uint((uint64_t(_13932) * uint64_t(_13968 + uint((uint64_t(_13968) * uint64_t((~_142) * _13968)) >> 32ull))) >> 32ull);
                uint _13993 = _13932 - (_13980 * _13937);
                uint _13994 = asuint(asfloat(heap_srv_raw(_13948).Load<uint>(shifted(_13948, (_13872 >> 2u) * 4 + 0)))) + _13932;
                uint _13995 = asuint(asfloat(heap_srv_raw(_13948).Load<uint>(shifted(_13948, (_13879 >> 2u) * 4 + 0)))) + _13933;
                bool _13996 = _13937 <= _13993;
                uint _14001 = _13996 ? (1u + _13980) : _13980;
                float _14003 = 1.0f - _13958;
                float _14008 = mad(_13961, _13958, _14003);
                uint _14012 = (_141 << 2u) & 4u;
                uint _14015 = 7u & _13933;
                float _14016 = mad(_13958, _13955, _14008);
                bool _14022 = (0.0f < _14016) || (0.0f > _14016);
                float _14023 = _14003 * _13961;
                uint _14029 = _14022 ? asuint(((_14003 == 0.0f) || (_13961 == 0.0f)) ? 0.0f : _14023) : asuint(_13961);
                float _14030 = _14016 * _13920;
                uint _14036 = _14022 ? asuint(((_14016 == 0.0f) || (_13920 == 0.0f)) ? 0.0f : _14030) : asuint(_13958);
                float _14038 = asfloat(_14036);
                bool _14040 = _14038 > asfloat(_14029);
                bool _14042 = _14022 && _14040;
                uint _14051 = _14042 ? ((_14022 && (_14040 && (_14038 > _14003))) ? (_14042 ? ((_14022 && (_14040 && (_14038 > _14008))) ? 3u : 2u) : asuint(_14008)) : 1u) : (_14022 ? 0u : 4294967295u);
                uint _14052 = 1u & _14051;
                uint _14053 = _14051 >> 1u;
                uint _14054 = _14052 + ((_14012 ^ 7u) & ((_13937 <= (_13996 ? (_13993 - _13937) : _13993)) ? (1u + _14001) : _14001));
                uint _14055 = _14053 + _14015;
                uint _14056 = _14054 >> 3u;
                bool _14060 = int(7u) < int(_14055);
                uint _14066 = _14060 ? (_14055 + (_14060 ? ((_14060 ? uint(int(_14055) >> int(31u)) : _14056) >> 29u) : _14056)) : _14056;
                uint _14069 = _14060 ? (4294967288u & _14066) : _14029;
                uint _14073 = _14060 ? (_14055 - _14069) : _14055;
                uint _14093;
                uint _14094;
                if (_14060)
                {
                    _14093 = _14060 ? uint(int(_14066) >> int(3u)) : _14056;
                    _14094 = _14073;
                }
                else
                {
                    bool _14074 = int(0u) > int(_14073);
                    uint _14076 = _14074 ? (1u + _14073) : _14036;
                    uint _14082 = _14074 ? (_14076 + (_14074 ? ((_14074 ? uint(int(_14076) >> int(31u)) : 0u) >> 29u) : 0u)) : 0u;
                    _14093 = _14074 ? (4294967295u + (_14074 ? uint(int(_14082) >> int(3u)) : 0u)) : 0u;
                    _14094 = _14074 ? (7u + (_14074 ? (_14076 - (_14074 ? (4294967288u & _14082) : _14069)) : _14015)) : _14073;
                }
                uint _14107 = ((7u < _14054) ? _14056 : 0u) + uint(int(_13994 + (uint(int(_13994) >> int(31u)) >> 29u)) >> int(3u));
                uint _14108 = _14093 + uint(int(_13995 + (uint(int(_13995) >> int(31u)) >> 29u)) >> int(3u));
                uint _14112 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_116 + 320u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_14107, _14108), 0u)).x);
                uint _14224;
                uint _14225;
                if (4294967295u != _14112)
                {
                    float _14127 = 1.0f / 255.0f;
                    float _14128 = float(_14112);
                    float _14129 = _14128 * _14127;
                    uint _15970;
                    uint _15971;
                    if (255u < _14112)
                    {
                        uint _14142 = 4294967040u + _14112;
                        uint4 _14166 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_126 >> 2u) * 4 + 0))), 5u));
                        uint _14167 = _14166.x;
                        float _14170 = 1.0f / float(_14167);
                        float _14171 = 4294966784.0f * _14170;
                        uint _14175 = WaveReadLaneFirst(uint((_14170 == 0.0f) ? 0.0f : _14171));
                        uint _14187 = uint((uint64_t(_14142) * uint64_t(_14175 + uint((uint64_t(_14175) * uint64_t((-_14167) * _14175)) >> 32ull))) >> 32ull);
                        uint _14190 = _14142 - (_14187 * _14167);
                        bool _14191 = _14167 <= _14190;
                        uint _14192 = _14191 ? (1u + _14187) : _14187;
                        uint _14197 = (_14167 <= (_14191 ? (_14190 - _14167) : _14190)) ? (1u + _14192) : _14192;
                        uint _14207 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_116 + 224u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2((((_14012 ^ 4u) + 4u) * (_14142 - (_14197 * _14167))) + (7u & _14054), (_14197 << 3u) + _14094), 0u)).x);
                        float _14212 = float((_14207 >> 2u) & 255u);
                        float _14213 = 0.01587301678955554962158203125f * _14212;
                        float _14216 = (_14212 == 0.0f) ? 0.0f : _14213;
                        float _14220 = _14216 * _14216;
                        _15970 = asuint(float((_14207 & 3u) & 255u));
                        _15971 = asuint((_14216 == 0.0f) ? 0.0f : _14220);
                    }
                    else
                    {
                        _15970 = asuint(float(asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_116 + 352u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_14107, _14108), 0u)).x)));
                        _15971 = asuint(((_14128 == 0.0f) || (_14127 == 0.0f)) ? 0.0f : _14129);
                    }
                    _14224 = _15970;
                    _14225 = _15971;
                }
                else
                {
                    _14224 = 0u;
                    _14225 = _13538;
                }
                bool _14228 = 0u != _702;
                uint _14231 = _14228 ? 4294967295u : 0u;
                float _14234 = 0.5f + float(int(uint(int(_13921)) + _14052));
                float _14235 = 0.5f + float(int(uint(int(_13923)) + _14053));
                float _14236 = _13866 * _14234;
                float _14239 = (_13906 || (_14234 == 0.0f)) ? 0.0f : _14236;
                float _14240 = _13870 * _14235;
                float _14243 = (_13911 || (_14235 == 0.0f)) ? 0.0f : _14240;
                float _14244 = mad(_14239, 2.0f, -1.0f);
                bool _14248 = abs(_14244) < 1.0f;
                bool _14250 = abs(mad(_14243, 2.0f, -1.0f)) < 1.0f;
                uint _14486;
                uint _14487;
                uint _14488;
                uint _14489;
                if (_14248 ? (!_14250) : true)
                {
                    _14486 = _14231;
                    _14487 = 0u;
                    _14488 = _13538;
                    _14489 = 1065353216u;
                }
                else
                {
                    float _14265 = _667 + _667;
                    float _14266 = _663 + _663;
                    float _14267 = 1.0f / _13862;
                    float _14268 = _13846 + _13846;
                    float _14270 = mad(_14265, _13866, -1.0f);
                    float _14271 = (-0.0f) - _14266;
                    float _14272 = mad(_14271, _13870, 1.0f);
                    float _14273 = asfloat(_14224);
                    float _14275 = abs(_13931);
                    float _14276 = _14275 * _14268;
                    float _14280 = ((_14275 == 0.0f) || (_14268 == 0.0f)) ? 0.0f : _14276;
                    float _14281 = _14280 * _14267;
                    float _14285 = ((_14280 == 0.0f) || (_14267 == 0.0f)) ? 0.0f : _14281;
                    uint _14296 = min(asuint(asfloat(_54.Load<uint>((_497 >> 2u) * 4 + 0))), 999999u);
                    uint _14349 = asuint(asfloat(_54.Load<uint>((min((((_119 + 5824u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                    uint4 _14353 = asuint(table_cbv(_14349, 0u));
                    uint4 _14359 = asuint(table_cbv(_14349, 1u));
                    uint4 _14365 = asuint(table_cbv(_14349, 2u));
                    uint4 _14371 = asuint(table_cbv(_14349, 3u));
                    float _14375 = 1.0f - mad(_13870, _14235, _14243);
                    float _14386 = mad(asfloat(_14353.x), _14244, mad(asfloat(_14353.y), _14375, asfloat(_14353.z)));
                    float _14388 = mad(asfloat(_14359.x), _14244, mad(asfloat(_14359.y), _14375, asfloat(_14359.z)));
                    float _14390 = mad(asfloat(_14365.x), _14244, mad(asfloat(_14365.y), _14375, asfloat(_14365.z)));
                    float _14391 = abs(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_116 + 256u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).SampleLevel(_75, float2(_14239, _14243), 0.0f).x);
                    float _14392 = _14386 * _14391;
                    bool _14394 = _14391 == 0.0f;
                    float _14397 = _14388 * _14391;
                    float _14401 = _14390 * _14391;
                    float _14405 = (-0.0f) - (((_14386 == 0.0f) || _14394) ? 0.0f : _14392);
                    float _14407 = (-0.0f) - (((_14388 == 0.0f) || _14394) ? 0.0f : _14397);
                    float _14409 = (-0.0f) - (((_14390 == 0.0f) || _14394) ? 0.0f : _14401);
                    float _14412 = asfloat(_14371.x) + mad(mad(asfloat(heap_srv_raw(_14296).Load<uint>(shifted(_14296, (_555 >> 2u) * 4 + 0))), _14270, mad(_14272, asfloat(heap_srv_raw(_14296).Load<uint>(shifted(_14296, (_561 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_14296).Load<uint>(shifted(_14296, (_567 >> 2u) * 4 + 0))))), _14275, _14405);
                    float _14414 = asfloat(_14371.y) + mad(mad(asfloat(heap_srv_raw(_14296).Load<uint>(shifted(_14296, (_573 >> 2u) * 4 + 0))), _14270, mad(_14272, asfloat(heap_srv_raw(_14296).Load<uint>(shifted(_14296, (_579 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_14296).Load<uint>(shifted(_14296, (_584 >> 2u) * 4 + 0))))), _14275, _14407);
                    float _14416 = asfloat(_14371.z) + mad(mad(asfloat(heap_srv_raw(_14296).Load<uint>(shifted(_14296, (_511 >> 2u) * 4 + 0))), _14270, mad(_14272, asfloat(heap_srv_raw(_14296).Load<uint>(shifted(_14296, (_517 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_14296).Load<uint>(shifted(_14296, (_523 >> 2u) * 4 + 0))))), _14275, _14409);
                    float _14417 = _14414 * _13917;
                    bool _14418 = _14414 == 0.0f;
                    float _14422 = _14414 * _14414;
                    float _14426 = mad(_14416, (_13901 || (_13814 == 0.0f)) ? 0.0f : _13924, mad(_14412, (_13901 || (_13812 == 0.0f)) ? 0.0f : _13900, (_14418 || (_13917 == 0.0f)) ? 0.0f : _14417));
                    float _14428 = (-0.0f) - _14426;
                    float _14436 = asfloat((_14248 && (_14250 && (0.0f > _13931))) ? 1086324736u : 1108344832u);
                    float _14437 = _14285 * _14436;
                    float _14441 = ((_14285 == 0.0f) || (_14436 == 0.0f)) ? 0.0f : _14437;
                    bool _14443 = sqrt(mad(_14428, _14426, mad(_14416, _14416, mad(_14412, _14412, _14418 ? 0.0f : _14422)))) < _14441;
                    uint _14446 = uint(_14248 && (_14250 && _14443));
                    uint _14450 = (_14248 && (_14250 && ((0.0f == _14273) && _14443))) ? 0u : _14446;
                    bool _14451 = 0u == _14450;
                    bool _14453 = _14248 && (_14250 && _14451);
                    bool _14457 = _14228 ? false : (!_14451);
                    float _14458 = 1.0f + _14273;
                    uint _14460 = _14457 ? asuint(_14458) : _14446;
                    float _14462 = asfloat(_14225);
                    float _14463 = asfloat(_13538) - _14462;
                    uint _14469 = 1077936128u | _14460;
                    uint _14476 = _14457 ? asuint(((_14469 & 2147483647u) == 0u) ? asfloat(_14469) : min(3.0f, asfloat(_14460))) : (_14453 ? 1065353216u : _14224);
                    float _14478 = 1.0f / asfloat(_14476);
                    _14486 = _14457 ? 0u : _14231;
                    _14487 = _14450;
                    _14488 = _14457 ? asuint(mad(asfloat(_14457 ? asuint(_14478) : _14446), asfloat(_14457 ? asuint(_14463) : asuint(_14441)), _14462)) : (_14453 ? _13538 : _14225);
                    _14489 = _14476;
                }
                _14494 = _14486;
                _14495 = _14488;
                _14496 = _14489;
                _14497 = ((0u == _14487) && (4294967295u == _14486)) ? 4294967295u : 0u;
            }
            bool _14498 = 4294967295u == _14497;
            float _14502 = abs(_13931);
            float _14503 = 1.0f / _14502;
            float _14506 = abs(_958);
            float _14507 = (-0.0f) - _14506;
            uint _14607;
            uint _14608;
            if (0u != (_14498 ? ((_14498 && (0.0199999995529651641845703125f <= abs(asfloat(_14498 ? asuint(mad(_14507, asfloat(_14498 ? asuint(_14503) : _14494), 1.0f)) : _14494)))) ? uint(_14498) : 0u) : 0u))
            {
                float _14521 = 1.0f / abs(asfloat(_13755));
                float _14522 = asfloat(_13744);
                float _14523 = 0.25f * _14522;
                bool _14524 = _14522 == 0.0f;
                float _14526 = 1.0f / _14506;
                float _14527 = asfloat(_13538);
                float _14531 = 1.0f / abs(asfloat(_13756));
                float _14532 = (-0.0f) - _14502;
                float _14534 = asfloat(_13754);
                float _14538 = 1.0f / abs(asfloat(_13757));
                bool _14541 = 0.02500000037252902984619140625f > abs(mad(_14532, _14521, 1.0f));
                float _14543 = asfloat(_13748);
                bool _14548 = 0.02500000037252902984619140625f > abs(mad(_14532, _14526, 1.0f));
                bool _14552 = 0.02500000037252902984619140625f > abs(mad(_14532, _14531, 1.0f));
                bool _14555 = 0.02500000037252902984619140625f > abs(mad(_14532, _14538, 1.0f));
                uint _15968;
                uint _15969;
                if (_14541 ? false : (_14548 ? false : (_14552 ? false : (!_14555))))
                {
                    _15968 = 0u;
                    _15969 = asuint(mad(0.25f, _14543, mad(0.25f, _14534, mad(0.25f, _14527, _14524 ? 0.0f : _14523))));
                }
                else
                {
                    float _14562 = asfloat(_14548 ? 1065353216u : 0u);
                    float _14563 = asfloat(_14541 ? 1065353216u : 0u);
                    float _14564 = _14562 + _14563;
                    float _14565 = asfloat(_14552 ? 1065353216u : 0u);
                    float _14566 = asfloat(_14555 ? 1065353216u : 0u);
                    float _14567 = _14565 + _14566;
                    float _14568 = _14564 + _14567;
                    float _14569 = 1.0f / _14568;
                    float _14570 = _14569 * _14563;
                    bool _14571 = _14569 == 0.0f;
                    float _14574 = (_14571 || (_14563 == 0.0f)) ? 0.0f : _14570;
                    float _14575 = _14569 * _14562;
                    float _14578 = (_14571 || (_14562 == 0.0f)) ? 0.0f : _14575;
                    float _14579 = _14569 * _14566;
                    float _14582 = (_14571 || (_14566 == 0.0f)) ? 0.0f : _14579;
                    float _14583 = _14569 * _14565;
                    float _14586 = (_14571 || (_14565 == 0.0f)) ? 0.0f : _14583;
                    float _14587 = asfloat(_13758);
                    float _14588 = _14587 * _14574;
                    bool _14590 = _14574 == 0.0f;
                    float _14593 = _14522 * _14574;
                    _15968 = uint(mad(asfloat(_13781), _14586, mad(asfloat(_13759), _14582, mad(asfloat(_13733), _14578, ((_14587 == 0.0f) || _14590) ? 0.0f : _14588))));
                    _15969 = asuint(mad(_14543, _14586, mad(_14534, _14582, mad(_14527, _14578, (_14524 || _14590) ? 0.0f : _14593))));
                }
                _14607 = _15968;
                _14608 = _15969;
            }
            else
            {
                _14607 = uint(asfloat(_14496));
                _14608 = _14495;
            }
            _14767 = _14607;
            _14768 = (6.103515625e-05f <= asfloat(_14608)) ? _14608 : 0u;
        }
        float _14769 = asfloat(_14768);
        float _14770 = 255.0f * _14769;
        uint _14790 = uint(0.5f + _14770);
        float _14822 = 1.0f / _13642;
        float _14827 = _13625 * _14822;
        float distanceRatio = (asfloat((((-1000.0f) < _13599) || ((-1000.0f) > _13599)) ? asuint(((_13625 == 0.0f) || (_14822 == 0.0f)) ? 0.0f : _14827) : 1176256512u));
        ShadowTileStats tile = shadow_tile_stats(_150 >> 5u, _14790, _14767, _14769, distanceRatio);
        bool _14804 = tile.visibilityRange.x == tile.visibilityRange.y;
        bool _14818 = tile.classRange.x == tile.classRange.y;
        uint _14819 = tile.classRange.x;
        float _14820 = tile.moments.x;
        float _14821 = tile.moments.y;
        float _14836 = tile.nearest;
        uint _14842 = ((10000.0f < _14836) || (10000.0f > _14836)) ? asuint(_14836) : 0u;
        float _14843 = asfloat(_14842);
        bool _14858 = !_14804 && (4.0f < float(uint(_14843)));
        float _14873 = 1.0f / float((_14819 > 1u) ? _14819 : 1u);
        float _14874 = asfloat(_13684 ? asuint((((1069547520u | _14842) & 2147483647u) == 0u) ? asfloat(1069547520u & _14842) : max(1.5f, _14843)) : _14842);
        float _14875 = _14873 * _14874;
        uint _14881 = _14804 ? 0u : asuint(((_14873 == 0.0f) || (_14874 == 0.0f)) ? 0.0f : _14875);
        float _14882 = asfloat(_14881);
        float _14883 = min(_14882, 0.0f);
        uint _14893 = WaveReadLaneFirst(uint(((_14881 & 2147483647u) > 2139095040u) ? min(_14883, 64.0f) : max(_14883, min(max(_14882, 0.0f), 64.0f))));
        if (0u == ((_115 << 3u) + _110))
        {
            heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((min((((_116 + 512u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u))[uint2(_274, _275)] = asfloat(_14893).xxxx;
            uint tileFlags = (_315 & 16u) | (_13684 ? 2u : 0u);
            uint _14910 = min((((_116 + 384u) >> 5u) << 2u), 2147483584u);
            float _14911 = 0.015625f * _14820;
            float _14914 = (_14820 == 0.0f) ? 0.0f : _14911;
            float _14915 = _14914 * _14914;
            float _14918 = (-0.0f) - ((_14914 == 0.0f) ? 0.0f : _14915);
            uint _14933;
            if (_14818)
            {
                _14933 = asuint(heap_rwbuf_float(min(asuint(asfloat(_54.Load<uint>((_14910 >> 2u) * 4 + 0))), 999999u))[min(3u, 134217727u)].xxxx.x);
            }
            else
            {
                _14933 = 0u;
            }
            uint _14941;
            uint _14942;
            uint _14943;
            uint _14944;
            if (_14858)
            {
                _14941 = (_217 << 16u) | _221;
                _14942 = _14893 << 24u;
                _14943 = (_275 << 14u) & 16760832u;
                _14944 = _274 & 16383u;
            }
            else
            {
                _14941 = 0u;
                _14942 = 0u;
                _14943 = 0u;
                _14944 = 0u;
            }
            bool _14946 = mad(0.015625f, _14821, _14918) <= asfloat(_14933);
            uint _14947 = WaveReadLaneFirst(_14942);
            uint _14948 = WaveReadLaneFirst(_14943);
            uint _14949 = WaveReadLaneFirst(_14944);
            uint _15104;
            if (_14804 ? (_14818 || _14946) : _14946)
            {
                _15104 = 4294967295u;
            }
            else
            {
                uint _14955 = _13676 ? 4294967295u : ((1u << (_150 & 31u)) - 1u);
                uint4 _14957 = WaveActiveBallot(true);
                uint _14958 = _14957.x;
                uint _14959 = _13676 ? 0u : _14958;
                uint _14960 = _13676 ? _14958 : 0u;
                uint _14962 = firstbitlow(_14960);
                uint _14970 = (_150 < 32u) ? 0u : (_150 - 32u);
                uint _14975 = (_14970 >= 32u) ? 4294967295u : ((1u << (_14970 & 31u)) - 1u);
                uint _14977 = countbits(_14975) + countbits(_14955);
                uint _14993;
                if (((_14959 != 0u) ? firstbitlow(_14959) : ((_14960 == 0u) ? _14962 : (_14962 + 32u))) == _14977)
                {
                    uint _14992;
                    heap_uav_raw(min(asuint(asfloat(_54.Load<uint>((_14910 >> 2u) * 4 + 0))), 999999u)).InterlockedAdd(shifted(min(asuint(asfloat(_54.Load<uint>((_14910 >> 2u) * 4 + 0))), 999999u), (min(0u, 2147483584u) >> 2u) * 4 + 0), countbits(_14959) + countbits(_14960), _14992);
                    _14993 = _14992;
                }
                else
                {
                    _14993 = 0u;
                }
                uint4 _14994 = WaveActiveBallot(true);
                uint _14995 = _14994.x;
                uint _14996 = _13676 ? 0u : _14995;
                uint _14997 = _13676 ? _14995 : 0u;
                uint _15001 = firstbitlow(_14997);
                uint _15008 = WaveReadLaneAt(_14993, ((_14996 != 0u) ? firstbitlow(_14996) : ((_14997 == 0u) ? _15001 : (_15001 + 32u))) & 31u);
                uint _15012 = _15008 + (countbits(_14997 & _14975) + countbits(_14996 & _14955));
                uint _15965;
                if (_823 > _15012)
                {
                    uint _15024;
                    heap_uav_raw(min(asuint(asfloat(_54.Load<uint>((_14910 >> 2u) * 4 + 0))), 999999u)).InterlockedMax(shifted(min(asuint(asfloat(_54.Load<uint>((_14910 >> 2u) * 4 + 0))), 999999u), (min(4u, 2147483584u) >> 2u) * 4 + 0), _15012, _15024);
                    if (!(((1u & (_315 >> 4u)) == 1u) ? ((_13703 != 0u) ? (!_14858) : true) : true))
                    {
                        uint4 _15028 = WaveActiveBallot(true);
                        uint _15029 = _15028.x;
                        uint _15030 = _13676 ? 0u : _15029;
                        uint _15031 = _13676 ? _15029 : 0u;
                        uint _15033 = firstbitlow(_15031);
                        uint _15053;
                        if (((_15030 != 0u) ? firstbitlow(_15030) : ((_15031 == 0u) ? _15033 : (_15033 + 32u))) == _14977)
                        {
                            uint _15052;
                            heap_uav_raw(min(asuint(asfloat(_54.Load<uint>((_14910 >> 2u) * 4 + 0))), 999999u)).InterlockedAdd(shifted(min(asuint(asfloat(_54.Load<uint>((_14910 >> 2u) * 4 + 0))), 999999u), (_555 >> 2u) * 4 + 0), countbits(_15030) + countbits(_15031), _15052);
                            _15053 = _15052;
                        }
                        else
                        {
                            _15053 = 0u;
                        }
                        uint4 _15054 = WaveActiveBallot(true);
                        uint _15055 = _15054.x;
                        uint _15067 = min(asuint(asfloat(_54.Load<uint>((min((((_116 + 448u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
                        uint _15094 = min(((WaveReadLaneFirst(_15053) + (countbits((_13676 ? _15055 : 0u) & _14975) + countbits((_13676 ? 0u : _15055) & _14955))) * 12u), 2147483584u) >> 2u;
                        heap_uav_raw(_15067).Store<uint>(shifted(_15067, _15094 * 4 + 0), (_14948 | _14949) | _14947);
                        heap_uav_raw(_15067).Store<uint>(shifted(_15067, (_15094 + 1u) * 4 + 0), _14941);
                        heap_uav_raw(_15067).Store<uint>(shifted(_15067, (_15094 + 2u) * 4 + 0), 0u);
                        tileFlags |= 1u;
                    }
                    _15965 = _15012;
                }
                else
                {
                    _15965 = 4294967295u;
                }
                _15104 = _15965;
            }
            bool _15143 = 4294967295u != _15104;
            uint _15144 = 256u + _15104;
            uint _15146 = _15143 ? _15144 : _14790;
            heap_rwtex2d_float(_13697)[uint2(_274, _275)] = asfloat(tileFlags);
            _79[1024u] = _15146;
            heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((min((((_116 + 640u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u))[uint2(_274, _275)] = asfloat(_15146).xxxx;
            heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((min((((_116 + 544u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u))[uint2(_274, _275)] = asfloat(_15143 ? _15144 : _14767).xxxx;
            heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((min((((_116 + 480u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u))[uint2(_274, _275)] = asfloat(_235).xxxx;
        }
        GroupMemoryBarrierWithGroupSync();
        float _15157 = float(_14790);
        float _15158 = float(_14767);
        GroupMemoryBarrierWithGroupSync();
        float _15161 = 0.0039215688593685626983642578125f * _15157;
        float _15164 = 0.5f + _15158;
        uint _15166 = uint(_15164);
        uint _15168 = 4294967040u + _79[1024u];
        if (!((256u > _79[1024u]) || (_823 <= _15168)))
        {
            uint4 _15198 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_126 >> 2u) * 4 + 0))), 5u));
            uint _15199 = _15198.x;
            float _15206 = 1.0f / float(_15199);
            float _15207 = 4294966784.0f * _15206;
            uint _15211 = WaveReadLaneFirst(uint((_15206 == 0.0f) ? 0.0f : _15207));
            uint _15223 = uint((uint64_t(_15168) * uint64_t(_15211 + uint((uint64_t(_15211) * uint64_t((-_15199) * _15211)) >> 32ull))) >> 32ull);
            uint _15226 = _15168 - (_15223 * _15199);
            bool _15227 = _15199 <= _15226;
            uint _15231 = WaveReadLaneFirst(_15227 ? (1u + _15223) : _15223);
            uint _15235 = (_15199 <= WaveReadLaneFirst(_15227 ? (_15226 - _15199) : _15226)) ? (_15231 + 1u) : _15231;
            uint _15252 = (_15235 << 3u) + _200;
            uint _15254 = (((4u & (~(_141 << 2u))) + 4u) * (_15168 - (_15235 * _15199))) + _197;
            float _15255 = asfloat((uint(mad(63.0f, sqrt((_15157 == 0.0f) ? 0.0f : _15161), 0.5f)) << 2u) | ((3u < _15166) ? 3u : _15166));
            heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((min((((_116 + 576u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u))[uint2(_15254, _15252)] = _15255.xxxx;
            heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((min((((_116 + 608u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u))[uint2(_15254, _15252)] = _15255.xxxx;
        }
    }
}

[WaveSize(32)] // the translation's wave size
[numthreads(64, 1, 1)]
void main(SPIRV_Cross_Input stage_input)
{
    gl_WorkGroupID = stage_input.gl_WorkGroupID;
    comp_main();
}
