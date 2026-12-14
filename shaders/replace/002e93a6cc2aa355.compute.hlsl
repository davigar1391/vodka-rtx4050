// 002e93a6cc2aa355 (CS_TraceShadowRays_Half): the program with its two walks of the light's structure replaced by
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
// - after X, the walk's pass count (which X counts as a hit when > 0xFFFE) is the candidate loop's count,
//   which stops at the walk's cap (the include's stop);
// - code that only fed what is gone is removed.
// Departures from the console code: the include's (the t range, the stop counting candidates where the
//   walk counts node visits, each lane's own instance
//   fields, owner match and stride) and a heap slot past
// the title's area, which is not traced.
// The walk's scratch registers that reach code after X keep their root-skip values (at the walk).
// Departure from the console code (issue #2806): the shadow-mask atlas byte is the layer's layout,
// round(63 sqrt(v)) << 2 | min(class, 3), where the console's is min(class, 3) << 6 | round(63 sqrt(v)), in every
// store and read of it here; the tiled lighting reads the byte as a plain visibility (byte / 255), which the
// console's layout breaks into blocks. The other replacements of the same atlas and its two translated writers
// (e6ac855a4cddb16d and eb9a057a81d18c42, crates/larp-shader/src/emit/by_hash/code.rs) take the same layout.
static uint _4179;
static bool _18858;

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
static uint gl_LocalInvocationIndex;
struct SPIRV_Cross_Input
{
    uint3 gl_WorkGroupID : SV_GroupID;
    uint gl_LocalInvocationIndex : SV_GroupIndex;
};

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

void comp_main()
{
    uint4 _92 = asuint(_71_m0[1u]);
    uint _97 = WaveReadLaneFirst(gl_LocalInvocationIndex);
    uint _102 = (_97 & 4294967264u) + WaveGetLaneIndex();
    uint _103 = _102 % 4u;
    uint _106 = (_102 / 4u) % 8u;
    uint _108 = _92.y;
    uint _112 = _92.x;
    uint _119 = min((((_112 + 5696u) >> 5u) << 2u), 2147483584u);
    uint4 _133 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_119 >> 2u) * 4 + 0))), 8u));
    uint _134 = _133.z;
    uint _135 = 1u & _134;
    if (!(_135 == 1u))
    {
        uint _155 = min(asuint(asfloat(_54.Load<uint>((min((((_108 + 448u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
        uint _160 = min((((_112 + 768u) >> 5u) << 2u), 2147483584u);
        uint _165 = min((((_112 + 864u) >> 5u) << 2u), 2147483584u);
        uint _171 = min(asuint(asfloat(_54.Load<uint>((_165 >> 2u) * 4 + 0))), 999999u);
        uint _176 = min((((_108 + 672u) >> 5u) << 2u), 2147483584u);
        uint _186 = _103 >> 1u;
        uint _196 = (_106 & 4294967294u) | (_186 & 1u);
        uint _203 = heap_uav_raw(_155).Load<uint>(shifted(_155, (min(((gl_WorkGroupID.x + _92.w) * 4u), 2147483584u) >> 2u) * 4 + 0));
        uint _206 = WaveReadLaneFirst(asuint(asfloat(_203)));
        uint _209 = (_206 >> 22u) & 511u;
        uint _213 = (_206 >> 11u) & 2047u;
        uint _215 = _209 << 9u;
        uint _217 = _206 & 2047u;
        uint _238 = min(asuint(asfloat(_54.Load<uint>((min((((_108 + 64u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
        uint _240 = asuint(asfloat(heap_srv_raw(_171).Load<uint>(shifted(_171, (min((_215 | 84u), 2147483584u) >> 2u) * 4 + 0)))) & 511u;
        uint _241 = _240 << 3u;
        uint _246 = min((((_108 + 192u) >> 5u) << 2u), 2147483584u);
        uint _252 = asuint(asfloat(heap_srv_raw(_238).Load<uint>(shifted(_238, (min(_241, 2147483584u) >> 2u) * 4 + 0))));
        uint _259 = asuint(asfloat(heap_srv_raw(_238).Load<uint>(shifted(_238, (min((_241 + 4u), 2147483584u) >> 2u) * 4 + 0))));
        uint _270 = uint(int(_252 + (uint(int(_252) >> int(31u)) >> 29u)) >> int(3u)) + _217;
        uint _271 = uint(int(_259 + (uint(int(_259) >> int(31u)) >> 29u)) >> int(3u)) + _213;
        float _288 = asfloat(heap_srv_raw(_171).Load<uint>(shifted(_171, (min(_215, 2147483584u) >> 2u) * 4 + 0)));
        float _294 = asfloat(heap_srv_raw(_171).Load<uint>(shifted(_171, (min((_215 + 4u), 2147483584u) >> 2u) * 4 + 0)));
        float _300 = asfloat(heap_srv_raw(_171).Load<uint>(shifted(_171, (min((_215 + 8u), 2147483584u) >> 2u) * 4 + 0)));
        float4 _301 = heap_rwtex2d_float(min(asuint(asfloat(_54.Load<uint>((_176 >> 2u) * 4 + 0))), 999999u))[uint2(_270, _271)].xxxx;
        uint _306 = WaveReadLaneFirst(asuint(_301.x));
        uint _312 = WaveReadLaneFirst(uint(asfloat(asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_119 >> 2u) * 4 + 0))), 12u)).y)));
        uint _314 = (((_106 << 1u) & 2u) | (1u & _103)) + (2147483646u & _186);
        uint _316 = ((_306 & 2u) == 0u) ? _312 : 0u;
        heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((_176 >> 2u) * 4 + 0))), 999999u))[uint2(_270, _271)] = 0.0f.xxxx;
        uint _333 = min((((_112 + 4384u) >> 5u) << 2u), 2147483584u);
        uint _343 = 63u & _196;
        uint _347 = _314 << 1u;
        uint _351 = _217 << 3u;
        uint _353 = (_213 << 3u) + _196;
        uint _354 = _351 + _347;
        float _355 = float(_353);
        float _374 = 0.61803400516510009765625f * float((_316 & 63u) & 255u);
        float _376 = _374 + heap_tex2darray(min(asuint(asfloat(_54.Load<uint>((_333 >> 2u) * 4 + 0))), 999999u)).Load(int4(uint3(63u & _314, _343, 0u), 0u)).x;
        float _377 = frac(_376);
        float _380 = (_377 >= 1.0f) ? 0.999999940395355224609375f : _377;
        float _382 = _380 + _380;
        uint _383 = uint(_382);
        uint _384 = _354 + _383;
        float4 _385 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_112 + 4672u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_384, _353), 0u));
        uint _420 = min((((_112 + 3968u) >> 5u) << 2u), 2147483584u);
        uint _436 = min((((_112 + 1728u) >> 5u) << 2u), 2147483584u);
        float4 _471 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_112 + 4000u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_384, _353), 0u));
        float _473 = _471.x;
        uint _474 = asuint(_473);
        float4 _481 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_112 + 5056u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_384, _353), 0u));
        float _483 = _481.x;
        float _485 = _481.y;
        float _487 = _481.z;
        uint _488 = asuint(_487);
        float _489 = _481.w;
        uint _490 = asuint(_489);
        float4 _491 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_112 + 3008u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_384, _353), 0u));
        float _493 = _491.y;
        float _494 = _491.z;
        float _495 = _491.w;
        uint _496 = asuint(_495);
        uint _500 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_436 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_384, _353), 0u)).y);
        uint _506 = min(asuint(asfloat(_54.Load<uint>((_246 >> 2u) * 4 + 0))), 999999u);
        uint _508 = min(40u, 2147483584u);
        float _513 = asfloat(heap_srv_raw(_506).Load<uint>(shifted(_506, (_508 >> 2u) * 4 + 0)));
        uint _514 = min(44u, 2147483584u);
        float _519 = asfloat(heap_srv_raw(_506).Load<uint>(shifted(_506, (_514 >> 2u) * 4 + 0)));
        uint _520 = min(48u, 2147483584u);
        float _525 = asfloat(heap_srv_raw(_506).Load<uint>(shifted(_506, (_520 >> 2u) * 4 + 0)));
        uint _526 = min(68u, 2147483584u);
        float _531 = asfloat(heap_srv_raw(_506).Load<uint>(shifted(_506, (_526 >> 2u) * 4 + 0)));
        uint _532 = min(72u, 2147483584u);
        float _537 = asfloat(heap_srv_raw(_506).Load<uint>(shifted(_506, (_532 >> 2u) * 4 + 0)));
        uint _538 = min(76u, 2147483584u);
        float _543 = asfloat(heap_srv_raw(_506).Load<uint>(shifted(_506, (_538 >> 2u) * 4 + 0)));
        uint _544 = min(80u, 2147483584u);
        float _549 = asfloat(heap_srv_raw(_506).Load<uint>(shifted(_506, (_544 >> 2u) * 4 + 0)));
        uint _555 = min(asuint(asfloat(_54.Load<uint>((_160 >> 2u) * 4 + 0))), 999999u);
        uint _563 = min(8u, 2147483584u);
        float _567 = asfloat(heap_srv_raw(_506).Load<uint>(shifted(_506, (_563 >> 2u) * 4 + 0)));
        uint _568 = min(12u, 2147483584u);
        uint _573 = min(16u, 2147483584u);
        float _578 = asfloat(heap_srv_raw(_506).Load<uint>(shifted(_506, (_573 >> 2u) * 4 + 0)));
        uint _579 = min(20u, 2147483584u);
        float _584 = asfloat(heap_srv_raw(_506).Load<uint>(shifted(_506, (_579 >> 2u) * 4 + 0)));
        uint _585 = min(24u, 2147483584u);
        float _590 = asfloat(heap_srv_raw(_506).Load<uint>(shifted(_506, (_585 >> 2u) * 4 + 0)));
        uint _591 = min(28u, 2147483584u);
        float _596 = asfloat(heap_srv_raw(_506).Load<uint>(shifted(_506, (_591 >> 2u) * 4 + 0)));
        uint _597 = min(32u, 2147483584u);
        float _602 = asfloat(heap_srv_raw(_506).Load<uint>(shifted(_506, (_597 >> 2u) * 4 + 0)));
        uint _603 = min(36u, 2147483584u);
        float _608 = asfloat(heap_srv_raw(_506).Load<uint>(shifted(_506, (_603 >> 2u) * 4 + 0)));
        float _609 = 255.0f * _385.y;
        float _611 = 255.0f * _385.z;
        float _612 = 255.0f * _385.w;
        uint _616 = (uint(_611) << 8u) | uint(_609);
        float _622 = 255.0f * heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_112 + 2336u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_384, _353), 0u)).w;
        float _626 = _473 * 2.0f;
        float _628 = _626 + (-1.0f);
        uint _630 = uint(_622);
        float _632 = 0.00024420025874860584735870361328125f * float(4095u & _616);
        float _634 = 255.0f * _471.w;
        float _636 = _628 * abs(_628);
        float _639 = 0.00024420025874860584735870361328125f * float((((uint(_612) << 16u) | _616) >> 12u) & 4095u);
        float _640 = _632 * 2.0f;
        float _641 = _640 + (-1.0f);
        float _645 = _639 * 2.0f;
        float _646 = _645 + (-1.0f);
        float _648 = 1.0f - abs(_641);
        float _651 = _648 - abs(_646);
        float _652 = (-0.0f) - _651;
        float _659 = clamp(((asuint(_652) & 2147483647u) == 0u) ? _652 : max(_652, _652), 0.0f, 1.0f);
        float _660 = (-0.0f) - _659;
        float _663 = _646 + ((0.0f <= _646) ? _660 : _659);
        float _665 = float(_384);
        float _667 = 0.5f + _355;
        float _669 = asfloat(heap_srv_raw(_555).Load<uint>(shifted(_555, (min(308u, 2147483584u) >> 2u) * 4 + 0))) * 0.5f;
        float _671 = _663 * _663;
        float _672 = _641 + ((0.0f <= _641) ? _660 : _659);
        float _674 = 0.5f + _665;
        float _675 = _549 * _667;
        float _676 = 5.75904178619384765625f * _669;
        float _679 = _672 * _672;
        float _680 = _679 + _671;
        float _681 = _543 * _674;
        float _682 = _675 * (-2.0f);
        float _684 = _682 + 1.0f;
        float _685 = _651 * _651;
        float _686 = _685 + _680;
        float _687 = _519 * _684;
        float _688 = _602 * _684;
        float _689 = _584 * _684;
        float _690 = _681 * 2.0f;
        float _691 = _690 + (-1.0f);
        float _692 = 255.0f * _471.z;
        float _693 = rsqrt(_686);
        float _695 = _578 * _691;
        float _696 = _695 + _689;
        float _698 = _596 * _691;
        float _699 = _698 + _688;
        float _700 = _513 * _691;
        float _701 = _700 + _687;
        uint _702 = 31u & _630;
        uint _704 = (uint(_634) << 8u) | uint(_692);
        float _705 = _608 + _699;
        float _706 = _525 + _701;
        float _707 = _590 + _696;
        float _708 = _636 * _676;
        uint _709 = asuint(_708);
        float _710 = _651 * _693;
        uint _711 = asuint(_710);
        float _712 = _663 * _693;
        uint _713 = asuint(_712);
        float _714 = _672 * _693;
        uint _715 = asuint(_714);
        uint _773;
        if (0u != _702)
        {
            uint _19556;
            if (1u != _702)
            {
                uint _19555;
                if (2u != _702)
                {
                    uint _19554;
                    if (3u != _702)
                    {
                        uint _19553;
                        if (4u != _702)
                        {
                            uint _19552;
                            if (5u != _702)
                            {
                                uint _19551;
                                if (6u != _702)
                                {
                                    uint _19550;
                                    if (7u != _702)
                                    {
                                        uint _19549;
                                        if (8u != _702)
                                        {
                                            uint _19548;
                                            if (9u != _702)
                                            {
                                                uint _19547;
                                                if (10u != _702)
                                                {
                                                    uint _19546;
                                                    if (11u != _702)
                                                    {
                                                        uint _19545;
                                                        if (12u != _702)
                                                        {
                                                            uint _19544;
                                                            if (28u != _702)
                                                            {
                                                                uint _19543;
                                                                if (29u != _702)
                                                                {
                                                                    uint _19542;
                                                                    if (13u != _702)
                                                                    {
                                                                        uint _19541;
                                                                        if (14u != _702)
                                                                        {
                                                                            uint _19540;
                                                                            if (15u != _702)
                                                                            {
                                                                                uint _19539;
                                                                                if (16u != _702)
                                                                                {
                                                                                    uint _19538;
                                                                                    if (17u != _702)
                                                                                    {
                                                                                        uint _19537;
                                                                                        if (18u != _702)
                                                                                        {
                                                                                            uint _19536;
                                                                                            if (19u != _702)
                                                                                            {
                                                                                                uint _19535;
                                                                                                if (20u != _702)
                                                                                                {
                                                                                                    uint _19534;
                                                                                                    if (21u != _702)
                                                                                                    {
                                                                                                        uint _19533;
                                                                                                        if (22u != _702)
                                                                                                        {
                                                                                                            uint _19532;
                                                                                                            if (23u != _702)
                                                                                                            {
                                                                                                                bool _752 = 24u != _702;
                                                                                                                bool _756 = 25u != _702;
                                                                                                                bool _760 = _752 && _756;
                                                                                                                _19532 = _760 ? ((_752 && (_756 && (26u != _702))) ? (_760 ? ((_752 && (_756 && (27u == _702))) ? 135184u : 0u) : asuint(_672)) : 135168u) : (_752 ? 33280u : 32832u);
                                                                                                            }
                                                                                                            else
                                                                                                            {
                                                                                                                _19532 = 576u;
                                                                                                            }
                                                                                                            _19533 = _19532;
                                                                                                        }
                                                                                                        else
                                                                                                        {
                                                                                                            _19533 = 1570u;
                                                                                                        }
                                                                                                        _19534 = _19533;
                                                                                                    }
                                                                                                    else
                                                                                                    {
                                                                                                        _19534 = 1058u;
                                                                                                    }
                                                                                                    _19535 = _19534;
                                                                                                }
                                                                                                else
                                                                                                {
                                                                                                    _19535 = 10u;
                                                                                                }
                                                                                                _19536 = _19535;
                                                                                            }
                                                                                            else
                                                                                            {
                                                                                                _19536 = 44u;
                                                                                            }
                                                                                            _19537 = _19536;
                                                                                        }
                                                                                        else
                                                                                        {
                                                                                            _19537 = 12u;
                                                                                        }
                                                                                        _19538 = _19537;
                                                                                    }
                                                                                    else
                                                                                    {
                                                                                        _19538 = 4097u;
                                                                                    }
                                                                                    _19539 = _19538;
                                                                                }
                                                                                else
                                                                                {
                                                                                    _19539 = 3u;
                                                                                }
                                                                                _19540 = _19539;
                                                                            }
                                                                            else
                                                                            {
                                                                                _19540 = 98305u;
                                                                            }
                                                                            _19541 = _19540;
                                                                        }
                                                                        else
                                                                        {
                                                                            _19541 = 32769u;
                                                                        }
                                                                        _19542 = _19541;
                                                                    }
                                                                    else
                                                                    {
                                                                        _19542 = 5u;
                                                                    }
                                                                    _19543 = _19542;
                                                                }
                                                                else
                                                                {
                                                                    _19543 = 8224u;
                                                                }
                                                                _19544 = _19543;
                                                            }
                                                            else
                                                            {
                                                                _19544 = 262144u;
                                                            }
                                                            _19545 = _19544;
                                                        }
                                                        else
                                                        {
                                                            _19545 = 98304u;
                                                        }
                                                        _19546 = _19545;
                                                    }
                                                    else
                                                    {
                                                        _19546 = 32768u;
                                                    }
                                                    _19547 = _19546;
                                                }
                                                else
                                                {
                                                    _19547 = 16384u;
                                                }
                                                _19548 = _19547;
                                            }
                                            else
                                            {
                                                _19548 = 512u;
                                            }
                                            _19549 = _19548;
                                        }
                                        else
                                        {
                                            _19549 = 4096u;
                                        }
                                        _19550 = _19549;
                                    }
                                    else
                                    {
                                        _19550 = 8u;
                                    }
                                    _19551 = _19550;
                                }
                                else
                                {
                                    _19551 = 128u;
                                }
                                _19552 = _19551;
                            }
                            else
                            {
                                _19552 = 16u;
                            }
                            _19553 = _19552;
                        }
                        else
                        {
                            _19553 = 64u;
                        }
                        _19554 = _19553;
                    }
                    else
                    {
                        _19554 = 2u;
                    }
                    _19555 = _19554;
                }
                else
                {
                    _19555 = 4u;
                }
                _19556 = _19555;
            }
            else
            {
                _19556 = 1u;
            }
            _773 = _19556;
        }
        else
        {
            _773 = 0u;
        }
        float _787 = float(int(_384));
        float _788 = _531 + (-1.0f);
        float _789 = _537 + (-1.0f);
        float _790 = float(int(_353));
        uint _796 = min(asuint(asfloat(_54.Load<uint>((_420 >> 2u) * 4 + 0))), 999999u);
        uint _813 = uint(int(_789));
        uint _814 = uint(int(_788));
        float _815 = asfloat(heap_srv_raw(_506).Load<uint>(shifted(_506, (_568 >> 2u) * 4 + 0))) + 1.0f;
        uint4 _825 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_119 >> 2u) * 4 + 0))), 5u));
        uint _826 = _825.y;
        uint _827 = (_787 == _788) ? 4294967295u : 1u;
        uint _831 = (int(_353) < int(0u)) ? _353 : 0u;
        uint _833 = (int(_353) > int(0u)) ? _353 : 0u;
        uint _835 = (int(_833) < int(_813)) ? _833 : _813;
        uint _839 = (int(_384) < int(0u)) ? _384 : 0u;
        uint _841 = (int(_384) > int(0u)) ? _384 : 0u;
        uint _843 = (int(_841) < int(_814)) ? _841 : _814;
        uint _846 = _827 + _384;
        uint _847 = (_790 == _789) ? 4294967295u : 1u;
        uint _850 = (int(_846) < int(0u)) ? _846 : 0u;
        uint _852 = (int(_846) > int(0u)) ? _846 : 0u;
        uint _854 = (int(_852) < int(_814)) ? _852 : _814;
        uint _857 = _847 + _353;
        float _858 = 0.5f + _787;
        float _859 = 0.5f + _790;
        float _860 = float(int(_847));
        float _861 = float(int(_827));
        uint _863 = (int(_857) < int(0u)) ? _857 : 0u;
        uint _865 = (int(_857) > int(0u)) ? _857 : 0u;
        uint _867 = (int(_865) < int(_813)) ? _865 : _813;
        float _873 = _549 * _859;
        float _874 = _543 * _858;
        float _875 = _860 + _860;
        float4 _879 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_112 + 3488u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_384, _353), 0u));
        float _884 = _879.w;
        float _887 = _815 - asfloat(2147483647u & asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_420 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_384, _353), 0u)).x));
        float _888 = _873 * (-2.0f);
        float _889 = _888 + 1.0f;
        float _890 = _874 * 2.0f;
        float _891 = _890 + (-1.0f);
        float _892 = _861 + _861;
        float _893 = 1.0f / _887;
        float _894 = 0.0f * _549;
        float _895 = _894 + _889;
        float _896 = (-0.0f) - _875;
        float _897 = _896 * _549;
        float _898 = _897 + _889;
        float _899 = _543 * _892;
        float _900 = _899 + _891;
        float _902 = (-0.0f) - _543;
        float _903 = _902 * 0.0f;
        float _904 = _903 + _891;
        float _905 = _584 * _895;
        float _906 = _602 * _895;
        float _907 = _519 * _895;
        float _908 = _584 * _898;
        float _909 = _567 * _893;
        uint _910 = asuint(_909);
        float _911 = _602 * _898;
        float _912 = _519 * _898;
        float _913 = _513 * _900;
        float _914 = _913 + _907;
        float _915 = _578 * _904;
        float _916 = _915 + _908;
        float _917 = _578 * _900;
        float _918 = _917 + _905;
        float _919 = _596 * _900;
        float _920 = _919 + _906;
        float _921 = _513 * _904;
        float _922 = _921 + _912;
        float _923 = _707 * _909;
        float _924 = _923 + 0.0f;
        float _925 = _706 * _909;
        float _926 = _925 + 0.0f;
        float _927 = _525 + _914;
        float _928 = _590 + _916;
        float _929 = _705 * _909;
        float _930 = _929 + 0.0f;
        float _931 = _596 * _904;
        float _932 = _931 + _911;
        float _933 = _590 + _918;
        float _934 = _608 + _920;
        float _935 = _525 + _922;
        float _937 = _815 - abs(heap_tex2d(_796).Load(int3(uint2((int(_850) > int(_854)) ? _850 : _854, (int(_831) > int(_835)) ? _831 : _835), 0u)).x);
        float _939 = _815 - abs(heap_tex2d(_796).Load(int3(uint2((int(_839) > int(_843)) ? _839 : _843, (int(_863) > int(_867)) ? _863 : _867), 0u)).x);
        float _940 = 255.0f * _879.x;
        float _941 = 255.0f * _879.y;
        float _942 = 1.0f / _937;
        float _943 = 255.0f * _879.z;
        float _946 = 1.0f / _939;
        uint _949 = (uint(_941) << 8u) | uint(_940);
        float _950 = _567 * _942;
        float _951 = _608 + _932;
        float _954 = _567 * _946;
        float _956 = (-0.0f) - _926;
        float _957 = _950 * _927;
        float _958 = _957 + _956;
        float _959 = (-0.0f) - _924;
        float _960 = _950 * _933;
        float _961 = _960 + _959;
        float _964 = _954 * _928;
        float _965 = _964 + _959;
        float _967 = (-0.0f) - _930;
        float _968 = _950 * _934;
        float _969 = _968 + _967;
        float _970 = _954 * _935;
        float _971 = _970 + _956;
        float _973 = _958 * _965;
        float _974 = 0.00024420025874860584735870361328125f * float(4095u & _949);
        float _975 = _954 * _951;
        float _976 = _975 + _967;
        float _977 = _969 * _971;
        float _978 = 0.00024420025874860584735870361328125f * float((((uint(_943) << 16u) | _949) >> 12u) & 4095u);
        float _979 = (-0.0f) - _973;
        float _980 = _961 * _971;
        float _981 = _980 + _979;
        float _982 = _974 * 2.0f;
        float _983 = _982 + (-1.0f);
        float _984 = _961 * _976;
        float _985 = (-0.0f) - _977;
        float _986 = _958 * _976;
        float _987 = _986 + _985;
        float _988 = _978 * 2.0f;
        float _989 = _988 + (-1.0f);
        float _990 = _981 * _981;
        float _991 = (-0.0f) - _984;
        float _992 = _969 * _965;
        float _993 = _992 + _991;
        float _995 = 1.0f - abs(_983);
        float _997 = _987 * _987;
        float _998 = _997 + _990;
        float _1001 = _995 - abs(_989);
        float _1003 = _993 * _993;
        float _1004 = _1003 + _998;
        float _1005 = (-0.0f) - _1001;
        float _1011 = clamp(((asuint(_1005) & 2147483647u) == 0u) ? _1005 : max(_1005, _1005), 0.0f, 1.0f);
        float _1012 = rsqrt(_1004);
        float _1013 = (-0.0f) - _1011;
        float _1020 = _1012 * _981;
        float _1021 = _1012 * _987;
        float _1023 = _989 + ((0.0f <= _989) ? _1013 : _1011);
        uint _1024 = asuint(_1023);
        float _1025 = asfloat((_827 != _847) ? 3212836864u : 1065353216u);
        float _1026 = _1025 * _1020;
        float _1028 = _1012 * _993;
        float _1029 = _1025 * _1021;
        float _1030 = _983 + ((0.0f <= _983) ? _1013 : _1011);
        float _1031 = _1023 * _1023;
        float _1032 = _1026 * _1026;
        float _1033 = _1025 * _1028;
        uint _1034 = 7u & _500;
        float _1035 = 1.0f - _884;
        uint _1036 = asuint(_1035);
        float _1037 = _1030 * _1030;
        float _1038 = _1037 + _1031;
        float _1039 = _1029 * _1029;
        float _1040 = _1039 + _1032;
        bool _1041 = 4u == _1034;
        float _1042 = _1001 * _1001;
        float _1043 = _1042 + _1038;
        float _1044 = _1033 * _1033;
        float _1045 = _1044 + _1040;
        float _1046 = rsqrt(_1043);
        float _1047 = rsqrt(_1045);
        float _1048 = _1030 * _1046;
        uint _1049 = asuint(_1048);
        float _1050 = _1023 * _1046;
        uint _1051 = asuint(_1050);
        float _1052 = _1001 * _1046;
        uint _1053 = asuint(_1052);
        float _1054 = _1047 * _1029;
        float _1055 = _1047 * _1026;
        float _1056 = _1047 * _1033;
        bool _1057 = 0u == (128u & _773);
        uint _1782;
        uint _1783;
        uint _1784;
        uint _1785;
        uint _1786;
        uint _1787;
        uint _1788;
        uint _1789;
        uint _1790;
        uint _1791;
        uint _1792;
        if (_1057)
        {
            uint _1058 = 9216u & _773;
            bool _1060 = 0u == _1058;
            uint _1233;
            uint _1234;
            uint _1235;
            uint _1236;
            uint _1237;
            uint _1238;
            if (_1060)
            {
                uint _1061 = 5u & _773;
                bool _1062 = 5u == _1061;
                uint _1063 = _1062 ? _773 : _1024;
                uint _1064 = _1062 ? 0u : _1058;
                uint _1065 = _1062 ? 0u : _1061;
                uint _19490;
                uint _19494;
                uint _19498;
                uint _19502;
                uint _19506;
                uint _19510;
                if (_1062)
                {
                    _19490 = _1065;
                    _19494 = _1049;
                    _19498 = _1051;
                    _19502 = _1065;
                    _19506 = _1064;
                    _19510 = _1063;
                }
                else
                {
                    uint _1066 = 32769u & _773;
                    bool _1067 = 32769u == _1066;
                    uint _1068 = _1067 ? _773 : _1063;
                    uint _1069 = _1067 ? 0u : _1064;
                    uint _1070 = _1067 ? 0u : _1066;
                    uint _19489;
                    uint _19493;
                    uint _19497;
                    uint _19501;
                    uint _19505;
                    uint _19509;
                    if (_1067)
                    {
                        _19489 = _1070;
                        _19493 = _1049;
                        _19497 = _1051;
                        _19501 = _1070;
                        _19505 = _1069;
                        _19509 = _1068;
                    }
                    else
                    {
                        uint _1071 = 3u & _773;
                        bool _1072 = 3u == _1071;
                        uint _1073 = _1072 ? _773 : _1068;
                        uint _1074 = _1072 ? 0u : _1069;
                        uint _1075 = _1072 ? 0u : _1071;
                        uint _19488;
                        uint _19492;
                        uint _19496;
                        uint _19500;
                        uint _19504;
                        uint _19508;
                        if (_1072)
                        {
                            _19488 = _1075;
                            _19492 = _1049;
                            _19496 = _1051;
                            _19500 = _1075;
                            _19504 = _1074;
                            _19508 = _1073;
                        }
                        else
                        {
                            uint _1076 = 4097u & _773;
                            bool _1077 = 4097u == _1076;
                            uint _1078 = _1077 ? _773 : _1073;
                            uint _1079 = _1077 ? 0u : _1074;
                            uint _1080 = _1077 ? 0u : _1076;
                            uint _19487;
                            uint _19491;
                            uint _19495;
                            uint _19499;
                            uint _19503;
                            uint _19507;
                            if (_1077)
                            {
                                _19487 = _1080;
                                _19491 = _1049;
                                _19495 = _1051;
                                _19499 = _1080;
                                _19503 = _1079;
                                _19507 = _1078;
                            }
                            else
                            {
                                bool _1082 = 12u == (12u & _773);
                                uint _1128;
                                uint _1129;
                                uint _1130;
                                if (_1082)
                                {
                                    bool _1084 = 0u == (32u & _773);
                                    uint _1085 = _1084 ? 0u : _1079;
                                    uint _1123;
                                    uint _1124;
                                    if (_1084)
                                    {
                                        _1123 = _1049;
                                        _1124 = _1085;
                                    }
                                    else
                                    {
                                        float _1086 = 255.0f * _487;
                                        float _1087 = 255.0f * _489;
                                        uint _1089 = uint(_1087);
                                        bool _1092 = 32767u < ((_1089 << 8u) + uint(_1086));
                                        uint _1108;
                                        if (_1092)
                                        {
                                            uint _1099 = min(asuint(asfloat(_54.Load<uint>((_160 >> 2u) * 4 + 0))), 999999u);
                                            _1108 = asuint(asfloat(heap_srv_raw(_1099).Load<uint>(shifted(_1099, (min(1504u, 2147483584u) >> 2u) * 4 + 0))));
                                        }
                                        else
                                        {
                                            _1108 = _1085;
                                        }
                                        uint _19530;
                                        uint _19531;
                                        if (_1092)
                                        {
                                            _19530 = _1089;
                                            _19531 = _1108;
                                        }
                                        else
                                        {
                                            uint _1114 = min(asuint(asfloat(_54.Load<uint>((_160 >> 2u) * 4 + 0))), 999999u);
                                            _19530 = _1089;
                                            _19531 = asuint(asfloat(heap_srv_raw(_1114).Load<uint>(shifted(_1114, (min(1508u, 2147483584u) >> 2u) * 4 + 0))));
                                        }
                                        _1123 = _19530;
                                        _1124 = _19531;
                                    }
                                    _1128 = _1123;
                                    _1129 = _1124;
                                    _1130 = (0.0f < _495) ? (16u | _773) : _773;
                                }
                                else
                                {
                                    _1128 = _1049;
                                    _1129 = _1079;
                                    _1130 = _1078;
                                }
                                uint _1223;
                                uint _1224;
                                uint _1225;
                                uint _1226;
                                uint _1227;
                                if (_1082)
                                {
                                    _1223 = _1128;
                                    _1224 = _1051;
                                    _1225 = _496;
                                    _1226 = _1129;
                                    _1227 = _1130;
                                }
                                else
                                {
                                    uint _1131 = 10u & _773;
                                    bool _1132 = 10u == _1131;
                                    uint _1133 = 16u | _773;
                                    bool _1135 = 0.0f < _495;
                                    uint _19511;
                                    uint _19512;
                                    uint _19513;
                                    uint _19515;
                                    if (_1132)
                                    {
                                        _19511 = _1128;
                                        _19512 = _1051;
                                        _19513 = _496;
                                        _19515 = _1132 ? ((_1132 && _1135) ? (_1132 ? _1133 : _1131) : _773) : _1130;
                                    }
                                    else
                                    {
                                        uint _1139 = 32832u & _773;
                                        uint _1215;
                                        uint _1216;
                                        uint _1217;
                                        uint _1218;
                                        if (32832u != _1139)
                                        {
                                            uint _1141 = 4096u & _773;
                                            bool _1142 = 0u == _1141;
                                            uint _1188;
                                            uint _1189;
                                            uint _1190;
                                            if (_1142)
                                            {
                                                uint _1143 = 16u & _773;
                                                bool _1144 = 0u == _1143;
                                                uint _1164;
                                                uint _1165;
                                                uint _1166;
                                                if (_1144)
                                                {
                                                    uint _1145 = 16896u & _773;
                                                    uint _19527;
                                                    uint _19528;
                                                    uint _19529;
                                                    if (0u == _1145)
                                                    {
                                                        uint _1148 = 1u & _773;
                                                        bool _1149 = 0u == _1148;
                                                        uint _1151 = _1149 ? _1133 : _1145;
                                                        bool _1153 = _1149 && ((0u != _773) && _1135);
                                                        bool _1158 = !_1149;
                                                        _19527 = _1158 ? 0u : (_1149 ? (_1153 ? _496 : 0u) : _1148);
                                                        _19528 = _1151;
                                                        _19529 = _1158 ? _773 : (_1149 ? (_1153 ? _1151 : _773) : _773);
                                                    }
                                                    else
                                                    {
                                                        _19527 = 0u;
                                                        _19528 = _1145;
                                                        _19529 = _773;
                                                    }
                                                    _1164 = _19527;
                                                    _1165 = _19528;
                                                    _1166 = _19529;
                                                }
                                                else
                                                {
                                                    _1164 = _1143;
                                                    _1165 = _1139;
                                                    _1166 = _773;
                                                }
                                                uint _19524;
                                                uint _19525;
                                                uint _19526;
                                                if (_1144)
                                                {
                                                    _19524 = _1164;
                                                    _19525 = _1165;
                                                    _19526 = _1166;
                                                }
                                                else
                                                {
                                                    bool _1167 = 27u == _702;
                                                    float _1168 = 255.0f * _495;
                                                    float _1182 = 0.066666670143604278564453125f * asfloat(_1167 ? asuint(float((_1167 ? (((_1167 ? uint(asfloat(_1167 ? asuint(_1168) : _1164)) : _1164) >> 4u) & 15u) : _1164) & 255u)) : _1164);
                                                    _19524 = _1167 ? asuint(_1182) : _496;
                                                    _19525 = _1165;
                                                    _19526 = _773;
                                                }
                                                _1188 = _19524;
                                                _1189 = _19525;
                                                _1190 = _19526;
                                            }
                                            else
                                            {
                                                _1188 = _1141;
                                                _1189 = _1139;
                                                _1190 = _773;
                                            }
                                            uint _19517;
                                            uint _19519;
                                            uint _19521;
                                            uint _19523;
                                            if (_1142)
                                            {
                                                _19517 = _1188;
                                                _19519 = _1189;
                                                _19521 = _1051;
                                                _19523 = _1190;
                                            }
                                            else
                                            {
                                                uint _1192 = 1u & (_773 >> 17u);
                                                uint _19516;
                                                uint _19518;
                                                uint _19520;
                                                uint _19522;
                                                if (1u == _1192)
                                                {
                                                    float _1194 = 255.0f * _495;
                                                    uint _1198 = uint((_495 == 0.0f) ? 0.0f : _1194);
                                                    uint _1199 = 1u & (_773 >> 4u);
                                                    bool _1200 = 1u == _1199;
                                                    float _1209 = 0.066666670143604278564453125f * asfloat(_1200 ? asuint(float((_1200 ? ((_1198 >> 4u) & 15u) : 0u) & 255u)) : 0u);
                                                    _19516 = _1200 ? asuint(_1209) : 0u;
                                                    _19518 = _1198;
                                                    _19520 = _1199;
                                                    _19522 = _773;
                                                }
                                                else
                                                {
                                                    _19516 = 0u;
                                                    _19518 = _1192;
                                                    _19520 = _1051;
                                                    _19522 = _773;
                                                }
                                                _19517 = _19516;
                                                _19519 = _19518;
                                                _19521 = _19520;
                                                _19523 = _19522;
                                            }
                                            _1215 = _19517;
                                            _1216 = _19519;
                                            _1217 = _19521;
                                            _1218 = _19523;
                                        }
                                        else
                                        {
                                            _1215 = 0u;
                                            _1216 = _1139;
                                            _1217 = _1051;
                                            _1218 = _773;
                                        }
                                        _19511 = _1216;
                                        _19512 = _1217;
                                        _19513 = _1215;
                                        _19515 = _1218;
                                    }
                                    _1223 = _19511;
                                    _1224 = _19512;
                                    _1225 = _19513;
                                    _1226 = 0u;
                                    _1227 = _19515;
                                }
                                _19487 = _1225;
                                _19491 = _1223;
                                _19495 = _1224;
                                _19499 = _1225;
                                _19503 = _1226;
                                _19507 = _1227;
                            }
                            _19488 = _19487;
                            _19492 = _19491;
                            _19496 = _19495;
                            _19500 = _19499;
                            _19504 = _19503;
                            _19508 = _19507;
                        }
                        _19489 = _19488;
                        _19493 = _19492;
                        _19497 = _19496;
                        _19501 = _19500;
                        _19505 = _19504;
                        _19509 = _19508;
                    }
                    _19490 = _19489;
                    _19494 = _19493;
                    _19498 = _19497;
                    _19502 = _19501;
                    _19506 = _19505;
                    _19510 = _19509;
                }
                _1233 = _19490;
                _1234 = _19494;
                _1235 = _19498;
                _1236 = _19502;
                _1237 = _19506;
                _1238 = _19510;
            }
            else
            {
                _1233 = _1053;
                _1234 = _1049;
                _1235 = _1051;
                _1236 = _496;
                _1237 = _1058;
                _1238 = _1024;
            }
            uint _19438;
            uint _19439;
            uint _19440;
            uint _19441;
            uint _19442;
            uint _19445;
            uint _19446;
            uint _19447;
            if (_1060)
            {
                _19438 = _1238;
                _19439 = _709;
                _19440 = _711;
                _19441 = _715;
                _19442 = _713;
                _19445 = _488;
                _19446 = _1236;
                _19447 = _1237;
            }
            else
            {
                float _1253 = _531 * _355;
                float _1254 = _1253 + _665;
                uint _1255 = uint(_1254);
                uint _1264 = (1u << (_1255 & 31u)) & asuint(heap_buf(min(asuint(asfloat(_54.Load<uint>((min((((_112 + 416u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(min((_1255 >> 5u), 134217727u)).x);
                uint _1265 = 8192u & _773;
                bool _1267 = 0u != _1264;
                bool _1268 = 0u == _1265;
                uint _1663;
                uint _1664;
                uint _1665;
                uint _1666;
                uint _1667;
                uint _1668;
                uint _1669;
                uint _1670;
                uint _1671;
                uint _1672;
                uint _1673;
                uint _1674;
                uint _1675;
                uint _1676;
                if (_1268)
                {
                    uint _19460;
                    uint _19461;
                    uint _19462;
                    uint _19463;
                    uint _19464;
                    uint _19466;
                    uint _19467;
                    uint _19468;
                    uint _19469;
                    uint _19470;
                    uint _19471;
                    uint _19472;
                    uint _19473;
                    if (1u == (1u & (_773 >> 10u)))
                    {
                        float _1272 = 255.0f * _473;
                        float _1273 = 255.0f * _485;
                        uint _1279 = min(asuint(asfloat(_54.Load<uint>((_160 >> 2u) * 4 + 0))), 999999u);
                        uint _1289 = uint(_1273);
                        float _1290 = 255.0f * _483;
                        uint _1298 = ((_1289 << 8u) & 1792u) | uint(_1290);
                        bool _1301 = 2047u != _1298;
                        uint _1478;
                        uint _1479;
                        uint _1480;
                        uint _1481;
                        uint _1482;
                        uint _1483;
                        uint _1484;
                        uint _1485;
                        uint _1486;
                        uint _1487;
                        uint _1488;
                        uint _1489;
                        uint _1490;
                        if (_1301)
                        {
                            uint _1312 = min(asuint(asfloat(_54.Load<uint>((min((((_112 + 992u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
                            uint _1313 = _1298 * 32u;
                            uint _1316 = min(_1313, 2147483584u) >> 2u;
                            float3 _1327 = asfloat(uint3(heap_srv_raw(_1312).Load<uint>(shifted(_1312, _1316 * 4 + 0)), heap_srv_raw(_1312).Load<uint>(shifted(_1312, (_1316 + 1u) * 4 + 0)), heap_srv_raw(_1312).Load<uint>(shifted(_1312, (_1316 + 2u) * 4 + 0))));
                            float _1328 = _1327.x;
                            float _1329 = _1327.y;
                            float _1330 = _1327.z;
                            uint _1333 = min((_1313 + 12u), 2147483584u) >> 2u;
                            float3 _1343 = asfloat(uint3(heap_srv_raw(_1312).Load<uint>(shifted(_1312, _1333 * 4 + 0)), heap_srv_raw(_1312).Load<uint>(shifted(_1312, (_1333 + 1u) * 4 + 0)), heap_srv_raw(_1312).Load<uint>(shifted(_1312, (_1333 + 2u) * 4 + 0))));
                            float _1344 = _1343.x;
                            uint _1345 = asuint(_1344);
                            float _1346 = _1343.y;
                            uint _1347 = asuint(_1346);
                            float _1348 = _1343.z;
                            uint _1349 = asuint(_1348);
                            float _1350 = _1329 * _1346;
                            float _1351 = _1328 * _1344;
                            float _1352 = _1351 + _1350;
                            float _1353 = _1330 * _1348;
                            float _1354 = _1353 + _1352;
                            float _1355 = (-0.0f) - _1346;
                            float _1356 = _1355 * _1354;
                            float _1357 = _1356 + _1329;
                            float _1358 = (-0.0f) - _1344;
                            float _1359 = _1358 * _1354;
                            float _1360 = _1359 + _1328;
                            float _1361 = (-0.0f) - _1348;
                            float _1362 = _1361 * _1354;
                            float _1363 = _1362 + _1330;
                            float _1364 = _1357 * _1357;
                            float _1365 = _1360 * _1360;
                            float _1366 = _1365 + _1364;
                            float _1367 = _1363 * _1363;
                            float _1368 = _1367 + _1366;
                            float _1369 = rsqrt(_1368);
                            float _1370 = _1363 * _1369;
                            uint _1371 = asuint(_1370);
                            float _1372 = _1328 * _1348;
                            float _1373 = _1360 * _1369;
                            uint _1374 = asuint(_1373);
                            float _1375 = _1357 * _1369;
                            uint _1376 = asuint(_1375);
                            float _1377 = _1330 * _1346;
                            float _1378 = (-0.0f) - _1372;
                            float _1379 = _1330 * _1344;
                            float _1380 = _1379 + _1378;
                            float _1381 = (-0.0f) - _1377;
                            float _1382 = _1329 * _1348;
                            float _1383 = _1382 + _1381;
                            float _1384 = _1329 * _1344;
                            float _1385 = _1380 * _1380;
                            float _1386 = (-0.0f) - _1384;
                            float _1387 = _1328 * _1346;
                            float _1388 = _1387 + _1386;
                            float _1389 = _1383 * _1383;
                            float _1390 = _1389 + _1385;
                            float _1391 = _1388 * _1388;
                            float _1392 = _1391 + _1390;
                            float _1393 = rsqrt(_1392);
                            float _1394 = _1393 * _1383;
                            uint _1395 = asuint(_1394);
                            float _1396 = _1393 * _1380;
                            uint _1397 = asuint(_1396);
                            float _1398 = _1393 * _1388;
                            uint _1399 = asuint(_1398);
                            uint _19474;
                            uint _19475;
                            uint _19476;
                            uint _19477;
                            uint _19478;
                            uint _19479;
                            uint _19480;
                            uint _19481;
                            uint _19482;
                            uint _19483;
                            uint _19484;
                            uint _19485;
                            uint _19486;
                            if (1.0f > _487)
                            {
                                uint4 _1415 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((min((((_112 + 5568u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 3u));
                                float _1431 = 1.0f - _487;
                                float _1432 = asfloat(_1415.w);
                                float _1433 = _1432 * _493;
                                float _1434 = _1432 * _494;
                                float4 _1438 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_112 + 1472u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).SampleLevel(_74, float2(_1433, _1434), 0.0f);
                                float _1443 = _1438.y * 2.0f;
                                float _1444 = _1443 + (-1.0f);
                                float _1445 = _1438.x * 2.0f;
                                float _1446 = _1445 + (-1.0f);
                                float _1447 = asfloat(_1415.z);
                                float _1448 = _1447 * _1444;
                                float _1449 = _1447 * _1446;
                                float _1450 = _1396 * _1448;
                                float _1451 = _1394 * _1448;
                                float _1452 = _1398 * _1448;
                                float _1453 = _1375 * _1449;
                                float _1454 = _1453 + _1450;
                                float _1455 = _1373 * _1449;
                                float _1456 = _1455 + _1451;
                                float _1457 = _1370 * _1449;
                                float _1458 = _1457 + _1452;
                                float _1459 = _1431 * _1454;
                                float _1460 = _1459 + _712;
                                float _1461 = _1431 * _1456;
                                float _1462 = _1461 + _714;
                                float _1463 = _1431 * _1458;
                                float _1464 = _1463 + _710;
                                float _1466 = _1460 * _1460;
                                float _1467 = _1462 * _1462;
                                float _1468 = _1467 + _1466;
                                float _1469 = _1464 * _1464;
                                float _1470 = _1469 + _1468;
                                float _1471 = rsqrt(_1470);
                                float _1472 = _1471 * _1462;
                                float _1474 = _1471 * _1460;
                                float _1476 = _1471 * _1464;
                                _19474 = asuint(_1464);
                                _19475 = _1371;
                                _19476 = _1374;
                                _19477 = _1376;
                                _19478 = _1345;
                                _19479 = _1347;
                                _19480 = _1349;
                                _19481 = _1395;
                                _19482 = _1397;
                                _19483 = asuint(_1474);
                                _19484 = asuint(_1472);
                                _19485 = _1399;
                                _19486 = asuint(_1476);
                            }
                            else
                            {
                                _19474 = _488;
                                _19475 = _1371;
                                _19476 = _1374;
                                _19477 = _1376;
                                _19478 = _1345;
                                _19479 = _1347;
                                _19480 = _1349;
                                _19481 = _1395;
                                _19482 = _1397;
                                _19483 = _713;
                                _19484 = _715;
                                _19485 = _1399;
                                _19486 = _711;
                            }
                            _1478 = _19474;
                            _1479 = _19475;
                            _1480 = _19476;
                            _1481 = _19477;
                            _1482 = _19478;
                            _1483 = _19479;
                            _1484 = _19480;
                            _1485 = _19481;
                            _1486 = _19482;
                            _1487 = _19483;
                            _1488 = _19484;
                            _1489 = _19485;
                            _1490 = _19486;
                        }
                        else
                        {
                            _1478 = _488;
                            _1479 = 0u;
                            _1480 = 1065353216u;
                            _1481 = 0u;
                            _1482 = 0u;
                            _1483 = 0u;
                            _1484 = 1065353216u;
                            _1485 = 0u;
                            _1486 = 1065353216u;
                            _1487 = _713;
                            _1488 = _715;
                            _1489 = 0u;
                            _1490 = _711;
                        }
                        float _1492 = asfloat(_1487);
                        float _1493 = asfloat(_1235) - _1492;
                        float _1495 = asfloat(_1488);
                        float _1496 = asfloat(_1234) - _1495;
                        float _1498 = asfloat(_1490);
                        float _1499 = asfloat(_1233) - _1498;
                        float _1500 = asfloat((0u == (8u & _1289)) ? _488 : 0u);
                        float _1503 = _1035 * _1493;
                        float _1504 = _1503 + _1492;
                        float _1505 = _1035 * _1496;
                        float _1506 = _1505 + _1495;
                        float _1507 = _1035 * _1499;
                        float _1508 = _1507 + _1498;
                        float _1510 = _1504 * _1504;
                        float _1511 = _1506 * _1506;
                        float _1512 = _1511 + _1510;
                        float _1513 = _1508 * _1508;
                        float _1514 = _1513 + _1512;
                        float _1515 = rsqrt(_1514);
                        float _1516 = _1504 * _1515;
                        float _1518 = _1506 * _1515;
                        float _1520 = _1508 * _1515;
                        uint _1644;
                        uint _1645;
                        uint _1646;
                        uint _1647;
                        uint _1648;
                        uint _1649;
                        if ((0.01960784383118152618408203125f < _1500) ? (!_1301) : true)
                        {
                            _1644 = _1478;
                            _1645 = _1481;
                            _1646 = 1u | _773;
                            _1647 = _715;
                            _1648 = _713;
                            _1649 = _711;
                        }
                        else
                        {
                            float _1525 = _494 * 2.0f;
                            float _1526 = _1525 + (-1.0f);
                            float _1527 = _493 * 2.0f;
                            float _1528 = _1527 + (-1.0f);
                            uint4 _1542 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((min((((_112 + 5568u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 5u));
                            float _1549 = _1526 * asfloat(_1486);
                            float _1550 = _1526 * _1526;
                            float _1552 = _1526 * asfloat(_1485);
                            float _1554 = _1528 * asfloat(_1481);
                            float _1555 = _1554 + _1549;
                            float _1556 = _1528 * _1528;
                            float _1557 = _1556 + _1550;
                            float _1559 = _1526 * asfloat(_1489);
                            float _1561 = _1528 * asfloat(_1480);
                            float _1562 = _1561 + _1552;
                            float _1563 = _1555 * _1555;
                            float _1566 = _1528 * asfloat(_1479);
                            float _1567 = _1566 + _1559;
                            float _1568 = _1562 * _1562;
                            float _1569 = _1568 + _1563;
                            float _1570 = _1567 * _1567;
                            float _1571 = _1570 + _1569;
                            float _1573 = sqrt(_1557) * asfloat(_1542.x);
                            float _1577 = (-0.0f) - rsqrt(_1571);
                            float _1578 = asfloat(_1483);
                            float _1579 = (-0.0f) - _1578;
                            float _1580 = _1555 * _1577;
                            float _1581 = _1580 + _1579;
                            float _1582 = asfloat(_1482);
                            float _1583 = (-0.0f) - _1582;
                            float _1584 = _1562 * _1577;
                            float _1585 = _1584 + _1583;
                            float _1586 = asfloat(_1484);
                            float _1587 = (-0.0f) - _1586;
                            float _1588 = _1567 * _1577;
                            float _1589 = _1588 + _1587;
                            float _1591 = asfloat(_1542.z) * log2(clamp(_1573, 0.0f, 1.0f));
                            float _1592 = asfloat(_1542.y);
                            float _1593 = _1592 * _1581;
                            float _1594 = _1593 + _1578;
                            float _1595 = _1592 * _1585;
                            float _1596 = _1595 + _1582;
                            float _1597 = _1592 * _1589;
                            float _1598 = _1597 + _1586;
                            float _1599 = exp2(_1591);
                            float _1600 = _1578 - _1594;
                            float _1601 = _1582 - _1596;
                            float _1602 = _1586 - _1598;
                            float _1603 = _1600 * _1599;
                            float _1604 = _1603 + _1594;
                            float _1605 = _1601 * _1599;
                            float _1606 = _1605 + _1596;
                            float _1607 = _1602 * _1599;
                            float _1608 = _1607 + _1598;
                            float _1609 = _1604 * _1604;
                            float _1610 = _1606 * _1606;
                            float _1611 = _1610 + _1609;
                            float _1612 = _1608 * _1608;
                            float _1613 = _1612 + _1611;
                            float _1614 = rsqrt(_1613);
                            float _1615 = (-0.0f) - _712;
                            float _1616 = _1604 * _1614;
                            float _1617 = _1616 + _1615;
                            float _1618 = (-0.0f) - _714;
                            float _1619 = _1606 * _1614;
                            float _1620 = _1619 + _1618;
                            float _1621 = _1500 * _1617;
                            float _1622 = _1621 + _712;
                            float _1623 = (-0.0f) - _710;
                            float _1624 = _1608 * _1614;
                            float _1625 = _1624 + _1623;
                            float _1626 = _1500 * _1620;
                            float _1627 = _1626 + _714;
                            float _1629 = _1622 * _1622;
                            float _1630 = _1500 * _1625;
                            float _1631 = _1630 + _710;
                            float _1632 = _1627 * _1627;
                            float _1633 = _1632 + _1629;
                            float _1634 = _1631 * _1631;
                            float _1635 = _1634 + _1633;
                            float _1637 = rsqrt(_1635);
                            float _1638 = _1637 * _1627;
                            float _1640 = _1637 * _1622;
                            float _1642 = _1637 * _1631;
                            _1644 = asuint(_1635);
                            _1645 = asuint(_1627);
                            _1646 = 2053u | _773;
                            _1647 = asuint(_1638);
                            _1648 = asuint(_1640);
                            _1649 = asuint(_1642);
                        }
                        _19460 = asuint(_1520);
                        _19461 = asuint(_1518);
                        _19462 = 0u;
                        _19463 = asuint(_1516);
                        _19464 = _1644;
                        _19466 = asuint(asfloat(heap_srv_raw(_1279).Load<uint>(shifted(_1279, (min(1500u, 2147483584u) >> 2u) * 4 + 0))));
                        _19467 = _1645;
                        _19468 = (uint(_1272) >> 6u) & 1u;
                        _19469 = _1646;
                        _19470 = _1036;
                        _19471 = _1647;
                        _19472 = _1648;
                        _19473 = _1649;
                    }
                    else
                    {
                        _19460 = _1233;
                        _19461 = _1234;
                        _19462 = _709;
                        _19463 = _1235;
                        _19464 = _488;
                        _19466 = 0u;
                        _19467 = _474;
                        _19468 = 0u;
                        _19469 = _773;
                        _19470 = 0u;
                        _19471 = _715;
                        _19472 = _713;
                        _19473 = _711;
                    }
                    _1663 = _19460;
                    _1664 = _19461;
                    _1665 = _19462;
                    _1666 = _19463;
                    _1667 = _19464;
                    _1668 = 0u;
                    _1669 = _19466;
                    _1670 = _19467;
                    _1671 = _19468;
                    _1672 = _19469;
                    _1673 = _19470;
                    _1674 = _19471;
                    _1675 = _19472;
                    _1676 = _19473;
                }
                else
                {
                    _1663 = _1233;
                    _1664 = _1234;
                    _1665 = _709;
                    _1666 = _1235;
                    _1667 = _488;
                    _1668 = _1265;
                    _1669 = _1237;
                    _1670 = _474;
                    _1671 = asuint(_1001);
                    _1672 = _1238;
                    _1673 = asuint(_1026);
                    _1674 = 0u;
                    _1675 = asuint(_900);
                    _1676 = 0u;
                }
                uint _1725;
                uint _1726;
                uint _1727;
                uint _1728;
                uint _1729;
                uint _1730;
                uint _1731;
                uint _1732;
                uint _1733;
                uint _1734;
                uint _1735;
                uint _1736;
                if (_1268)
                {
                    _1725 = _1663;
                    _1726 = _1664;
                    _1727 = _1665;
                    _1728 = _1666;
                    _1729 = _1668;
                    _1730 = _1669;
                    _1731 = _1671;
                    _1732 = _1672;
                    _1733 = _1673;
                    _1734 = _1674;
                    _1735 = _1675;
                    _1736 = _1676;
                }
                else
                {
                    float _1677 = 255.0f * _483;
                    uint _1678 = 16u | _773;
                    uint _1679 = uint(_1677);
                    uint _1681 = 127u & _1679;
                    bool _1685 = 0u != ((_1679 & 128u) | _1264);
                    float _1687 = 255.0f * asfloat(_1670);
                    uint _1695 = _1685 ? (((_1685 ? uint(asfloat(_1685 ? asuint(_1687) : _773)) : _773) >> 6u) & 1u) : 0u;
                    uint _19448;
                    uint _19449;
                    uint _19451;
                    uint _19452;
                    uint _19453;
                    uint _19454;
                    uint _19455;
                    uint _19456;
                    uint _19457;
                    uint _19458;
                    uint _19459;
                    if (_1267)
                    {
                        float _1697 = asfloat(_1666) - _712;
                        float _1699 = asfloat(_1664) - _714;
                        float _1701 = asfloat(_1663) - _710;
                        float _1702 = asfloat(_1267 ? _1036 : 0u);
                        float _1703 = _1697 * _1702;
                        float _1704 = _1703 + _712;
                        float _1705 = _1699 * _1702;
                        float _1706 = _1705 + _714;
                        float _1707 = _1701 * _1702;
                        float _1708 = _1707 + _710;
                        float _1709 = _1704 * _1704;
                        float _1710 = _1706 * _1706;
                        float _1711 = _1710 + _1709;
                        float _1712 = _1708 * _1708;
                        float _1713 = _1712 + _1711;
                        float _1714 = rsqrt(_1713);
                        float _1715 = _1706 * _1714;
                        float _1717 = _1704 * _1714;
                        float _1719 = _1708 * _1714;
                        _19448 = asuint(_1719);
                        _19449 = asuint(_1715);
                        _19451 = asuint(_1717);
                        _19452 = _490;
                        _19453 = _1681;
                        _19454 = _1695;
                        _19455 = _1678;
                        _19456 = _1036;
                        _19457 = _715;
                        _19458 = _713;
                        _19459 = _711;
                    }
                    else
                    {
                        _19448 = _1663;
                        _19449 = _1664;
                        _19451 = _1666;
                        _19452 = _490;
                        _19453 = _1681;
                        _19454 = _1695;
                        _19455 = _1678;
                        _19456 = 0u;
                        _19457 = _715;
                        _19458 = _713;
                        _19459 = _711;
                    }
                    _1725 = _19448;
                    _1726 = _19449;
                    _1727 = 0u;
                    _1728 = _19451;
                    _1729 = _19452;
                    _1730 = _19453;
                    _1731 = _19454;
                    _1732 = _19455;
                    _1733 = _19456;
                    _1734 = _19457;
                    _1735 = _19458;
                    _1736 = _19459;
                }
                uint _1771;
                uint _1772;
                uint _1773;
                if ((0u == _1731) || (0u == ((_1732 & 1024u) | _1264)))
                {
                    _1771 = _1734;
                    _1772 = _1735;
                    _1773 = _1736;
                }
                else
                {
                    float _1744 = asfloat(_1735);
                    float _1745 = asfloat(_1728) - _1744;
                    float _1747 = asfloat(_1734);
                    float _1748 = asfloat(_1726) - _1747;
                    float _1750 = asfloat(_1736);
                    float _1751 = asfloat(_1725) - _1750;
                    float _1752 = asfloat(_1733);
                    float _1753 = _1745 * _1752;
                    float _1754 = _1753 + _1744;
                    float _1755 = _1748 * _1752;
                    float _1756 = _1755 + _1747;
                    float _1757 = _1751 * _1752;
                    float _1758 = _1757 + _1750;
                    float _1759 = _1754 * _1754;
                    float _1760 = _1756 * _1756;
                    float _1761 = _1760 + _1759;
                    float _1762 = _1758 * _1758;
                    float _1763 = _1762 + _1761;
                    float _1764 = rsqrt(_1763);
                    float _1765 = _1756 * _1764;
                    float _1767 = _1754 * _1764;
                    float _1769 = _1758 * _1764;
                    _1771 = asuint(_1765);
                    _1772 = asuint(_1767);
                    _1773 = asuint(_1769);
                }
                _19438 = _1732;
                _19439 = _1727;
                _19440 = _1773;
                _19441 = _1771;
                _19442 = _1772;
                _19445 = _1667;
                _19446 = _1729;
                _19447 = _1730;
            }
            _1782 = 0u;
            _1783 = _19438;
            _1784 = _19439;
            _1785 = _19440;
            _1786 = _19441;
            _1787 = _19442;
            _1788 = 1065353216u;
            _1789 = 0u;
            _1790 = _19445;
            _1791 = _19446;
            _1792 = _19447;
        }
        else
        {
            _1782 = _1053;
            _1783 = _773;
            _1784 = _709;
            _1785 = _711;
            _1786 = _715;
            _1787 = _713;
            _1788 = asuint(_483);
            _1789 = asuint(_485);
            _1790 = _488;
            _1791 = _496;
            _1792 = asuint(_884);
        }
        uint _1828;
        uint _1829;
        uint _1830;
        uint _1831;
        if (_1057)
        {
            _1828 = _1782;
            _1829 = _1788;
            _1830 = _1789;
            _1831 = _1792;
        }
        else
        {
            float _1794 = asfloat(_1790) * 2.0f;
            float _1795 = _1794 + (-1.0f);
            float _1796 = _489 * 2.0f;
            float _1797 = _1796 + (-1.0f);
            float _1799 = 1.0f - abs(_1795);
            float _1802 = _1799 - abs(_1797);
            float _1803 = (-0.0f) - _1802;
            float _1809 = clamp(((asuint(_1803) & 2147483647u) == 0u) ? _1803 : max(_1803, _1803), 0.0f, 1.0f);
            float _1810 = (-0.0f) - _1809;
            float _1813 = _1797 + ((0.0f <= _1797) ? _1810 : _1809);
            float _1815 = _1795 + ((0.0f <= _1795) ? _1810 : _1809);
            float _1816 = _1813 * _1813;
            float _1817 = _1815 * _1815;
            float _1818 = _1817 + _1816;
            float _1819 = _1802 * _1802;
            float _1820 = _1819 + _1818;
            float _1821 = rsqrt(_1820);
            float _1822 = _1815 * _1821;
            float _1824 = _1813 * _1821;
            float _1826 = _1802 * _1821;
            _1828 = asuint(_1824);
            _1829 = asuint(_1826);
            _1830 = asuint(_1822);
            _1831 = 0u;
        }
        bool _1833 = 5u == _1034;
        bool _1837 = _1833 || (0u == (128u & _1783));
        uint _15279;
        uint _15280;
        uint _15281;
        uint _15282;
        uint _15283;
        uint _15284;
        if ((_537 <= _355) || (_531 <= _665))
        {
            _15279 = asuint(_355);
            _15280 = asuint(_665);
            _15281 = _1828;
            _15282 = 3296329728u;
            _15283 = 0u;
            _15284 = 0u;
        }
        else
        {
            uint _1842 = _215 + 104u;
            uint _1849 = min(asuint(asfloat(_54.Load<uint>((_165 >> 2u) * 4 + 0))), 999999u);
            uint _1863 = asuint(asfloat(heap_srv_raw(_1849).Load<uint>(shifted(_1849, (min((_1842 + 4u), 2147483584u) >> 2u) * 4 + 0))));
            float _1864 = _300 - _925;
            float _1866 = _294 - _929;
            float _1868 = _288 - _923;
            uint _18939;
            uint _18947;
            uint _18955;
            uint _18963;
            uint _18971;
            uint _18979;
            if (((_1863 >> 21u) & 1u) == 0u)
            {
                _18939 = asuint(_1868);
                _18947 = asuint(_1866);
                _18955 = asuint(_1864);
                _18963 = 3296329728u;
                _18971 = 0u;
                _18979 = 1065353216u;
            }
            else
            {
                uint _1873 = _215 + 20u;
                uint _1879 = min(asuint(asfloat(_54.Load<uint>((_165 >> 2u) * 4 + 0))), 999999u);
                uint _1886 = asuint(asfloat(heap_srv_raw(_1879).Load<uint>(shifted(_1879, (min(_1873, 2147483584u) >> 2u) * 4 + 0))));
                uint _1893 = asuint(asfloat(heap_srv_raw(_1879).Load<uint>(shifted(_1879, (min((_1873 + 4u), 2147483584u) >> 2u) * 4 + 0))));
                uint _18938;
                uint _18946;
                uint _18954;
                uint _18962;
                uint _18970;
                uint _18978;
                if ((_1893 & 268435456u) == 0u)
                {
                    _18938 = 0u;
                    _18946 = 0u;
                    _18954 = 0u;
                    _18962 = 3296329728u;
                    _18970 = 0u;
                    _18978 = 1065353216u;
                }
                else
                {
                    uint _1897 = _215 + 32u;
                    uint _1907 = min(asuint(asfloat(_54.Load<uint>((_165 >> 2u) * 4 + 0))), 999999u);
                    uint _1914 = asuint(asfloat(heap_srv_raw(_1907).Load<uint>(shifted(_1907, (min(_1897, 2147483584u) >> 2u) * 4 + 0))));
                    uint _1921 = asuint(asfloat(heap_srv_raw(_1907).Load<uint>(shifted(_1907, (min((_1897 + 4u), 2147483584u) >> 2u) * 4 + 0))));
                    uint _1953 = min((((_112 + 1344u) >> 5u) << 2u), 2147483584u);
                    uint _1966 = min((((_112 + 224u) >> 5u) << 2u), 2147483584u);
                    uint _1979 = min(asuint(asfloat(_54.Load<uint>((min((((_112 + 320u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
                    float2 _1983 = spvUnpackHalf2x16(asuint(asfloat(heap_srv_raw(_1849).Load<uint>(shifted(_1849, (min(_1842, 2147483584u) >> 2u) * 4 + 0)))) & 65535u);
                    float _1984 = _1983.x;
                    float _2002 = 0.5f * _909;
                    uint _2006 = asuint(heap_buf(min(asuint(asfloat(_54.Load<uint>((min((((_112 + 1312u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(min(((((_316 << 13u) & 114688u) | (16256u & (uint(_667) << 7u))) | (127u & uint(_674))), 134217727u)).x);
                    uint _2012 = asuint(asfloat(heap_srv_raw(_1907).Load<uint>(shifted(_1907, (min((_215 + 128u), 2147483584u) >> 2u) * 4 + 0))));
                    bool _2018 = 1u == (3u & _500);
                    float _2019 = 0.004999999888241291046142578125f * _2002;
                    float _2021 = _2019 + 0.0f;
                    float _2031 = 0.5f + float(_2006 & 255u);
                    float _2032 = 0.5f + float((_2006 >> 8u) & 255u);
                    float _2033 = 0.5f + float((_2006 >> 16u) & 255u);
                    float _2034 = 0.00390625f * _2031;
                    float _2036 = 0.00390625f * _2032;
                    float _2037 = 0.00390625f * _2033;
                    uint _2038 = _2018 ? 0u : asuint(_2021);
                    uint _2077;
                    if (65535u != _704)
                    {
                        uint _2047 = min(asuint(asfloat(_54.Load<uint>((_1953 >> 2u) * 4 + 0))), 999999u);
                        uint _2063 = min(asuint(asfloat(_54.Load<uint>((_1966 >> 2u) * 4 + 0))), 999999u);
                        float _2074 = 0.0039215688593685626983642578125f * float((asuint(asfloat(heap_srv_raw(_2063).Load<uint>(shifted(_2063, (min((((asuint(asfloat(heap_srv_raw(_2047).Load<uint>((min(((_704 * 48u) + 12u), 2147483584u) >> 2u) * 4 + 0))) >> 16u) * 32u) + 24u), 2147483584u) >> 2u) * 4 + 0)))) >> 24u) & 255u);
                        _2077 = asuint(_2074);
                    }
                    else
                    {
                        _2077 = 0u;
                    }
                    float _2079 = _1055 * asfloat(_1787);
                    float _2080 = asfloat(_1791);
                    float2 _2083 = spvUnpackHalf2x16(_1914 & 65535u);
                    float _2084 = _2083.x;
                    uint _2085 = ((_1921 << 5u) & 4292870144u) | (_1863 & 2097151u);
                    uint _2086 = ((((_1863 >> 23u) & 1u) != 0u) ? 2147483648u : 0u) | ((asuint(asfloat(heap_srv_raw(_1907).Load<uint>(shifted(_1907, (min((_215 + 140u), 2147483584u) >> 2u) * 4 + 0)))) >> 3u) & 2097151u);
                    float _2088 = _1054 * asfloat(_1786);
                    float _2089 = _2088 + _2079;
                    float2 _2091 = spvUnpackHalf2x16(_1921 & 65535u);
                    float _2092 = _2091.x;
                    float2 _2094 = spvUnpackHalf2x16(_2012 & 65535u);
                    float _2095 = _2094.x;
                    uint _2096 = asuint(_2095);
                    float _2098 = _1056 * asfloat(_1785);
                    float _2099 = _2098 + _2089;
                    float _2108 = (((1008981770u | _2096) & 2147483647u) == 0u) ? asfloat(1008981770u & _2096) : max(0.00999999977648258209228515625f, _2095);
                    float _2109 = _2099 * _2099;
                    float _2112 = (-0.0f) - _2109;
                    float _2113 = _2112 * _2109;
                    float _2114 = _2113 + 1.0f;
                    float _2125 = asfloat(((0.0f < _2080) && ((0u == (3104u & _1783)) && (5u != _1034))) ? 1000593162u : 981668463u);
                    float _2126 = _2037 * _2125;
                    float _2127 = _2126 + _2125;
                    float _2128 = clamp(_2114, 0.0f, 1.0f) * _2127;
                    uint _2129 = asuint(_2128);
                    float _2137 = (((_2129 | _2038) & 2147483647u) == 0u) ? asfloat(_2129 & _2038) : max(_2128, asfloat(_2038));
                    float2 _2145 = spvUnpackHalf2x16((_2012 >> 16u) & 65535u);
                    float _2146 = _2145.x;
                    uint _2147 = asuint(_2146);
                    uint _2150 = 1028443341u | asuint(_2137);
                    float2 _2158 = spvUnpackHalf2x16((_1886 >> 16u) & 65535u);
                    float _2159 = _2158.x;
                    float _2162 = (((_2150 & 2147483647u) == 0u) ? asfloat(_2150) : min(0.0500000007450580596923828125f, _2137)) + asfloat(((1u == (1u & (_630 >> 7u))) ? _1041 : (_1041 && (75.0f < _909))) ? 1042200658u : 0u);
                    uint _2163 = asuint(_2162);
                    float2 _2165 = spvUnpackHalf2x16((_1914 >> 16u) & 65535u);
                    float _2166 = _2165.x;
                    float2 _2168 = spvUnpackHalf2x16(_1893 & 65535u);
                    float _2169 = _2168.x;
                    float _2176 = (((1008981770u | _2147) & 2147483647u) == 0u) ? asfloat(1008981770u & _2147) : max(0.00999999977648258209228515625f, _2146);
                    uint _2177 = _1893 >> 30u;
                    float _2187 = (((_2163 | _2077) & 2147483647u) == 0u) ? asfloat(_2163 & _2077) : max(_2162, asfloat(_2077));
                    uint _2188 = asuint(_2187);
                    float _2189 = _2166 * _2166;
                    float2 _2191 = spvUnpackHalf2x16(_1886 & 65535u);
                    float _2192 = _2191.x;
                    float _2193 = _2159 * _2159;
                    float _2194 = asfloat(_1837 ? _1786 : _1830);
                    float _2195 = _2194 * _2187;
                    float _2196 = _2195 + _924;
                    uint _2197 = asuint(_2196);
                    float _2198 = _2084 * _2084;
                    float _2199 = _2198 + _2189;
                    float _2200 = asfloat(_1837 ? _1787 : _1828);
                    float _2201 = _2200 * _2187;
                    float _2202 = _2201 + _930;
                    uint _2203 = asuint(_2202);
                    float _2204 = _2192 * _2192;
                    float _2205 = _2204 + _2193;
                    float _2206 = asfloat(_1837 ? _1785 : _1829);
                    float _2207 = _2206 * _2187;
                    float _2208 = _2207 + _926;
                    uint _2209 = asuint(_2208);
                    float _2210 = _2092 * _2092;
                    float _2211 = _2210 + _2199;
                    float _2212 = _2169 * _2169;
                    float _2213 = _2212 + _2205;
                    float _2214 = rsqrt(_2211);
                    float _2215 = rsqrt(_2213);
                    float _2216 = _2092 * _2214;
                    float _2217 = _2166 * _2214;
                    float _2218 = _2192 * _2215;
                    uint _2219 = asuint(_2218);
                    float _2220 = _2169 * _2215;
                    float _2221 = _2084 * _2214;
                    float _2222 = _2159 * _2215;
                    float _2223 = _2218 * _2216;
                    float _2224 = _2220 * _2217;
                    float _2225 = _2222 * _2221;
                    float _2226 = (-0.0f) - _2223;
                    float _2227 = _2220 * _2221;
                    float _2228 = _2227 + _2226;
                    float _2229 = (-0.0f) - _2224;
                    float _2230 = _2222 * _2216;
                    float _2231 = _2230 + _2229;
                    float _2232 = (-0.0f) - _2225;
                    float _2233 = _2218 * _2217;
                    float _2234 = _2233 + _2232;
                    uint _2668;
                    uint _2669;
                    uint _2670;
                    if (_2177 != 0u)
                    {
                        uint _19430;
                        uint _19433;
                        uint _19436;
                        if (_2177 != 3u)
                        {
                            uint _19429;
                            uint _19432;
                            uint _19435;
                            if (_2177 != 1u)
                            {
                                uint _19428;
                                uint _19431;
                                uint _19434;
                                if (_2177 != 2u)
                                {
                                    _19428 = 0u;
                                    _19431 = 0u;
                                    _19434 = 0u;
                                }
                                else
                                {
                                    float _2513 = 0.5f * _2176;
                                    float _2514 = (-0.0f) - _2513;
                                    float _2515 = _2514 * _2222;
                                    float _2516 = _2515 + _294;
                                    float _2517 = _2514 * _2218;
                                    float _2518 = _2517 + _288;
                                    float _2519 = _2514 * _2220;
                                    float _2520 = _2519 + _300;
                                    float _2521 = _2516 - _2202;
                                    float _2523 = _2518 - _2196;
                                    float _2524 = _2520 - _2208;
                                    float _2525 = _2521 * _2521;
                                    float _2526 = _2222 * _2521;
                                    float _2527 = _2523 * _2523;
                                    float _2528 = _2527 + _2525;
                                    float _2529 = _2218 * _2523;
                                    float _2530 = _2529 + _2526;
                                    float _2531 = _2524 * _2524;
                                    float _2532 = _2531 + _2528;
                                    float _2533 = _2220 * _2524;
                                    float _2534 = _2533 + _2530;
                                    float _2535 = (-0.0f) - _2534;
                                    float _2536 = _2535 * _2534;
                                    float _2537 = _2536 + _2532;
                                    float _2538 = _2176 + _2534;
                                    float _2540 = rsqrt(_2537);
                                    float _2541 = _2538 * _2538;
                                    float _2542 = _2541 + _2537;
                                    float _2543 = _2534 * rsqrt(_2532);
                                    float _2545 = (-0.0f) - _2543;
                                    float _2546 = _2538 * rsqrt(_2542);
                                    float _2547 = _2546 + _2545;
                                    float _2548 = (-0.0f) - _2222;
                                    float _2549 = _2548 * _2534;
                                    float _2550 = _2549 + _2521;
                                    float _2551 = (-0.0f) - _2218;
                                    float _2552 = _2551 * _2534;
                                    float _2553 = _2552 + _2523;
                                    float _2554 = (-0.0f) - _2220;
                                    float _2555 = _2554 * _2534;
                                    float _2556 = _2555 + _2524;
                                    float _2557 = _2034 * _2547;
                                    float _2558 = _2557 + _2543;
                                    float _2559 = _2540 * _2550;
                                    float _2560 = _2540 * _2553;
                                    float _2561 = _2540 * _2556;
                                    float _2562 = (-0.0f) - _2558;
                                    float _2563 = _2562 * _2558;
                                    float _2564 = _2563 + 1.0f;
                                    float _2565 = _2218 * _2558;
                                    float _2566 = _2220 * _2558;
                                    float _2567 = sqrt(_2564);
                                    float _2568 = _2222 * _2558;
                                    float _2569 = _2559 * _2567;
                                    float _2570 = _2569 + _2568;
                                    float _2571 = _2560 * _2567;
                                    float _2572 = _2571 + _2565;
                                    float _2573 = _2561 * _2567;
                                    float _2574 = _2573 + _2566;
                                    float _2575 = _2570 * _2222;
                                    float _2576 = (-0.0f) - _2572;
                                    float _2577 = (-0.0f) - _2575;
                                    float _2578 = _2576 * _2218;
                                    float _2579 = _2578 + _2577;
                                    float _2580 = (-0.0f) - _2574;
                                    float _2581 = _2580 * _2220;
                                    float _2582 = _2581 + _2579;
                                    float _2583 = (-0.0f) - _2570;
                                    float _2584 = _2548 * _2582;
                                    float _2585 = _2584 + _2583;
                                    float _2586 = _2551 * _2582;
                                    float _2587 = _2586 + _2576;
                                    float _2588 = _2554 * _2582;
                                    float _2589 = _2588 + _2580;
                                    float _2590 = _2585 * _2585;
                                    float _2591 = _2587 * _2587;
                                    float _2592 = _2591 + _2590;
                                    float _2593 = _2589 * _2589;
                                    float _2594 = _2593 + _2592;
                                    float _2595 = rsqrt(_2594);
                                    float _2596 = _2595 * _2585;
                                    float _2597 = _2595 * _2587;
                                    float _2598 = _2595 * _2589;
                                    float _2599 = _2596 * _2570;
                                    float _2600 = _2597 * _2572;
                                    float _2601 = _2600 + _2599;
                                    float _2602 = _2598 * _2574;
                                    float _2603 = _2602 + _2601;
                                    bool _2606 = 9.9999997473787516355514526367188e-05f < abs(_2603);
                                    uint _2623;
                                    uint _2624;
                                    if (_2606)
                                    {
                                        float _2607 = _2108 * _2596;
                                        float _2608 = _2607 + _2521;
                                        float _2609 = _2108 * _2597;
                                        float _2610 = _2609 + _2523;
                                        float _2611 = _2108 * _2598;
                                        float _2612 = _2611 + _2524;
                                        float _2613 = _2608 * _2596;
                                        float _2614 = 1.0f / _2603;
                                        float _2615 = _2610 * _2597;
                                        float _2616 = _2615 + _2613;
                                        float _2617 = _2612 * _2598;
                                        float _2618 = _2617 + _2616;
                                        float _2619 = _2618 * _2614;
                                        _2623 = uint(!(0.0f <= _2619));
                                        _2624 = asuint(_2619);
                                    }
                                    else
                                    {
                                        _2623 = asuint(_2521);
                                        _2624 = asuint(_2603);
                                    }
                                    float _2629 = _2220 * _2572;
                                    float _2630 = _2222 * _2574;
                                    float _2631 = _2218 * _2570;
                                    float _2632 = _2036 * 2.0f;
                                    float _2633 = _2632 + (-1.0f);
                                    float _2634 = (-0.0f) - _2629;
                                    float _2635 = _2218 * _2574;
                                    float _2636 = _2635 + _2634;
                                    float _2637 = (-0.0f) - _2630;
                                    float _2638 = _2220 * _2570;
                                    float _2639 = _2638 + _2637;
                                    float _2640 = (-0.0f) - _2631;
                                    float _2641 = _2222 * _2572;
                                    float _2642 = _2641 + _2640;
                                    float _2643 = _2636 * _2636;
                                    float _2644 = _2639 * _2639;
                                    float _2645 = _2644 + _2643;
                                    float _2646 = _2642 * _2642;
                                    float _2647 = _2646 + _2645;
                                    float _2648 = rsqrt(_2647);
                                    float _2649 = _2639 * _2648;
                                    float _2650 = _2642 * _2648;
                                    float _2651 = _2636 * _2648;
                                    float _2652 = _2633 * _2649;
                                    float _2653 = _2633 * _2650;
                                    float _2654 = _2633 * _2651;
                                    float _2655 = _2108 * _2652;
                                    float _2656 = _2108 * _2653;
                                    float _2657 = _2108 * _2654;
                                    float _2658 = asfloat((0u != ((!_2606) ? 1u : _2623)) ? 3212836864u : _2624);
                                    float _2659 = _2572 * _2658;
                                    float _2660 = _2659 + _2655;
                                    float _2662 = _2574 * _2658;
                                    float _2663 = _2662 + _2656;
                                    float _2665 = _2570 * _2658;
                                    float _2666 = _2665 + _2657;
                                    _19428 = asuint(_2660);
                                    _19431 = asuint(_2666);
                                    _19434 = asuint(_2663);
                                }
                                _19429 = _19428;
                                _19432 = _19431;
                                _19435 = _19434;
                            }
                            else
                            {
                                float _2436 = _2034 * 2.0f;
                                float _2437 = _2436 + (-1.0f);
                                uint _2438 = asuint(_2437);
                                float _2439 = _2036 * 2.0f;
                                float _2440 = _2439 + (-1.0f);
                                bool _2444 = abs(_2437) > abs(_2440);
                                float _2445 = 1.0f / _2437;
                                float _2449 = _2440 * asfloat(_2444 ? asuint(_2445) : _2219);
                                uint _2451 = _2444 ? asuint(_2449) : asuint(_2440);
                                float _2452 = asfloat(_2451);
                                float _2453 = 0.785398185253143310546875f * _2452;
                                uint _2455 = _2444 ? asuint(_2453) : _2219;
                                bool _2456 = !_2444;
                                float _2457 = 1.0f / _2452;
                                float _2461 = _2437 * asfloat(_2456 ? asuint(_2457) : _2455);
                                float _2465 = asfloat(_2456 ? asuint(_2461) : _2438) * (-0.785398185253143310546875f);
                                float _2466 = _2465 + 1.57079637050628662109375f;
                                float _2470 = asfloat(_2456 ? asuint(_2466) : _2455);
                                float _2471 = 0.15915493667125701904296875f * _2470;
                                float _2473 = (-0.0f) - trunc(_2471);
                                float _2474 = _2470 * 0.15915493667125701904296875f;
                                float _2475 = _2474 + _2473;
                                float _2477 = _2475 - round(_2475);
                                float _2479 = (_2475 == 0.0f) ? _2475 : _2477;
                                float _2480 = _2479 * 6.283185482025146484375f;
                                float _2482 = abs(_2479);
                                float _2488 = asfloat(_2456 ? _2451 : _2438);
                                float _2489 = _2488 * ((_2482 == 0.5f) ? 0.0f : sin(_2480));
                                float _2490 = _2488 * ((_2482 == 0.25f) ? 0.0f : cos(_2480));
                                float _2491 = _2231 * _2489;
                                float _2492 = _2228 * _2489;
                                float _2493 = _2234 * _2489;
                                float _2494 = _2221 * _2490;
                                float _2495 = _2494 + _2491;
                                float _2496 = _2217 * _2490;
                                float _2497 = _2496 + _2492;
                                float _2498 = _2216 * _2490;
                                float _2499 = _2498 + _2493;
                                float _2500 = _2108 * _2495;
                                float _2501 = _2500 + _288;
                                float _2502 = _2108 * _2497;
                                float _2503 = _2502 + _294;
                                float _2504 = _2108 * _2499;
                                float _2505 = _2504 + _300;
                                float _2506 = _2501 - _2196;
                                float _2508 = _2503 - _2202;
                                float _2510 = _2505 - _2208;
                                _19429 = asuint(_2506);
                                _19432 = asuint(_2508);
                                _19435 = asuint(_2510);
                            }
                            _19430 = _19429;
                            _19433 = _19432;
                            _19436 = _19435;
                        }
                        else
                        {
                            float _2407 = _2034 * 2.0f;
                            float _2408 = _2407 + (-1.0f);
                            float _2409 = _2036 * 2.0f;
                            float _2410 = _2409 + (-1.0f);
                            float _2411 = _2408 * _2221;
                            float _2412 = _2408 * _2217;
                            float _2413 = _2408 * _2216;
                            float _2414 = _2410 * _2231;
                            float _2415 = _2410 * _2228;
                            float _2416 = _2108 * _2411;
                            float _2417 = _2416 + _288;
                            float _2418 = _2108 * _2412;
                            float _2419 = _2418 + _294;
                            float _2420 = _2410 * _2234;
                            float _2421 = _2108 * _2413;
                            float _2422 = _2421 + _300;
                            float _2423 = _2176 * _2414;
                            float _2424 = _2423 + _2417;
                            float _2425 = _2176 * _2415;
                            float _2426 = _2425 + _2419;
                            float _2427 = _2176 * _2420;
                            float _2428 = _2427 + _2422;
                            float _2429 = _2424 - _2196;
                            float _2431 = _2426 - _2202;
                            float _2433 = _2428 - _2208;
                            _19430 = asuint(_2429);
                            _19433 = asuint(_2431);
                            _19436 = asuint(_2433);
                        }
                        _2668 = _19430;
                        _2669 = _19433;
                        _2670 = _19436;
                    }
                    else
                    {
                        float _2235 = _294 - _2202;
                        float _2236 = _288 - _2196;
                        float _2237 = _300 - _2208;
                        float _2238 = _2108 * _2108;
                        float _2239 = _2235 * _2235;
                        float _2240 = _2236 * _2236;
                        float _2241 = _2240 + _2239;
                        float _2242 = _2237 * _2237;
                        float _2243 = _2242 + _2241;
                        uint _2244 = asuint(_2243);
                        float _2245 = sqrt(_2243);
                        float _2255 = 1.0f / ((((953267991u | _2244) & 2147483647u) == 0u) ? asfloat(953267991u & _2244) : max(9.9999997473787516355514526367188e-05f, _2243));
                        float _2256 = 1.0f / _2245;
                        float _2257 = _2237 * _2256;
                        float _2258 = _2236 * _2256;
                        float _2259 = _2235 * _2256;
                        bool _2261 = 0.9900000095367431640625f > abs(_2257);
                        float _2265 = asfloat(_2261 ? 0u : 1065353216u);
                        float _2266 = _2257 * _2265;
                        float _2267 = asfloat(_2261 ? 1065353216u : 0u);
                        float _2268 = _2259 * _2267;
                        float _2269 = (-0.0f) - _2266;
                        float _2270 = _2258 * _2267;
                        float _2271 = _2270 + _2269;
                        float _2272 = (-0.0f) * _2258;
                        float _2273 = (-0.0f) - _2268;
                        float _2274 = _2257 * 0.0f;
                        float _2275 = _2274 + _2273;
                        float _2276 = _2271 * _2271;
                        float _2277 = _2259 * _2265;
                        float _2278 = _2277 + _2272;
                        float _2279 = _2275 * _2275;
                        float _2280 = _2279 + _2276;
                        float _2281 = _2278 * _2278;
                        float _2282 = _2281 + _2280;
                        float _2283 = rsqrt(_2282);
                        float _2284 = _2238 * _2255;
                        float _2285 = sqrt(_2284);
                        float _2286 = _2036 * 2.0f;
                        float _2287 = _2286 + (-1.0f);
                        float _2289 = _2283 * _2275;
                        float _2290 = _2283 * _2278;
                        float _2291 = _2283 * _2271;
                        float _2292 = _2034 * 2.0f;
                        float _2293 = _2292 + (-1.0f);
                        uint _2294 = asuint(_2293);
                        float _2295 = _2259 * _2289;
                        float _2296 = _2258 * _2290;
                        uint _2297 = asuint(_2296);
                        float _2298 = _2257 * _2291;
                        float _2299 = (-0.0f) - _2295;
                        float _2300 = _2258 * _2291;
                        float _2301 = _2300 + _2299;
                        float _2302 = (-0.0f) - _2298;
                        float _2303 = _2259 * _2290;
                        float _2304 = _2303 + _2302;
                        float _2305 = (-0.0f) - _2296;
                        float _2306 = _2257 * _2289;
                        float _2307 = _2306 + _2305;
                        bool _2310 = abs(_2293) > abs(_2287);
                        float _2311 = 1.0f / _2293;
                        float _2315 = _2287 * asfloat(_2310 ? asuint(_2311) : _2297);
                        uint _2317 = _2310 ? asuint(_2315) : asuint(_2287);
                        float _2318 = asfloat(_2317);
                        float _2319 = 0.785398185253143310546875f * _2318;
                        uint _2322 = _2310 ? asuint(_2319) : _2297;
                        bool _2323 = !_2310;
                        float _2324 = 1.0f / _2318;
                        float _2328 = _2293 * asfloat(_2323 ? asuint(_2324) : _2322);
                        float _2332 = asfloat(_2323 ? asuint(_2328) : _2294) * (-0.785398185253143310546875f);
                        float _2334 = _2332 + 1.57079637050628662109375f;
                        float _2339 = asfloat(_2323 ? asuint(_2334) : _2322);
                        float _2340 = 0.15915493667125701904296875f * _2339;
                        float _2343 = (-0.0f) - trunc(_2340);
                        float _2344 = _2339 * 0.15915493667125701904296875f;
                        float _2345 = _2344 + _2343;
                        float _2347 = _2345 - round(_2345);
                        float _2349 = (_2345 == 0.0f) ? _2345 : _2347;
                        float _2350 = _2349 * 6.283185482025146484375f;
                        float _2353 = abs(_2349);
                        float _2360 = asfloat(_2323 ? _2317 : _2294);
                        float _2361 = _2360 * ((_2353 == 0.5f) ? 0.0f : sin(_2350));
                        float _2362 = _2360 * ((_2353 == 0.25f) ? 0.0f : cos(_2350));
                        float _2363 = _2285 * _2361;
                        float _2364 = _2285 * _2362;
                        float _2365 = _2363 * _2363;
                        float _2366 = _2364 * _2364;
                        float _2367 = _2366 + _2365;
                        float _2368 = 1.0f - _2367;
                        float _2369 = sqrt(_2368);
                        float _2370 = _2259 * _2369;
                        float _2371 = _2258 * _2369;
                        float _2372 = _2257 * _2369;
                        float _2373 = _2291 * _2364;
                        float _2374 = _2373 + _2370;
                        float _2375 = _2289 * _2364;
                        float _2376 = _2375 + _2371;
                        float _2377 = _2290 * _2364;
                        float _2378 = _2377 + _2372;
                        float _2379 = _2307 * _2363;
                        float _2380 = _2379 + _2374;
                        float _2381 = _2304 * _2363;
                        float _2382 = _2381 + _2376;
                        float _2383 = _2301 * _2363;
                        float _2384 = _2383 + _2378;
                        float _2385 = _2380 * _2259;
                        float _2386 = _2382 * _2258;
                        float _2387 = _2386 + _2385;
                        float _2388 = _2384 * _2257;
                        float _2389 = _2388 + _2387;
                        uint _2390 = asuint(_2389);
                        float _2398 = 1.0f / ((((953267991u | _2390) & 2147483647u) == 0u) ? asfloat(953267991u & _2390) : max(9.9999997473787516355514526367188e-05f, _2389));
                        float _2399 = _2245 * _2398;
                        float _2400 = _2382 * _2399;
                        float _2402 = _2380 * _2399;
                        float _2404 = _2384 * _2399;
                        _2668 = asuint(_2400);
                        _2669 = asuint(_2402);
                        _2670 = asuint(_2404);
                    }
                    float _2671 = _294 - _930;
                    float _2672 = _288 - _924;
                    float _2673 = _300 - _926;
                    float _2675 = abs(asfloat(_1784));
                    uint _2678 = asuint(_2675) | asuint(_669);
                    float _2683 = _2671 * _2671;
                    float _2690 = (((_2096 | _2147) & 2147483647u) == 0u) ? asfloat(_2096 & _2147) : max(_2095, _2146);
                    uint _2692 = asuint(_2690);
                    float _2698 = (((_2692 | 953267991u) & 2147483647u) == 0u) ? asfloat(_2692 & 953267991u) : max(_2690, 9.9999997473787516355514526367188e-05f);
                    float _2701 = 3.0f * (((_2678 & 2147483647u) == 0u) ? asfloat(_2678) : min(_2675, _669));
                    float _2705 = _2672 * _2672;
                    float _2706 = _2705 + _2683;
                    float _2707 = asfloat(_2669);
                    float _2708 = _2707 * _2707;
                    float _2709 = 0.001000000047497451305389404296875f * _2037;
                    float _2711 = _2709 + 0.001000000047497451305389404296875f;
                    float _2713 = _2673 * _2673;
                    float _2714 = _2713 + _2706;
                    float _2715 = asfloat(_2668);
                    float _2716 = _2715 * _2715;
                    float _2717 = _2716 + _2708;
                    float _2719 = asfloat(_2670);
                    float _2720 = _2719 * _2719;
                    float _2721 = _2720 + _2717;
                    float _2722 = rsqrt(_2721);
                    float _2723 = 1.0f / sqrt(_2714);
                    float _2724 = sqrt(_2721);
                    float _2725 = _2715 * _2722;
                    float _2727 = _2707 * _2722;
                    float _2729 = _2719 * _2722;
                    float _2731 = _2698 * _2723;
                    uint _2836;
                    uint _2837;
                    uint _2838;
                    uint _2839;
                    if (_1833 || (!(0.0f < _2080)))
                    {
                        _2836 = _2197;
                        _2837 = _2203;
                        _2838 = _2209;
                        _2839 = _2188;
                    }
                    else
                    {
                        float _2733 = _2200 * _2727;
                        float _2734 = _2194 * _2725;
                        float _2735 = _2734 + _2733;
                        float _2736 = _2206 * _2729;
                        float _2737 = _2736 + _2735;
                        uint _19421;
                        uint _19423;
                        uint _19425;
                        uint _19427;
                        if (0.0f > _2737)
                        {
                            uint _2775;
                            if (0u == _1034)
                            {
                                uint _2747 = min(asuint(asfloat(_54.Load<uint>((_1953 >> 2u) * 4 + 0))), 999999u);
                                uint _2763 = min(asuint(asfloat(_54.Load<uint>((_1966 >> 2u) * 4 + 0))), 999999u);
                                _2775 = (1u == (1u & (asuint(asfloat(heap_srv_raw(_2763).Load<uint>(shifted(_2763, (min((((asuint(asfloat(heap_srv_raw(_2747).Load<uint>((min(((_704 * 48u) + 12u), 2147483584u) >> 2u) * 4 + 0))) >> 16u) * 32u) + 24u), 2147483584u) >> 2u) * 4 + 0)))) >> 20u))) ? 4294967295u : 0u;
                            }
                            else
                            {
                                _2775 = 0u;
                            }
                            uint _19420;
                            uint _19422;
                            uint _19424;
                            uint _19426;
                            if (4294967295u == _2775)
                            {
                                _19420 = _2197;
                                _19422 = _2203;
                                _19424 = _2209;
                                _19426 = _2188;
                            }
                            else
                            {
                                uint _2820;
                                if (0u != _1831)
                                {
                                    uint _2791 = min(asuint(asfloat(_54.Load<uint>((min((((_112 + 1440u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
                                    float _2792 = 1.0f - _2080;
                                    uint _2794 = _1831 * 48u;
                                    float _2807 = asfloat(heap_srv_raw(_2791).Load<uint>(shifted(_2791, (min((_2794 + 40u), 2147483584u) >> 2u) * 4 + 0)));
                                    float _2814 = asfloat(heap_srv_raw(_2791).Load<uint>(shifted(_2791, (min((_2794 + 36u), 2147483584u) >> 2u) * 4 + 0))) * log2(_2792);
                                    float _2815 = asfloat(heap_srv_raw(_2791).Load<uint>(shifted(_2791, (min((_2794 + 44u), 2147483584u) >> 2u) * 4 + 0))) - _2807;
                                    float _2817 = exp2(_2814) * _2815;
                                    float _2818 = _2817 + _2807;
                                    _2820 = asuint(_2818);
                                }
                                else
                                {
                                    _2820 = _2018 ? 1022739087u : 1036831949u;
                                }
                                float _2821 = (-0.0f) - _2194;
                                float _2822 = asfloat(_2820);
                                float _2823 = _2821 * _2822;
                                float _2824 = _2823 + _924;
                                float _2826 = (-0.0f) - _2200;
                                float _2827 = _2826 * _2822;
                                float _2828 = _2827 + _930;
                                float _2830 = (-0.0f) - _2206;
                                float _2831 = _2830 * _2822;
                                float _2832 = _2831 + _926;
                                float _2834 = 0.0f - _2822;
                                _19420 = asuint(_2824);
                                _19422 = asuint(_2828);
                                _19424 = asuint(_2832);
                                _19426 = asuint(_2834);
                            }
                            _19421 = _19420;
                            _19423 = _19422;
                            _19425 = _19424;
                            _19427 = _19426;
                        }
                        else
                        {
                            _19421 = _2197;
                            _19423 = _2203;
                            _19425 = _2209;
                            _19427 = _2188;
                        }
                        _2836 = _19421;
                        _2837 = _19423;
                        _2838 = _19425;
                        _2839 = _19427;
                    }
                    float _2840 = _2724 - _1984;
                    float _2845 = _2840 - asfloat(heap_srv_raw(_1979).Load<uint>(shifted(_1979, (min(((_209 << 3u) | 4u), 2147483584u) >> 2u) * 4 + 0)));
                    uint _2865;
                    if ((_1893 & 3221225472u) != 1073741824u)
                    {
                        _2865 = 0u;
                    }
                    else
                    {
                        uint _2852 = min(asuint(asfloat(_54.Load<uint>((_165 >> 2u) * 4 + 0))), 999999u);
                        float _2863 = 0.0039215688593685626983642578125f * float((asuint(asfloat(heap_srv_raw(_2852).Load<uint>(shifted(_2852, (min((_215 + 64u), 2147483584u) >> 2u) * 4 + 0)))) >> 24u) & 255u);
                        _2865 = asuint(_2863);
                    }
                    float _2866 = _2727 * _2200;
                    uint _2870 = min((((_112 + 448u) >> 5u) << 2u), 2147483584u);
                    uint _2874 = min((((_112 + 640u) >> 5u) << 2u), 2147483584u);
                    float _2876 = _2845 - asfloat(_2865);
                    float _2878 = _2711 + asfloat((6u != _702) ? asuint(_2701) : 0u);
                    uint _2879 = asuint(_2878);
                    float _2880 = _2725 * _2194;
                    float _2881 = _2880 + _2866;
                    float _2883 = _2729 * _2206;
                    float _2884 = _2883 + _2881;
                    float _2886 = (-0.0f) - asfloat(_2839);
                    float _2888 = _2886 * abs(_2884);
                    float _2889 = _2888 + _2876;
                    uint _2890 = asuint(_2889);
                    uint _2899 = asuint((((_2890 | _2879) & 2147483647u) == 0u) ? asfloat(_2890 & _2879) : max(_2889, _2878));
                    uint _15216;
                    uint _15217;
                    uint _15218;
                    uint _15219;
                    uint _15220;
                    uint _15221;
                    int _18839;
                    uint _18936;
                    uint _18944;
                    uint _18952;
                    uint _18960;
                    uint _18968;
                    uint _18976;
                    uint _18990;
                    uint _19001;
                    bool _19567;
                    if ((asuint(asfloat(heap_srv_raw(_1907).Load<uint>(shifted(_1907, (min((_215 + 96u), 2147483584u) >> 2u) * 4 + 0)))) & 16777215u) == 0u)
                    {
                        // The walk of the fixed copy, replaced by a host ray query (trace_shadow_rays.hlsli); its result in
                        // the registers the code after X reads ("Live at X"). The site: console view 0x4780, root load 0x47E0, root skip 0x4804, E 0x4848, W [0x4848, 0x7220), X 0x75E0.
                        ShadowRaysPass _rpF;
                        _rpF.records = min(asuint(asfloat(_54.Load<uint>((_2874 >> 2u) * 4 + 0))), 999999u);
                        _rpF.palette = min(asuint(asfloat(_54.Load<uint>((_2870 >> 2u) * 4 + 0))), 999999u);
                        _rpF.key52 = _2085;
                        _rpF.key53 = _2086;
                        _rpF.lod_scale = _2731;
                        _rpF.zero_term = float3(asfloat(_2836), asfloat(_2837), asfloat(_2838));
                        // The pass's fixed view: root parameter 1 +0x60 on the console (0x4780), t248 on the host.
                        ShadowRaysHit _rhF = shadow_rays_trace(scene0, float3(asfloat(_2836), asfloat(_2837), asfloat(_2838)), _2878, float3(_2725, _2727, _2729), asfloat(_2899), _rpF, _74);
                        uint _14464 = asuint(_rhF.t); // t, else t max
                        uint _14466 = asuint(_rhF.i); // I
                        uint _14465 = asuint(_rhF.j); // J
                        // The committed triangle and instance pointers: after X only tested (!= 0, the kind & 4 / & 7) and
                        // used as the addresses of the structure reads, which are the committed getters below.
                        uint _14467 = _rhF.hit ? 1u : 0u;
                        uint _14469 = _rhF.hit ? 1u : 0u;
                        // The pass count, which X counts as a hit when > 0xFFFE: the candidate loop's
                        // (trace_shadow_rays.hlsli, shadow_rays_trace_at).
                        uint _14468 = _rhF.count;
                        int _19578 = -1; // the walk's normal exit
                        bool _18841 = true; // the walk's normal exit
                        uint _18935;
                        uint _18943;
                        uint _18951;
                        uint _18959;
                        uint _18967;
                        uint _18975;
                        uint _18989;
                        uint _19000;
                        uint _19011;
                        uint _19021;
                        uint _19031;
                        uint _19041;
                        uint _19051;
                        uint _19061;
                        bool _19566;
                        int _19583;
                        if (_18841)
                        {
                            bool _14471 = 65534u < _14468;
                            bool _14474 = 0u != _14467;
                            bool _14476 = 0u != (_14474 ? ((4u > (4u & _14467)) ? 1u : 2u) : 0u);
                            uint _18934;
                            uint _18942;
                            uint _18950;
                            uint _18958;
                            uint _18966;
                            uint _18974;
                            uint _18988;
                            uint _18999;
                            uint _19010;
                            uint _19020;
                            uint _19030;
                            uint _19040;
                            uint _19050;
                            uint _19060;
                            bool _19565;
                            int _19582;
                            if (_14471 ? false : (!_14476))
                            {
                                _18934 = _2668;
                                _18942 = _2669;
                                _18950 = _2670;
                                _18958 = 3296329728u;
                                _18966 = 0u;
                                _18974 = 1065353216u;
                                _18988 = _4179;
                                _18999 = _4179;
                                _19010 = _4179;
                                _19020 = _4179;
                                _19030 = _4179;
                                _19040 = _4179;
                                _19050 = _4179;
                                _19060 = _4179;
                                _19565 = false;
                                _19582 = _19578;
                            }
                            else
                            {
                                bool _14494 = 0u != _14469;
                                uint _14530 = _rhF.contribution; // instance +52 through the committed instance: CommittedInstanceContributionToHitGroupIndex
                                bool _14535 = _14494 ? (!_14474) : true;
                                bool _14537 = _14471 ? _14535 : (_14476 ? _14535 : true);
                                uint _14633;
                                if (_14537)
                                {
                                    _14633 = 0u;
                                }
                                else
                                {
                                    _14633 = _rhF.geometry; // triangle +48 >> 8 through the committed triangle: CommittedGeometryIndex
                                }
                                uint _14640 = min(asuint(asfloat(_54.Load<uint>((_160 >> 2u) * 4 + 0))), 999999u);
                                float _14649 = 0.0f + asfloat(_14464);
                                uint _14650 = asuint(_14649);
                                uint _14651 = (_14633 + (16383u & asuint(asfloat(_14530)))) * 116u;
                                uint _14658 = min(asuint(asfloat(_54.Load<uint>((_2874 >> 2u) * 4 + 0))), 999999u);
                                bool _14666 = asuint(asfloat(heap_srv_raw(_14640).Load<uint>(shifted(_14640, (min(1808u, 2147483584u) >> 2u) * 4 + 0)))) == asuint(asfloat(heap_srv_raw(_14658).Load<uint>(shifted(_14658, (min((_14651 + 8u), 2147483584u) >> 2u) * 4 + 0))));
                                bool _14667 = !_14666;
                                uint _18987;
                                uint _18998;
                                uint _19009;
                                uint _19019;
                                uint _19029;
                                uint _19039;
                                uint _19049;
                                uint _19059;
                                bool _19564;
                                int _19581;
                                if (_14471 ? _14667 : (_14476 ? _14667 : true))
                                {
                                    _18987 = _14650;
                                    _18998 = 0u;
                                    _19009 = _4179;
                                    _19019 = _4179;
                                    _19029 = _4179;
                                    _19039 = _4179;
                                    _19049 = _4179;
                                    _19059 = _4179;
                                    _19564 = true;
                                    _19581 = _19578;
                                }
                                else
                                {
                                    uint _14676 = min(asuint(asfloat(_54.Load<uint>((_2874 >> 2u) * 4 + 0))), 999999u);
                                    uint _14683 = asuint(asfloat(heap_srv_raw(_14676).Load<uint>(shifted(_14676, (min((_14651 + 88u), 2147483584u) >> 2u) * 4 + 0))));
                                    uint _14693 = _14683 >> 9u;
                                    uint _14694 = _14683 >> 18u;
                                    bool _14705 = _14666 && (1u == (1u & _14683));
                                    float _14709 = exp2(float(int((_14683 >> 27u) - 24u)));
                                    float _14713 = float(510u & _14683) * _14709;
                                    float _14714 = float(510u & _14693) * _14709;
                                    float _14716 = float(510u & _14694) * _14709;
                                    bool _14717 = _14666 && (1u == (1u & _14693));
                                    float _14723 = asfloat((_14471 ? _14705 : (_14476 && _14705)) ? 3212836864u : 1065353216u) * _14713;
                                    float _14725 = asfloat((_14471 ? _14717 : (_14476 && _14717)) ? 3212836864u : 1065353216u) * _14714;
                                    bool _14726 = _14666 && (1u == (1u & _14694));
                                    float _14731 = asfloat((_14471 ? _14726 : (_14476 && _14726)) ? 3212836864u : 1065353216u) * _14716;
                                    bool _14732 = 0u == (8u & asuint(asfloat(heap_srv_raw(_14676).Load<uint>(shifted(_14676, (min((_14651 + 4u), 2147483584u) >> 2u) * 4 + 0)))));
                                    bool _14733 = !_14732;
                                    uint _18986;
                                    uint _18997;
                                    uint _19008;
                                    uint _19018;
                                    uint _19028;
                                    uint _19038;
                                    uint _19048;
                                    uint _19058;
                                    bool _19563;
                                    int _19580;
                                    if (_14471 ? _14733 : (_14476 ? _14733 : true))
                                    {
                                        _18986 = _14650;
                                        _18997 = 1065353216u;
                                        _19008 = _4179;
                                        _19018 = _4179;
                                        _19028 = _4179;
                                        _19038 = _4179;
                                        _19048 = _4179;
                                        _19058 = _4179;
                                        _19563 = true;
                                        _19580 = _19578;
                                    }
                                    else
                                    {
                                        uint _14742 = min(asuint(asfloat(_54.Load<uint>((_2874 >> 2u) * 4 + 0))), 999999u);
                                        uint _14749 = asuint(asfloat(heap_srv_raw(_14742).Load<uint>(shifted(_14742, (min((_14651 + 20u), 2147483584u) >> 2u) * 4 + 0))));
                                        float _14750 = _14725 * _14725;
                                        float _14751 = _14723 * _14723;
                                        float _14752 = _14751 + _14750;
                                        float _14753 = _14731 * _14731;
                                        float _14754 = _14753 + _14752;
                                        bool _14758 = 0u != _14749;
                                        bool _14759 = !_14758;
                                        uint _18985;
                                        uint _18996;
                                        uint _19007;
                                        uint _19017;
                                        uint _19027;
                                        uint _19037;
                                        uint _19047;
                                        uint _19057;
                                        bool _19562;
                                        int _19579;
                                        if (_14471 ? _14759 : (_14476 ? _14759 : true))
                                        {
                                            _18985 = _14650;
                                            _18996 = asuint(clamp(sqrt(_14754), 0.0f, 1.0f));
                                            _19007 = _4179;
                                            _19017 = _4179;
                                            _19027 = _4179;
                                            _19037 = _4179;
                                            _19047 = _4179;
                                            _19057 = _4179;
                                            _19562 = true;
                                            _19579 = _19578;
                                        }
                                        else
                                        {
                                            float _14762 = asfloat(_14466);
                                            float _14763 = 1.0f - _14762;
                                            float _14765 = _14763 - asfloat(_14465);
                                            uint _14885;
                                            uint _14886;
                                            if (_14537)
                                            {
                                                _14885 = 4294967295u;
                                                _14886 = asuint(_14714);
                                            }
                                            else
                                            {
                                                uint _14767 = 7u & _14467;
                                                uint _14805 = (_14767 << 2u) + 52u;
                                                _14885 = _rhF.primitive; // triangle +52 / +56 by the pointer's kind: CommittedPrimitiveIndex
                                                _14886 = _14805;
                                            }
                                            uint _14893 = min(asuint(asfloat(_54.Load<uint>((_2874 >> 2u) * 4 + 0))), 999999u);
                                            uint _14907 = asuint(asfloat(heap_srv_raw(_14893).Load<uint>(shifted(_14893, (min((_14651 + 24u), 2147483584u) >> 2u) * 4 + 0))));
                                            uint _14908 = asuint(asfloat(heap_srv_raw(_14893).Load<uint>(shifted(_14893, (min((_14651 + 12u), 2147483584u) >> 2u) * 4 + 0)))) << 5u;
                                            bool _14909 = int(0u) > int(_14907);
                                            bool _14910 = !_14909;
                                            uint _15031;
                                            uint _15032;
                                            uint _15033;
                                            uint _15034;
                                            if (_14471 ? _14910 : (_14476 ? _14910 : true))
                                            {
                                                _15031 = _14908;
                                                _15032 = _14907;
                                                _15033 = _14885;
                                                _15034 = _14886;
                                            }
                                            else
                                            {
                                                uint _14915 = min(min((_14908 >> 5u), 606782u), 999999u);
                                                uint _14918 = min(0u, 2147483584u) >> 2u;
                                                float2 _14925 = asfloat(uint2(heap_srv_raw(NonUniformResourceIndex(_14915)).Load<uint>(shifted(_14915, _14918 * 4 + 0)), heap_srv_raw(NonUniformResourceIndex(_14915)).Load<uint>(shifted(_14915, (_14918 + 1u) * 4 + 0))));
                                                uint _14932 = ((asuint(_14925.x) << 4u) & 2097136u) | 12u;
                                                uint _14940 = asuint(asfloat(heap_srv_raw(NonUniformResourceIndex(_14915)).Load<uint>(shifted(_14915, (min(((_14885 << 2u) + _14932), 2147483584u) >> 2u) * 4 + 0))));
                                                uint _14945 = min((12u + (32752u & (_14940 >> 17u))), 2147483584u) >> 2u;
                                                float2 _14952 = asfloat(uint2(heap_srv_raw(NonUniformResourceIndex(_14915)).Load<uint>(shifted(_14915, _14945 * 4 + 0)), heap_srv_raw(NonUniformResourceIndex(_14915)).Load<uint>(shifted(_14915, (_14945 + 1u) * 4 + 0))));
                                                uint _14965 = (_14932 + (asuint(_14925.y) << 2u)) + ((((asuint(_14952.x) << 2u) & 65536u) | (65535u & asuint(_14952.y))) << 1u);
                                                uint _14967 = _14965 + (254u & (_14940 << 1u));
                                                uint _14974 = asuint(asfloat(heap_srv_raw(NonUniformResourceIndex(_14915)).Load<uint>(shifted(_14915, (min((2147483644u & _14967), 2147483584u) >> 2u) * 4 + 0))));
                                                uint _14981 = _14965 + (254u & (_14940 >> 6u));
                                                bool _14986 = _14666 && (_14732 && (_14758 && (_14909 && (1u == (1u & (_14967 >> 1u))))));
                                                uint _14996 = asuint(asfloat(heap_srv_raw(NonUniformResourceIndex(_14915)).Load<uint>(shifted(_14915, (min((2147483644u & _14981), 2147483584u) >> 2u) * 4 + 0))));
                                                uint _15003 = _14965 + (254u & (_14940 >> 13u));
                                                bool _15009 = _14666 && (_14732 && (_14758 && (_14909 && (1u == (1u & (_14981 >> 1u))))));
                                                uint _15018 = asuint(asfloat(heap_srv_raw(NonUniformResourceIndex(_14915)).Load<uint>(shifted(_14915, (min((2147483644u & _15003), 2147483584u) >> 2u) * 4 + 0))));
                                                uint _15022 = 1u & (_15003 >> 1u);
                                                bool _15027 = _14666 && (_14732 && (_14758 && (_14909 && (1u == _15022))));
                                                _15031 = _15022;
                                                _15032 = (_14471 ? _14986 : (_14476 && _14986)) ? (_14974 >> 16u) : (65535u & _14974);
                                                _15033 = (_14471 ? _15027 : (_14476 && _15027)) ? (_15018 >> 16u) : (65535u & _15018);
                                                _15034 = (_14471 ? _15009 : (_14476 && _15009)) ? (_14996 >> 16u) : (65535u & _14996);
                                            }
                                            uint _15060;
                                            uint _15061;
                                            uint _15062;
                                            if (_14471 ? _14909 : (_14476 ? _14909 : true))
                                            {
                                                _15060 = _15032;
                                                _15061 = _15033;
                                                _15062 = _15034;
                                            }
                                            else
                                            {
                                                uint _15040 = ((_15033 << 1u) + _15033) + (2147483647u & _15032);
                                                uint _15043 = min(min((_15031 >> 5u), 606782u), 999999u);
                                                _15060 = asuint(heap_buf(NonUniformResourceIndex(_15043)).Load(min(_15040, 134217727u)).x);
                                                _15061 = asuint(heap_buf(NonUniformResourceIndex(_15043)).Load(min((2u + _15040), 134217727u)).x);
                                                _15062 = asuint(heap_buf(NonUniformResourceIndex(_15043)).Load(min((1u + _15040), 134217727u)).x);
                                            }
                                            uint _15069 = min(asuint(asfloat(_54.Load<uint>((_2874 >> 2u) * 4 + 0))), 999999u);
                                            uint _15072 = min((_14651 + 28u), 2147483584u) >> 2u;
                                            float2 _15079 = asfloat(uint2(heap_srv_raw(_15069).Load<uint>(shifted(_15069, _15072 * 4 + 0)), heap_srv_raw(_15069).Load<uint>(shifted(_15069, (_15072 + 1u) * 4 + 0))));
                                            uint _15081 = asuint(_15079.x);
                                            uint _15083 = asuint(_15079.y);
                                            uint _15090 = min(min(((_14749 << 5u) >> 5u), 606782u), 999999u);
                                            uint _15096 = asuint(heap_buf(NonUniformResourceIndex(_15090)).Load(min((1u + ((_15060 + _15081) * _15083)), 134217727u)).x);
                                            uint _15099 = _15096 >> 9u;
                                            uint _15100 = _15096 >> 18u;
                                            bool _15113 = _14666 && (_14732 && (_14758 && (1u == (1u & _15096))));
                                            float _15117 = exp2(float(int((_15096 >> 27u) - 24u)));
                                            bool _15123 = _14666 && (_14732 && (_14758 && (1u == (1u & _15099))));
                                            float _15129 = _15117 * float(510u & _15096);
                                            float _15130 = _15117 * float(510u & _15099);
                                            bool _15133 = _14666 && (_14732 && (_14758 && (1u == (1u & _15100))));
                                            float _15137 = _15117 * float(510u & _15100);
                                            float _15139 = _15129 * asfloat((_14471 ? _15113 : (_14476 && _15113)) ? 3212836864u : 1065353216u);
                                            float _15141 = asfloat((_14471 ? _15123 : (_14476 && _15123)) ? 3212836864u : 1065353216u) * _15130;
                                            float _15143 = asfloat((_14471 ? _15133 : (_14476 && _15133)) ? 3212836864u : 1065353216u) * _15137;
                                            float _15144 = _14765 * _15139;
                                            float _15145 = _15144 + 0.0f;
                                            float _15146 = _14765 * _15141;
                                            float _15147 = _15146 + 0.0f;
                                            float _15149 = _14765 * _15143;
                                            float _15150 = _15149 + 0.0f;
                                            uint _15154 = asuint(heap_buf(NonUniformResourceIndex(_15090)).Load(min((1u + ((_15062 + _15081) * _15083)), 134217727u)).x);
                                            uint _15157 = _15154 >> 18u;
                                            uint _15158 = _15154 >> 9u;
                                            bool _15171 = _14666 && (_14732 && (_14758 && (1u == (1u & _15154))));
                                            float _15175 = exp2(float(int((_15154 >> 27u) - 24u)));
                                            bool _15182 = _14666 && (_14732 && (_14758 && (1u == (1u & _15158))));
                                            float _15187 = _15175 * float(510u & _15154);
                                            float _15188 = _15175 * float(510u & _15158);
                                            bool _15191 = _14666 && (_14732 && (_14758 && (1u == (1u & _15157))));
                                            float _15195 = _15175 * float(510u & _15157);
                                            float _15198 = _15187 * asfloat((_14471 ? _15171 : (_14476 && _15171)) ? 3212836864u : 1065353216u);
                                            float _15200 = asfloat((_14471 ? _15182 : (_14476 && _15182)) ? 3212836864u : 1065353216u) * _15188;
                                            float _15202 = asfloat((_14471 ? _15191 : (_14476 && _15191)) ? 3212836864u : 1065353216u) * _15195;
                                            float _15203 = _14762 * _15198;
                                            float _15204 = _15203 + _15145;
                                            float _15206 = _14762 * _15200;
                                            float _15207 = _15206 + _15147;
                                            float _15209 = _14762 * _15202;
                                            float _15210 = _15209 + _15150;
                                            _18985 = _4179;
                                            _18996 = _4179;
                                            _19007 = _14650;
                                            _19017 = asuint(_15210);
                                            _19027 = asuint(_15204);
                                            _19037 = asuint(_15207);
                                            _19047 = asuint(heap_buf(NonUniformResourceIndex(_15090)).Load(min((1u + ((_15061 + _15081) * _15083)), 134217727u)).x);
                                            _19057 = _14465;
                                            _19562 = false;
                                            _19579 = 0;
                                        }
                                        _18986 = _18985;
                                        _18997 = _18996;
                                        _19008 = _19007;
                                        _19018 = _19017;
                                        _19028 = _19027;
                                        _19038 = _19037;
                                        _19048 = _19047;
                                        _19058 = _19057;
                                        _19563 = _19562;
                                        _19580 = _19579;
                                    }
                                    _18987 = _18986;
                                    _18998 = _18997;
                                    _19009 = _19008;
                                    _19019 = _19018;
                                    _19029 = _19028;
                                    _19039 = _19038;
                                    _19049 = _19048;
                                    _19059 = _19058;
                                    _19564 = _19563;
                                    _19581 = _19580;
                                }
                                _18934 = _4179;
                                _18942 = _4179;
                                _18950 = _4179;
                                _18958 = _4179;
                                _18966 = _4179;
                                _18974 = _4179;
                                _18988 = _18987;
                                _18999 = _18998;
                                _19010 = _19009;
                                _19020 = _19019;
                                _19030 = _19029;
                                _19040 = _19039;
                                _19050 = _19049;
                                _19060 = _19059;
                                _19565 = _19564;
                                _19582 = _19581;
                            }
                            _18935 = _18934;
                            _18943 = _18942;
                            _18951 = _18950;
                            _18959 = _18958;
                            _18967 = _18966;
                            _18975 = _18974;
                            _18989 = _18988;
                            _19000 = _18999;
                            _19011 = _19010;
                            _19021 = _19020;
                            _19031 = _19030;
                            _19041 = _19040;
                            _19051 = _19050;
                            _19061 = _19060;
                            _19566 = _19565;
                            _19583 = _19582;
                        }
                        else
                        {
                            _18935 = _4179;
                            _18943 = _4179;
                            _18951 = _4179;
                            _18959 = _4179;
                            _18967 = _4179;
                            _18975 = _4179;
                            _18989 = _4179;
                            _19000 = _4179;
                            _19011 = _4179;
                            _19021 = _4179;
                            _19031 = _4179;
                            _19041 = _4179;
                            _19051 = _4179;
                            _19061 = _4179;
                            _19566 = false;
                            _19583 = _19578;
                        }
                        _18936 = _18935;
                        _18944 = _18943;
                        _18952 = _18951;
                        _18960 = _18959;
                        _18968 = _18967;
                        _18976 = _18975;
                        _18990 = _18989;
                        _19001 = _19000;
                        _15216 = _19011;
                        _15217 = _19021;
                        _15218 = _19031;
                        _15219 = _19041;
                        _15220 = _19051;
                        _15221 = _19061;
                        _19567 = _19566;
                        _18839 = _19583;
                    }
                    else
                    {
                        // The walk of the heap copy, replaced by a host ray query (trace_shadow_rays.hlsli); its result in
                        // the registers the code after X reads ("Live at X"). The site: console view 0x1CE8, root load 0x1D4C, root skip 0x1D70, E 0x1DB0, W [0x1DB0, 0x4780), X 0x7230.
                        ShadowRaysPass _rpH;
                        _rpH.records = min(asuint(asfloat(_54.Load<uint>((_2874 >> 2u) * 4 + 0))), 999999u);
                        _rpH.palette = min(asuint(asfloat(_54.Load<uint>((_2870 >> 2u) * 4 + 0))), 999999u);
                        _rpH.key52 = _2085;
                        _rpH.key53 = _2086;
                        _rpH.lod_scale = _2731;
                        _rpH.zero_term = float3(asfloat(_2836), asfloat(_2837), asfloat(_2838));
                        // The structure in the view-heap slot of light record +0x60 bits 0-23 (0x1CE8); title slot i is host
                        // slot i. Departure: a slot past the title's area (606782, where the
                        // translation clamps view slots) is not traced: the ray misses.
                        uint _rsH = asuint(asfloat(heap_srv_raw(_1907).Load<uint>(shifted(_1907, (min((_215 + 96u), 2147483584u) >> 2u) * 4 + 0)))) & 16777215u;
                        ShadowRaysHit _rhH = shadow_rays_miss(asfloat(_2899));
                        if (shows_structure(_rsH))
                        {
                            RaytracingAccelerationStructure _rsS = ResourceDescriptorHeap[_rsH];
                            _rhH = shadow_rays_trace(_rsS, float3(asfloat(_2836), asfloat(_2837), asfloat(_2838)), _2878, float3(_2725, _2727, _2729), asfloat(_2899), _rpH, _74);
                        }
                        uint _8330 = asuint(_rhH.t); // t, else t max
                        uint _8332 = asuint(_rhH.i); // I
                        uint _8331 = asuint(_rhH.j); // J
                        // The committed triangle and instance pointers: after X only tested (!= 0, the kind & 4 / & 7) and
                        // used as the addresses of the structure reads, which are the committed getters below.
                        uint _8333 = _rhH.hit ? 1u : 0u;
                        uint _8335 = _rhH.hit ? 1u : 0u;
                        // The pass count, which X counts as a hit when > 0xFFFE: the candidate loop's
                        // (trace_shadow_rays.hlsli, shadow_rays_trace_at).
                        uint _8334 = _rhH.count;
                        int _19570 = -1; // the walk's normal exit
                        bool _18860 = true; // the walk's normal exit
                        uint _18933;
                        uint _18941;
                        uint _18949;
                        uint _18957;
                        uint _18965;
                        uint _18973;
                        uint _18984;
                        uint _18995;
                        uint _19006;
                        uint _19016;
                        uint _19026;
                        uint _19036;
                        uint _19046;
                        uint _19056;
                        bool _19561;
                        int _19575;
                        if (_18860)
                        {
                            bool _8337 = 65534u < _8334;
                            bool _8341 = 0u != _8333;
                            bool _8343 = 0u != (_8341 ? ((4u > (4u & _8333)) ? 1u : 2u) : 0u);
                            uint _18932;
                            uint _18940;
                            uint _18948;
                            uint _18956;
                            uint _18964;
                            uint _18972;
                            uint _18983;
                            uint _18994;
                            uint _19005;
                            uint _19015;
                            uint _19025;
                            uint _19035;
                            uint _19045;
                            uint _19055;
                            bool _19560;
                            int _19574;
                            if (_8337 ? false : (!_8343))
                            {
                                _18932 = _2668;
                                _18940 = _2669;
                                _18948 = _2670;
                                _18956 = 3296329728u;
                                _18964 = 0u;
                                _18972 = 1065353216u;
                                _18983 = _4179;
                                _18994 = _4179;
                                _19005 = _4179;
                                _19015 = _4179;
                                _19025 = _4179;
                                _19035 = _4179;
                                _19045 = _4179;
                                _19055 = _4179;
                                _19560 = false;
                                _19574 = _19570;
                            }
                            else
                            {
                                bool _8361 = 0u != _8335;
                                uint _8397 = _rhH.contribution; // instance +52 through the committed instance: CommittedInstanceContributionToHitGroupIndex
                                bool _8402 = _8361 ? (!_8341) : true;
                                bool _8404 = _8337 ? _8402 : (_8343 ? _8402 : true);
                                uint _8500;
                                if (_8404)
                                {
                                    _8500 = 0u;
                                }
                                else
                                {
                                    _8500 = _rhH.geometry; // triangle +48 >> 8 through the committed triangle: CommittedGeometryIndex
                                }
                                uint _8507 = min(asuint(asfloat(_54.Load<uint>((_160 >> 2u) * 4 + 0))), 999999u);
                                float _8517 = 0.0f + asfloat(_8330);
                                uint _8518 = asuint(_8517);
                                uint _8519 = (_8500 + (16383u & asuint(asfloat(_8397)))) * 116u;
                                uint _8526 = min(asuint(asfloat(_54.Load<uint>((_2874 >> 2u) * 4 + 0))), 999999u);
                                bool _8534 = asuint(asfloat(heap_srv_raw(_8507).Load<uint>(shifted(_8507, (min(1808u, 2147483584u) >> 2u) * 4 + 0)))) == asuint(asfloat(heap_srv_raw(_8526).Load<uint>(shifted(_8526, (min((_8519 + 8u), 2147483584u) >> 2u) * 4 + 0))));
                                bool _8535 = !_8534;
                                uint _18982;
                                uint _18993;
                                uint _19004;
                                uint _19014;
                                uint _19024;
                                uint _19034;
                                uint _19044;
                                uint _19054;
                                bool _19559;
                                int _19573;
                                if (_8337 ? _8535 : (_8343 ? _8535 : true))
                                {
                                    _18982 = _8518;
                                    _18993 = 0u;
                                    _19004 = _4179;
                                    _19014 = _4179;
                                    _19024 = _4179;
                                    _19034 = _4179;
                                    _19044 = _4179;
                                    _19054 = _4179;
                                    _19559 = true;
                                    _19573 = _19570;
                                }
                                else
                                {
                                    uint _8545 = min(asuint(asfloat(_54.Load<uint>((_2874 >> 2u) * 4 + 0))), 999999u);
                                    uint _8552 = asuint(asfloat(heap_srv_raw(_8545).Load<uint>(shifted(_8545, (min((_8519 + 88u), 2147483584u) >> 2u) * 4 + 0))));
                                    uint _8563 = _8552 >> 9u;
                                    uint _8564 = _8552 >> 18u;
                                    bool _8575 = _8534 && (1u == (1u & _8552));
                                    float _8579 = exp2(float(int((_8552 >> 27u) - 24u)));
                                    float _8583 = float(510u & _8552) * _8579;
                                    float _8584 = float(510u & _8563) * _8579;
                                    float _8586 = float(510u & _8564) * _8579;
                                    bool _8587 = _8534 && (1u == (1u & _8563));
                                    float _8593 = asfloat((_8337 ? _8575 : (_8343 && _8575)) ? 3212836864u : 1065353216u) * _8583;
                                    float _8595 = asfloat((_8337 ? _8587 : (_8343 && _8587)) ? 3212836864u : 1065353216u) * _8584;
                                    bool _8596 = _8534 && (1u == (1u & _8564));
                                    float _8601 = asfloat((_8337 ? _8596 : (_8343 && _8596)) ? 3212836864u : 1065353216u) * _8586;
                                    bool _8602 = 0u == (8u & asuint(asfloat(heap_srv_raw(_8545).Load<uint>(shifted(_8545, (min((_8519 + 4u), 2147483584u) >> 2u) * 4 + 0)))));
                                    bool _8603 = !_8602;
                                    uint _18981;
                                    uint _18992;
                                    uint _19003;
                                    uint _19013;
                                    uint _19023;
                                    uint _19033;
                                    uint _19043;
                                    uint _19053;
                                    bool _19558;
                                    int _19572;
                                    if (_8337 ? _8603 : (_8343 ? _8603 : true))
                                    {
                                        _18981 = _8518;
                                        _18992 = 1065353216u;
                                        _19003 = _4179;
                                        _19013 = _4179;
                                        _19023 = _4179;
                                        _19033 = _4179;
                                        _19043 = _4179;
                                        _19053 = _4179;
                                        _19558 = true;
                                        _19572 = _19570;
                                    }
                                    else
                                    {
                                        uint _8612 = min(asuint(asfloat(_54.Load<uint>((_2874 >> 2u) * 4 + 0))), 999999u);
                                        uint _8619 = asuint(asfloat(heap_srv_raw(_8612).Load<uint>(shifted(_8612, (min((_8519 + 20u), 2147483584u) >> 2u) * 4 + 0))));
                                        float _8620 = _8595 * _8595;
                                        float _8621 = _8593 * _8593;
                                        float _8622 = _8621 + _8620;
                                        float _8623 = _8601 * _8601;
                                        float _8624 = _8623 + _8622;
                                        bool _8628 = 0u != _8619;
                                        bool _8629 = !_8628;
                                        uint _18980;
                                        uint _18991;
                                        uint _19002;
                                        uint _19012;
                                        uint _19022;
                                        uint _19032;
                                        uint _19042;
                                        uint _19052;
                                        bool _19557;
                                        int _19571;
                                        if (_8337 ? _8629 : (_8343 ? _8629 : true))
                                        {
                                            _18980 = _8518;
                                            _18991 = asuint(clamp(sqrt(_8624), 0.0f, 1.0f));
                                            _19002 = _4179;
                                            _19012 = _4179;
                                            _19022 = _4179;
                                            _19032 = _4179;
                                            _19042 = _4179;
                                            _19052 = _4179;
                                            _19557 = true;
                                            _19571 = _19570;
                                        }
                                        else
                                        {
                                            float _8632 = asfloat(_8332);
                                            float _8633 = 1.0f - _8632;
                                            float _8635 = _8633 - asfloat(_8331);
                                            uint _8755;
                                            uint _8756;
                                            if (_8404)
                                            {
                                                _8755 = 4294967295u;
                                                _8756 = asuint(_8584);
                                            }
                                            else
                                            {
                                                uint _8637 = 7u & _8333;
                                                uint _8675 = (_8637 << 2u) + 52u;
                                                _8755 = _rhH.primitive; // triangle +52 / +56 by the pointer's kind: CommittedPrimitiveIndex
                                                _8756 = _8675;
                                            }
                                            uint _8763 = min(asuint(asfloat(_54.Load<uint>((_2874 >> 2u) * 4 + 0))), 999999u);
                                            uint _8777 = asuint(asfloat(heap_srv_raw(_8763).Load<uint>(shifted(_8763, (min((_8519 + 24u), 2147483584u) >> 2u) * 4 + 0))));
                                            uint _8778 = asuint(asfloat(heap_srv_raw(_8763).Load<uint>(shifted(_8763, (min((_8519 + 12u), 2147483584u) >> 2u) * 4 + 0)))) << 5u;
                                            bool _8779 = int(0u) > int(_8777);
                                            bool _8780 = !_8779;
                                            uint _8901;
                                            uint _8902;
                                            uint _8903;
                                            uint _8904;
                                            if (_8337 ? _8780 : (_8343 ? _8780 : true))
                                            {
                                                _8901 = _8778;
                                                _8902 = _8777;
                                                _8903 = _8755;
                                                _8904 = _8756;
                                            }
                                            else
                                            {
                                                uint _8785 = min(min((_8778 >> 5u), 606782u), 999999u);
                                                uint _8788 = min(0u, 2147483584u) >> 2u;
                                                float2 _8795 = asfloat(uint2(heap_srv_raw(NonUniformResourceIndex(_8785)).Load<uint>(shifted(_8785, _8788 * 4 + 0)), heap_srv_raw(NonUniformResourceIndex(_8785)).Load<uint>(shifted(_8785, (_8788 + 1u) * 4 + 0))));
                                                uint _8802 = ((asuint(_8795.x) << 4u) & 2097136u) | 12u;
                                                uint _8810 = asuint(asfloat(heap_srv_raw(NonUniformResourceIndex(_8785)).Load<uint>(shifted(_8785, (min(((_8755 << 2u) + _8802), 2147483584u) >> 2u) * 4 + 0))));
                                                uint _8815 = min((12u + (32752u & (_8810 >> 17u))), 2147483584u) >> 2u;
                                                float2 _8822 = asfloat(uint2(heap_srv_raw(NonUniformResourceIndex(_8785)).Load<uint>(shifted(_8785, _8815 * 4 + 0)), heap_srv_raw(NonUniformResourceIndex(_8785)).Load<uint>(shifted(_8785, (_8815 + 1u) * 4 + 0))));
                                                uint _8835 = (_8802 + (asuint(_8795.y) << 2u)) + ((((asuint(_8822.x) << 2u) & 65536u) | (65535u & asuint(_8822.y))) << 1u);
                                                uint _8837 = _8835 + (254u & (_8810 << 1u));
                                                uint _8844 = asuint(asfloat(heap_srv_raw(NonUniformResourceIndex(_8785)).Load<uint>(shifted(_8785, (min((2147483644u & _8837), 2147483584u) >> 2u) * 4 + 0))));
                                                uint _8851 = _8835 + (254u & (_8810 >> 6u));
                                                bool _8856 = _8534 && (_8602 && (_8628 && (_8779 && (1u == (1u & (_8837 >> 1u))))));
                                                uint _8866 = asuint(asfloat(heap_srv_raw(NonUniformResourceIndex(_8785)).Load<uint>(shifted(_8785, (min((2147483644u & _8851), 2147483584u) >> 2u) * 4 + 0))));
                                                uint _8873 = _8835 + (254u & (_8810 >> 13u));
                                                bool _8879 = _8534 && (_8602 && (_8628 && (_8779 && (1u == (1u & (_8851 >> 1u))))));
                                                uint _8888 = asuint(asfloat(heap_srv_raw(NonUniformResourceIndex(_8785)).Load<uint>(shifted(_8785, (min((2147483644u & _8873), 2147483584u) >> 2u) * 4 + 0))));
                                                uint _8892 = 1u & (_8873 >> 1u);
                                                bool _8897 = _8534 && (_8602 && (_8628 && (_8779 && (1u == _8892))));
                                                _8901 = _8892;
                                                _8902 = (_8337 ? _8856 : (_8343 && _8856)) ? (_8844 >> 16u) : (65535u & _8844);
                                                _8903 = (_8337 ? _8897 : (_8343 && _8897)) ? (_8888 >> 16u) : (65535u & _8888);
                                                _8904 = (_8337 ? _8879 : (_8343 && _8879)) ? (_8866 >> 16u) : (65535u & _8866);
                                            }
                                            uint _8930;
                                            uint _8931;
                                            uint _8932;
                                            if (_8337 ? _8779 : (_8343 ? _8779 : true))
                                            {
                                                _8930 = _8902;
                                                _8931 = _8903;
                                                _8932 = _8904;
                                            }
                                            else
                                            {
                                                uint _8910 = ((_8903 << 1u) + _8903) + (2147483647u & _8902);
                                                uint _8913 = min(min((_8901 >> 5u), 606782u), 999999u);
                                                _8930 = asuint(heap_buf(NonUniformResourceIndex(_8913)).Load(min(_8910, 134217727u)).x);
                                                _8931 = asuint(heap_buf(NonUniformResourceIndex(_8913)).Load(min((2u + _8910), 134217727u)).x);
                                                _8932 = asuint(heap_buf(NonUniformResourceIndex(_8913)).Load(min((1u + _8910), 134217727u)).x);
                                            }
                                            uint _8939 = min(asuint(asfloat(_54.Load<uint>((_2874 >> 2u) * 4 + 0))), 999999u);
                                            uint _8942 = min((_8519 + 28u), 2147483584u) >> 2u;
                                            float2 _8949 = asfloat(uint2(heap_srv_raw(_8939).Load<uint>(shifted(_8939, _8942 * 4 + 0)), heap_srv_raw(_8939).Load<uint>(shifted(_8939, (_8942 + 1u) * 4 + 0))));
                                            uint _8951 = asuint(_8949.x);
                                            uint _8953 = asuint(_8949.y);
                                            uint _8960 = min(min(((_8619 << 5u) >> 5u), 606782u), 999999u);
                                            uint _8966 = asuint(heap_buf(NonUniformResourceIndex(_8960)).Load(min((1u + ((_8930 + _8951) * _8953)), 134217727u)).x);
                                            uint _8969 = _8966 >> 9u;
                                            uint _8970 = _8966 >> 18u;
                                            bool _8983 = _8534 && (_8602 && (_8628 && (1u == (1u & _8966))));
                                            float _8987 = exp2(float(int((_8966 >> 27u) - 24u)));
                                            bool _8993 = _8534 && (_8602 && (_8628 && (1u == (1u & _8969))));
                                            float _8999 = _8987 * float(510u & _8966);
                                            float _9000 = _8987 * float(510u & _8969);
                                            bool _9003 = _8534 && (_8602 && (_8628 && (1u == (1u & _8970))));
                                            float _9007 = _8987 * float(510u & _8970);
                                            float _9009 = _8999 * asfloat((_8337 ? _8983 : (_8343 && _8983)) ? 3212836864u : 1065353216u);
                                            float _9011 = asfloat((_8337 ? _8993 : (_8343 && _8993)) ? 3212836864u : 1065353216u) * _9000;
                                            float _9013 = asfloat((_8337 ? _9003 : (_8343 && _9003)) ? 3212836864u : 1065353216u) * _9007;
                                            float _9014 = _8635 * _9009;
                                            float _9015 = _9014 + 0.0f;
                                            float _9016 = _8635 * _9011;
                                            float _9017 = _9016 + 0.0f;
                                            float _9019 = _8635 * _9013;
                                            float _9020 = _9019 + 0.0f;
                                            uint _9024 = asuint(heap_buf(NonUniformResourceIndex(_8960)).Load(min((1u + ((_8932 + _8951) * _8953)), 134217727u)).x);
                                            uint _9027 = _9024 >> 18u;
                                            uint _9028 = _9024 >> 9u;
                                            bool _9041 = _8534 && (_8602 && (_8628 && (1u == (1u & _9024))));
                                            float _9045 = exp2(float(int((_9024 >> 27u) - 24u)));
                                            bool _9052 = _8534 && (_8602 && (_8628 && (1u == (1u & _9028))));
                                            float _9057 = _9045 * float(510u & _9024);
                                            float _9058 = _9045 * float(510u & _9028);
                                            bool _9061 = _8534 && (_8602 && (_8628 && (1u == (1u & _9027))));
                                            float _9065 = _9045 * float(510u & _9027);
                                            float _9068 = _9057 * asfloat((_8337 ? _9041 : (_8343 && _9041)) ? 3212836864u : 1065353216u);
                                            float _9070 = asfloat((_8337 ? _9052 : (_8343 && _9052)) ? 3212836864u : 1065353216u) * _9058;
                                            float _9072 = asfloat((_8337 ? _9061 : (_8343 && _9061)) ? 3212836864u : 1065353216u) * _9065;
                                            float _9073 = _8632 * _9068;
                                            float _9074 = _9073 + _9015;
                                            float _9076 = _8632 * _9070;
                                            float _9077 = _9076 + _9017;
                                            float _9079 = _8632 * _9072;
                                            float _9080 = _9079 + _9020;
                                            _18980 = _4179;
                                            _18991 = _4179;
                                            _19002 = _8518;
                                            _19012 = asuint(_9080);
                                            _19022 = asuint(_9074);
                                            _19032 = asuint(_9077);
                                            _19042 = asuint(heap_buf(NonUniformResourceIndex(_8960)).Load(min((1u + ((_8931 + _8951) * _8953)), 134217727u)).x);
                                            _19052 = _8331;
                                            _19557 = false;
                                            _19571 = 0;
                                        }
                                        _18981 = _18980;
                                        _18992 = _18991;
                                        _19003 = _19002;
                                        _19013 = _19012;
                                        _19023 = _19022;
                                        _19033 = _19032;
                                        _19043 = _19042;
                                        _19053 = _19052;
                                        _19558 = _19557;
                                        _19572 = _19571;
                                    }
                                    _18982 = _18981;
                                    _18993 = _18992;
                                    _19004 = _19003;
                                    _19014 = _19013;
                                    _19024 = _19023;
                                    _19034 = _19033;
                                    _19044 = _19043;
                                    _19054 = _19053;
                                    _19559 = _19558;
                                    _19573 = _19572;
                                }
                                _18932 = _4179;
                                _18940 = _4179;
                                _18948 = _4179;
                                _18956 = _4179;
                                _18964 = _4179;
                                _18972 = _4179;
                                _18983 = _18982;
                                _18994 = _18993;
                                _19005 = _19004;
                                _19015 = _19014;
                                _19025 = _19024;
                                _19035 = _19034;
                                _19045 = _19044;
                                _19055 = _19054;
                                _19560 = _19559;
                                _19574 = _19573;
                            }
                            _18933 = _18932;
                            _18941 = _18940;
                            _18949 = _18948;
                            _18957 = _18956;
                            _18965 = _18964;
                            _18973 = _18972;
                            _18984 = _18983;
                            _18995 = _18994;
                            _19006 = _19005;
                            _19016 = _19015;
                            _19026 = _19025;
                            _19036 = _19035;
                            _19046 = _19045;
                            _19056 = _19055;
                            _19561 = _19560;
                            _19575 = _19574;
                        }
                        else
                        {
                            _18933 = _4179;
                            _18941 = _4179;
                            _18949 = _4179;
                            _18957 = _4179;
                            _18965 = _4179;
                            _18973 = _4179;
                            _18984 = _4179;
                            _18995 = _4179;
                            _19006 = _4179;
                            _19016 = _4179;
                            _19026 = _4179;
                            _19036 = _4179;
                            _19046 = _4179;
                            _19056 = _4179;
                            _19561 = false;
                            _19575 = _19570;
                        }
                        _18936 = _18933;
                        _18944 = _18941;
                        _18952 = _18949;
                        _18960 = _18957;
                        _18968 = _18965;
                        _18976 = _18973;
                        _18990 = _18984;
                        _19001 = _18995;
                        _15216 = _19006;
                        _15217 = _19016;
                        _15218 = _19026;
                        _15219 = _19036;
                        _15220 = _19046;
                        _15221 = _19056;
                        _19567 = _19561;
                        _18839 = _19575;
                    }
                    uint _15270;
                    uint _15271;
                    bool _18834;
                    switch (_18839)
                    {
                        case 0:
                        {
                            uint _15223 = _15220 >> 9u;
                            uint _15225 = _15220 >> 18u;
                            float _15237 = exp2(float(int((_15220 >> 27u) - 24u)));
                            float _15242 = _15237 * float(510u & _15223);
                            float _15243 = _15237 * float(510u & _15220);
                            float _15244 = _15237 * float(510u & _15225);
                            float _15247 = asfloat((1u == (1u & _15223)) ? 3212836864u : 1065353216u) * _15242;
                            float _15249 = _15243 * asfloat((1u == (1u & _15220)) ? 3212836864u : 1065353216u);
                            float _15251 = asfloat((1u == (1u & _15225)) ? 3212836864u : 1065353216u) * _15244;
                            float _15252 = asfloat(_15221);
                            float _15254 = _15252 * _15247;
                            float _15255 = _15254 + asfloat(_15219);
                            float _15257 = _15252 * _15249;
                            float _15258 = _15257 + asfloat(_15218);
                            float _15260 = _15252 * _15251;
                            float _15261 = _15260 + asfloat(_15217);
                            float _15262 = _15255 * _15255;
                            float _15263 = _15258 * _15258;
                            float _15264 = _15263 + _15262;
                            float _15265 = _15261 * _15261;
                            float _15266 = _15265 + _15264;
                            _15270 = _15216;
                            _15271 = asuint(clamp(sqrt(_15266), 0.0f, 1.0f));
                            _18834 = true;
                            break;
                        }
                        case 1:
                        {
                            return;
                        }
                        default:
                        {
                            _15270 = _18990;
                            _15271 = _19001;
                            _18834 = _19567;
                            break;
                        }
                    }
                    uint _18937;
                    uint _18945;
                    uint _18953;
                    uint _18961;
                    uint _18969;
                    uint _18977;
                    if (_18834)
                    {
                        float _15273 = 0.0f + asfloat(_15271);
                        _18937 = _2668;
                        _18945 = _2669;
                        _18953 = _2670;
                        _18961 = _15270;
                        _18969 = asuint(_15273);
                        _18977 = 0u;
                    }
                    else
                    {
                        _18937 = _18936;
                        _18945 = _18944;
                        _18953 = _18952;
                        _18961 = _18960;
                        _18969 = _18968;
                        _18977 = _18976;
                    }
                    _18938 = _18937;
                    _18946 = _18945;
                    _18954 = _18953;
                    _18962 = _18961;
                    _18970 = _18969;
                    _18978 = _18977;
                }
                _18939 = _18938;
                _18947 = _18946;
                _18955 = _18954;
                _18963 = _18962;
                _18971 = _18970;
                _18979 = _18978;
            }
            _15279 = _18939;
            _15280 = _18947;
            _15281 = _18955;
            _15282 = _18963;
            _15283 = _18971;
            _15284 = _18979;
        }
        float _15285 = _294 - _930;
        float _15286 = _288 - _924;
        float _15287 = _300 - _926;
        uint _15288 = _215 + 128u;
        uint _15297 = min(asuint(asfloat(_54.Load<uint>((_165 >> 2u) * 4 + 0))), 999999u);
        float _15305 = _15285 * _15285;
        uint _15311 = asuint(asfloat(heap_srv_raw(_15297).Load<uint>(shifted(_15297, (min(_15288, 2147483584u) >> 2u) * 4 + 0))));
        uint4 _15328 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_119 >> 2u) * 4 + 0))), 12u));
        float _15331 = _15286 * _15286;
        float _15332 = _15331 + _15305;
        float _15333 = _15287 * _15287;
        float _15334 = _15333 + _15332;
        float2 _15338 = spvUnpackHalf2x16(_15311 & 65535u);
        float _15339 = _15338.x;
        uint _15340 = asuint(_15339);
        float2 _15342 = spvUnpackHalf2x16((_15311 >> 16u) & 65535u);
        float _15343 = _15342.x;
        uint _15344 = asuint(_15343);
        float _15345 = 1.0f / sqrt(_15334);
        float _15352 = (((_15340 | _15344) & 2147483647u) == 0u) ? asfloat(_15340 & _15344) : max(_15339, _15343);
        uint _15354 = asuint(_15352);
        float _15365 = asfloat(_15282);
        float _15366 = _15365 * _15345;
        float _15367 = ((((_15354 | 953267991u) & 2147483647u) == 0u) ? asfloat(_15354 & 953267991u) : max(_15352, 9.9999997473787516355514526367188e-05f)) * _15366;
        float _15370 = asfloat(_15328.x) * _909;
        float _15374 = ((asuint(_15367) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _15367);
        float _15375 = _15370 + _15370;
        uint _15376 = WaveReadLaneFirst(asuint(asfloat(heap_srv_raw(_15297).Load<uint>(shifted(_15297, (min(((_209 * 512u) + 108u), 2147483584u) >> 2u) * 4 + 0)))));
        float _15377 = 0.0199999995529651641845703125f * _15374;
        uint _15379 = asuint(_15377);
        float _15393 = asfloat(_15283) + asfloat((((_15376 >> 22u) & 1u) != 0u) ? asuint(spvUnpackHalf2x16(asuint(asfloat(heap_srv_raw(_15297).Load<uint>(shifted(_15297, (min((_15288 + 4u), 2147483584u) >> 2u) * 4 + 0)))) & 65535u).x) : 0u);
        uint _15415;
        if ((_15393 > _15375) && (_15393 > ((((981668463u | _15379) & 2147483647u) == 0u) ? asfloat(981668463u & _15379) : max(0.001000000047497451305389404296875f, _15377))))
        {
            _15415 = 4294967295u;
        }
        else
        {
            _15415 = (asuint(table_cbv(asuint(asfloat(_54.Load<uint>((min((((_112 + 5824u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 13u)).y != 0u) ? 4294967295u : 0u;
        }
        uint _15420 = min((((_112 + 3520u) >> 5u) << 2u), 2147483584u);
        uint4 _15422 = WaveActiveBallot(4294967295u == _15415);
        uint _15426 = uint(countbits(_15422.x) != 0u);
        bool _15428 = _15426 != 0u;
        uint _15434 = min(asuint(asfloat(_54.Load<uint>((_176 >> 2u) * 4 + 0))), 999999u);
        uint _15444 = min(asuint(asfloat(_54.Load<uint>((_165 >> 2u) * 4 + 0))), 999999u);
        heap_rwtex2d_float(_15434)[uint2(_270, _271)] = asfloat(_15428 ? 2u : 0u).x;
        uint _15460 = (asuint(asfloat(heap_srv_raw(_15444).Load<uint>(shifted(_15444, (min((_215 + 52u), 2147483584u) >> 2u) * 4 + 0)))) >> 16u) & 511u;
        bool _15465 = ((_15376 >> 21u) & 1u) != 0u;
        heap_rwtex2d_float(_15434)[uint2(_270, _271)] = asfloat(WaveReadLaneFirst(asuint(heap_rwtex2d_float(_15434)[uint2(_270, _271)].xxxx.x)) | (_306 & 16u)).x;
        uint _15469 = _15428 ? 0u : 1065353216u;
        uint _15472 = (WaveGetLaneIndex() & 3u) << 1u;
        uint _15476 = WaveGetLaneIndex() & 4294967292u;
        uint _15477 = _15476 | ((177u >> _15472) & 3u);
        uint _15478 = WaveReadLaneAt(_15284, _15477);
        uint _15480 = WaveReadLaneAt(_15469, _15477);
        uint _15483 = _15476 | ((27u >> _15472) & 3u);
        uint _15484 = WaveReadLaneAt(_15469, _15483);
        uint _15488 = _15476 | ((78u >> _15472) & 3u);
        uint _15489 = WaveReadLaneAt(_15469, _15488);
        uint _15490 = WaveReadLaneAt(_15284, _15483);
        uint _15491 = WaveReadLaneAt(_15284, _15488);
        uint _15492 = WaveReadLaneAt(_910, _15477);
        uint _15493 = WaveReadLaneAt(_910, _15483);
        uint _15494 = WaveReadLaneAt(_910, _15488);
        uint _17480;
        uint _17481;
        uint _17482;
        uint _17483;
        uint _17484;
        uint _17485;
        if ((_15426 == 0u) ? (_15465 ? (!(_15460 < 511u)) : true) : true)
        {
            uint _17136 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_436 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_354, _353), 0u)).y);
            uint _17142 = min(asuint(asfloat(_54.Load<uint>((_246 >> 2u) * 4 + 0))), 999999u);
            float _17147 = asfloat(heap_srv_raw(_17142).Load<uint>(shifted(_17142, (_563 >> 2u) * 4 + 0)));
            float _17152 = asfloat(heap_srv_raw(_17142).Load<uint>(shifted(_17142, (_568 >> 2u) * 4 + 0))) + 1.0f;
            float _17153 = _17152 - heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15420 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_354, _353), 0u)).x;
            float _17157 = 1.0f / _17153;
            uint _17161 = 2147483647u & _910;
            float _17163 = _17147 * _17157;
            bool _17164 = _17147 == 0.0f;
            float _17167 = (_17164 || (_17157 == 0.0f)) ? 0.0f : _17163;
            float _17170 = (-0.0f) - _17167;
            float _17171 = ((1u == (3u & _17136)) || ((2u == (7u & _17136)) || (1u == (1u & (_17136 >> 6u))))) ? _17170 : _17167;
            uint _17172 = asuint(_17171);
            float _17174 = 1.0f / abs(_17171);
            float _17176 = (-0.0f) - abs(_909);
            float _17177 = mad(_17176, _17174, 1.0f);
            bool _17181 = 0.0199999995529651641845703125f > abs(_17177);
            bool _17186 = 0.0f > _909;
            bool _17195 = 0.0f < _909;
            uint _17298;
            uint _17299;
            if (4294967295u == (_17181 ? ((_17181 && ((_17181 ? ((_17181 ? ((_17181 && (0.0f > _17171)) ? 4294967295u : 0u) : asuint(_17177)) + uint(_17181 && (0.0f < _17171))) : _17172) != (_17181 ? ((_17181 ? ((_17181 && _17186) ? 4294967295u : 0u) : 4294967295u) + uint(_17181 && _17195)) : 4294967295u))) ? 4294967295u : 0u) : 4294967295u))
            {
                float _17207 = 1.0f / abs(asfloat(_15492));
                float _17208 = asfloat(_15478);
                float _17209 = 0.25f * _17208;
                bool _17210 = _17208 == 0.0f;
                float _17213 = 1.0f / asfloat(_17161);
                float _17214 = asfloat(_15284);
                float _17218 = 1.0f / abs(asfloat(_15494));
                float _17220 = (-0.0f) - asfloat(2147483647u & _17172);
                float _17222 = asfloat(_15491);
                float _17226 = 1.0f / abs(asfloat(_15493));
                bool _17229 = 0.02500000037252902984619140625f > abs(mad(_17220, _17207, 1.0f));
                float _17230 = asfloat(_15490);
                bool _17235 = 0.02500000037252902984619140625f > abs(mad(_17220, _17213, 1.0f));
                bool _17238 = 0.02500000037252902984619140625f > abs(mad(_17220, _17218, 1.0f));
                bool _17242 = 0.02500000037252902984619140625f > abs(mad(_17220, _17226, 1.0f));
                uint _17294;
                uint _17295;
                if (_17229 ? false : (_17235 ? false : (_17238 ? false : (!_17242))))
                {
                    _17294 = 0u;
                    _17295 = asuint(mad(0.25f, _17230, mad(0.25f, _17222, mad(0.25f, _17214, _17210 ? 0.0f : _17209))));
                }
                else
                {
                    float _17249 = asfloat(_17235 ? 1065353216u : 0u);
                    float _17250 = asfloat(_17229 ? 1065353216u : 0u);
                    float _17251 = _17249 + _17250;
                    float _17252 = asfloat(_17242 ? 1065353216u : 0u);
                    float _17253 = asfloat(_17238 ? 1065353216u : 0u);
                    float _17254 = _17252 + _17253;
                    float _17255 = _17251 + _17254;
                    float _17256 = 1.0f / _17255;
                    float _17257 = _17256 * _17250;
                    bool _17258 = _17256 == 0.0f;
                    float _17261 = (_17258 || (_17250 == 0.0f)) ? 0.0f : _17257;
                    float _17262 = _17256 * _17249;
                    float _17265 = (_17258 || (_17249 == 0.0f)) ? 0.0f : _17262;
                    float _17266 = _17256 * _17253;
                    float _17269 = (_17258 || (_17253 == 0.0f)) ? 0.0f : _17266;
                    float _17270 = _17208 * _17261;
                    bool _17271 = _17261 == 0.0f;
                    float _17274 = asfloat(_15480);
                    float _17275 = _17274 * _17261;
                    float _17282 = _17256 * _17252;
                    float _17285 = (_17258 || (_17252 == 0.0f)) ? 0.0f : _17282;
                    _17294 = asuint(mad(asfloat(_15484), _17285, mad(asfloat(_15489), _17269, mad(asfloat(_15469), _17265, ((_17274 == 0.0f) || _17271) ? 0.0f : _17275))));
                    _17295 = asuint(mad(_17230, _17285, mad(_17222, _17269, mad(_17214, _17265, (_17210 || _17271) ? 0.0f : _17270))));
                }
                _17298 = uint(asfloat(_17294));
                _17299 = _17295;
            }
            else
            {
                _17298 = 0u;
                _17299 = _15284;
            }
            uint _17317 = _351 + (1u | _347);
            uint _17324 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_436 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_17317, _353), 0u)).y);
            float _17325 = _17152 - heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15420 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_17317, _353), 0u)).x;
            float _17329 = 1.0f / _17325;
            float _17333 = asfloat(_17299);
            float _17336 = _17333 * _17333;
            float _17340 = _17147 * _17329;
            float _17343 = (_17164 || (_17329 == 0.0f)) ? 0.0f : _17340;
            float _17346 = (-0.0f) - _17343;
            float _17347 = ((1u == (3u & _17324)) || ((2u == (7u & _17324)) || (1u == (1u & (_17324 >> 6u))))) ? _17346 : _17343;
            uint _17348 = asuint(_17347);
            float _17350 = 1.0f / abs(_17347);
            float _17352 = asfloat(_17161);
            float _17353 = (-0.0f) - _17352;
            float _17354 = mad(_17353, _17350, 1.0f);
            bool _17357 = 0.0199999995529651641845703125f > abs(_17354);
            uint _17471;
            uint _17472;
            if (4294967295u == (_17357 ? ((_17357 && ((_17357 ? ((_17357 ? ((_17357 && (0.0f > _17347)) ? 4294967295u : 0u) : 4294967295u) + uint(_17357 && (0.0f < _17347))) : _17348) != (_17357 ? ((_17357 ? ((_17357 && _17186) ? 4294967295u : 0u) : asuint(_17354)) + uint(_17357 && _17195)) : _910))) ? 4294967295u : 0u) : 4294967295u))
            {
                float _17379 = 1.0f / _17352;
                float _17380 = asfloat(_15478);
                float _17381 = 0.25f * _17380;
                bool _17382 = _17380 == 0.0f;
                float _17386 = 1.0f / abs(asfloat(_15492));
                float _17387 = asfloat(_15284);
                float _17391 = 1.0f / abs(asfloat(_15494));
                float _17393 = (-0.0f) - asfloat(2147483647u & _17348);
                float _17395 = asfloat(_15491);
                float _17399 = 1.0f / abs(asfloat(_15493));
                bool _17402 = 0.02500000037252902984619140625f > abs(mad(_17393, _17379, 1.0f));
                float _17403 = asfloat(_15490);
                bool _17408 = 0.02500000037252902984619140625f > abs(mad(_17393, _17386, 1.0f));
                bool _17411 = 0.02500000037252902984619140625f > abs(mad(_17393, _17391, 1.0f));
                bool _17415 = 0.02500000037252902984619140625f > abs(mad(_17393, _17399, 1.0f));
                uint _17467;
                uint _17468;
                if (_17402 ? false : (_17408 ? false : (_17411 ? false : (!_17415))))
                {
                    _17467 = asuint(mad(0.25f, _17403, mad(0.25f, _17395, mad(0.25f, _17387, _17382 ? 0.0f : _17381))));
                    _17468 = 0u;
                }
                else
                {
                    float _17422 = asfloat(_17402 ? 1065353216u : 0u);
                    float _17423 = asfloat(_17408 ? 1065353216u : 0u);
                    float _17424 = _17422 + _17423;
                    float _17425 = asfloat(_17415 ? 1065353216u : 0u);
                    float _17426 = asfloat(_17411 ? 1065353216u : 0u);
                    float _17427 = _17425 + _17426;
                    float _17428 = _17424 + _17427;
                    float _17429 = 1.0f / _17428;
                    float _17430 = _17429 * _17423;
                    bool _17431 = _17429 == 0.0f;
                    float _17434 = (_17431 || (_17423 == 0.0f)) ? 0.0f : _17430;
                    float _17435 = _17429 * _17422;
                    float _17438 = (_17431 || (_17422 == 0.0f)) ? 0.0f : _17435;
                    float _17439 = _17429 * _17426;
                    float _17442 = (_17431 || (_17426 == 0.0f)) ? 0.0f : _17439;
                    float _17443 = _17429 * _17425;
                    float _17446 = (_17431 || (_17425 == 0.0f)) ? 0.0f : _17443;
                    float _17447 = _17380 * _17434;
                    bool _17448 = _17434 == 0.0f;
                    float _17451 = asfloat(_15480);
                    float _17452 = _17451 * _17434;
                    _17467 = asuint(mad(_17403, _17446, mad(_17395, _17442, mad(_17387, _17438, (_17382 || _17448) ? 0.0f : _17447))));
                    _17468 = asuint(mad(asfloat(_15484), _17446, mad(asfloat(_15489), _17442, mad(asfloat(_15469), _17438, ((_17451 == 0.0f) || _17448) ? 0.0f : _17452))));
                }
                _17471 = uint(asfloat(_17468));
                _17472 = _17467;
            }
            else
            {
                _17471 = 0u;
                _17472 = _15284;
            }
            float _17473 = asfloat(_17472);
            float _17476 = _17473 + _17333;
            _17480 = _17471;
            _17481 = asuint(mad(_17473, 255.0f, 0.5f));
            _17482 = asuint(mad(_17473, _17473, (_17333 == 0.0f) ? 0.0f : _17336));
            _17483 = _17298;
            _17484 = asuint(_17476);
            _17485 = uint(mad(_17333, 255.0f, 0.5f));
        }
        else
        {
            uint _15502 = min((((_108 + 288u) >> 5u) << 2u), 2147483584u);
            uint _15520 = min(asuint(asfloat(_54.Load<uint>((min((((_108 + 128u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
            uint _15532 = min(asuint(asfloat(_54.Load<uint>((min((((_108 + 160u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
            uint _15568 = min(asuint(asfloat(_54.Load<uint>((_246 >> 2u) * 4 + 0))), 999999u);
            float _15574 = asfloat(heap_srv_raw(_15568).Load<uint>(shifted(_15568, (min(4u, 2147483584u) >> 2u) * 4 + 0)));
            float _15578 = asfloat(heap_srv_raw(_15568).Load<uint>(shifted(_15568, (_563 >> 2u) * 4 + 0)));
            float _15583 = asfloat(_15280);
            float _15584 = _15583 * _15583;
            bool _15585 = _15583 == 0.0f;
            float _15590 = asfloat(heap_srv_raw(_15568).Load<uint>(shifted(_15568, (_526 >> 2u) * 4 + 0)));
            float _15594 = asfloat(heap_srv_raw(_15568).Load<uint>(shifted(_15568, (_532 >> 2u) * 4 + 0)));
            float _15598 = asfloat(heap_srv_raw(_15568).Load<uint>(shifted(_15568, (_538 >> 2u) * 4 + 0)));
            float _15602 = asfloat(heap_srv_raw(_15568).Load<uint>(shifted(_15568, (_544 >> 2u) * 4 + 0)));
            float _15603 = asfloat(_15279);
            float _15605 = asfloat(_15281);
            float4 _15607 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15502 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_354, _353), 0u));
            uint _15614 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_436 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_354, _353), 0u)).y);
            float _15619 = rsqrt(mad(_15605, _15605, mad(_15603, _15603, _15585 ? 0.0f : _15584)));
            float _15620 = asfloat(heap_srv_raw(_15568).Load<uint>(shifted(_15568, (_568 >> 2u) * 4 + 0))) + 1.0f;
            uint _15621 = _15460 << 3u;
            float _15622 = 0.5f + float(_354);
            uint _15623 = min(_15621, 2147483584u);
            uint _15628 = asuint(asfloat(heap_srv_raw(_15532).Load<uint>(shifted(_15532, (_15623 >> 2u) * 4 + 0))));
            uint _15630 = min((_15621 + 4u), 2147483584u);
            uint _15635 = asuint(asfloat(heap_srv_raw(_15532).Load<uint>(shifted(_15532, (_15630 >> 2u) * 4 + 0))));
            uint _15640 = asuint(asfloat(heap_srv_raw(_15520).Load<uint>(shifted(_15520, (_15623 >> 2u) * 4 + 0))));
            uint _15645 = asuint(asfloat(heap_srv_raw(_15520).Load<uint>(shifted(_15520, (_15630 >> 2u) * 4 + 0))));
            float _15648 = _15619 * _15603;
            bool _15649 = _15619 == 0.0f;
            float _15652 = (_15649 || (_15603 == 0.0f)) ? 0.0f : _15648;
            uint _15653 = asuint(_15652);
            uint _15654 = WaveReadLaneFirst(uint(asfloat(_15328.y)));
            float _15657 = float((_15654 & 63u) & 255u);
            float _15658 = 0.61803400516510009765625f * _15657;
            float _15661 = _15620 - heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15420 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_354, _353), 0u)).x;
            float _15662 = 1.0f / _15661;
            float _15663 = _15619 * _15583;
            float _15665 = (_15649 || _15585) ? 0.0f : _15663;
            float _15666 = _15619 * _15605;
            float _15669 = (_15649 || (_15605 == 0.0f)) ? 0.0f : _15666;
            float _15670 = _15578 * _15662;
            bool _15671 = _15578 == 0.0f;
            float _15674 = (_15671 || (_15662 == 0.0f)) ? 0.0f : _15670;
            float _15675 = _15607.x + _15622;
            float _15676 = _15607.y + _667;
            float _15679 = _15598 * _15675;
            bool _15680 = _15598 == 0.0f;
            float _15685 = _15602 * _15676;
            bool _15686 = _15602 == 0.0f;
            float _15692 = mad(_15590, (_15680 || (_15675 == 0.0f)) ? 0.0f : _15679, -0.5f);
            float _15696 = mad(_15594, (_15686 || (_15676 == 0.0f)) ? 0.0f : _15685, -0.5f);
            uint _15697 = uint(_15692);
            float _15699 = frac(mad(0.61803400516510009765625f, _15657, heap_tex2darray(min(asuint(asfloat(_54.Load<uint>((_333 >> 2u) * 4 + 0))), 999999u)).Load(int4(uint3(62u & _347, _343, 0u), 0u)).x));
            float _15701 = (_15699 >= 1.0f) ? 0.999999940395355224609375f : _15699;
            uint _15702 = asuint(_15701);
            uint _15703 = uint(_15696);
            float _15708 = (-0.0f) - _15674;
            float _15709 = ((1u == (3u & _15614)) || ((2u == (7u & _15614)) || (1u == (1u & (_15614 >> 6u))))) ? _15708 : _15674;
            uint _16247;
            uint _16248;
            uint _16249;
            uint _16250;
            if ((_15640 > _15697) || (_15645 < _15697))
            {
                _16247 = _15284;
                _16248 = 0u;
                _16249 = 1065353216u;
                _16250 = _15702;
            }
            else
            {
                uint _15711 = _135 + 1u;
                float _15716 = frac(_15692);
                float _15718 = (_15716 >= 1.0f) ? 0.999999940395355224609375f : _15716;
                uint _15719 = (_134 << 2u) & 4u;
                float _15720 = frac(_15696);
                float _15722 = (_15720 >= 1.0f) ? 0.999999940395355224609375f : _15720;
                float _15723 = 1.0f / float(_15711 & 255u);
                float _15725 = 1.0f - _15718;
                float _15727 = 1.0f - _15722;
                float _15728 = mad(_15725, _15722, _15727);
                float _15729 = 4294966784.0f * _15723;
                float _15733 = mad(_15722, _15718, _15728);
                uint _15736 = WaveReadLaneFirst(uint((_15723 == 0.0f) ? 0.0f : _15729));
                uint _15748 = uint((uint64_t(_15697) * uint64_t(_15736 + uint((uint64_t(_15736) * uint64_t((~_135) * _15736)) >> 32ull))) >> 32ull);
                uint _15750 = _15697 - (_15748 * _15711);
                bool _15752 = _15711 <= _15750;
                uint _15755 = _15752 ? (1u + _15748) : _15748;
                uint _15760 = _15628 + _15697;
                uint _15765 = _15635 + _15703;
                bool _15772 = (0.0f < _15733) || (0.0f > _15733);
                float _15773 = _15727 * _15725;
                uint _15779 = _15772 ? asuint(((_15727 == 0.0f) || (_15725 == 0.0f)) ? 0.0f : _15773) : asuint(_15725);
                float _15780 = _15733 * _15701;
                uint _15787 = _15772 ? 0u : 4294967295u;
                float _15788 = asfloat(_15772 ? asuint(((_15733 == 0.0f) || (_15701 == 0.0f)) ? 0.0f : _15780) : _15702);
                bool _15790 = _15788 > asfloat(_15779);
                bool _15792 = _15772 && _15790;
                uint _15801 = _15792 ? ((_15772 && (_15790 && (_15788 > _15727))) ? (_15792 ? ((_15772 && (_15790 && (_15788 > _15728))) ? 3u : 2u) : _15787) : 1u) : _15787;
                uint _15802 = 1u & _15801;
                uint _15803 = _15802 + ((_15719 ^ 7u) & ((_15711 <= (_15752 ? (_15750 - _15711) : _15750)) ? (1u + _15755) : _15755));
                uint _15804 = _15801 >> 1u;
                uint _15805 = _15803 >> 3u;
                uint _15807 = _15804 + (7u & _15703);
                bool _15810 = int(7u) < int(_15807);
                uint _15816 = _15810 ? (_15807 + (_15810 ? ((_15810 ? uint(int(_15807) >> int(31u)) : _15803) >> 29u) : _15803)) : _15803;
                uint _15819 = _15810 ? (4294967288u & _15816) : _15779;
                uint _15823 = _15810 ? (_15807 - _15819) : _15807;
                uint _15843;
                uint _15844;
                if (_15810)
                {
                    _15843 = _15823;
                    _15844 = _15810 ? uint(int(_15816) >> int(3u)) : _15805;
                }
                else
                {
                    bool _15824 = int(0u) > int(_15823);
                    uint _15826 = _15824 ? (1u + _15823) : _15823;
                    uint _15832 = _15824 ? (_15826 + (_15824 ? ((_15824 ? uint(int(_15826) >> int(31u)) : _15816) >> 29u) : _15816)) : _15816;
                    _15843 = _15824 ? (7u + (_15824 ? (_15826 - (_15824 ? (4294967288u & _15832) : _15819)) : _15823)) : _15823;
                    _15844 = _15824 ? (4294967295u + (_15824 ? uint(int(_15832) >> int(3u)) : _15816)) : 0u;
                }
                uint _15857 = ((7u < _15803) ? _15805 : 0u) + uint(int(_15760 + (uint(int(_15760) >> int(31u)) >> 29u)) >> int(3u));
                uint _15858 = _15844 + uint(int(_15765 + (uint(int(_15765) >> int(31u)) >> 29u)) >> int(3u));
                uint _15862 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_108 + 320u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_15857, _15858), 0u)).x);
                uint _15978;
                uint _15979;
                if (4294967295u != _15862)
                {
                    float _15877 = float(_15862);
                    float _15882 = 1.0f / asfloat((_135 != 0u) ? 1097859072u : 1132396544u);
                    float _15883 = _15877 * _15882;
                    uint _18930;
                    uint _18931;
                    if (255u < _15862)
                    {
                        uint4 _15905 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_119 >> 2u) * 4 + 0))), 5u));
                        uint _15906 = _15905.x;
                        uint _15907 = 4294967040u + _15862;
                        float _15912 = 1.0f / float(_15906);
                        float _15913 = 4294966784.0f * _15912;
                        uint _15917 = WaveReadLaneFirst(uint((_15912 == 0.0f) ? 0.0f : _15913));
                        uint _15929 = uint((uint64_t(_15907) * uint64_t(_15917 + uint((uint64_t(_15917) * uint64_t((-_15906) * _15917)) >> 32ull))) >> 32ull);
                        uint _15944 = _15907 - (_15929 * _15906);
                        bool _15945 = _15906 <= _15944;
                        uint _15947 = _15945 ? (1u + _15929) : _15929;
                        uint _15951 = (_15906 <= (_15945 ? (_15944 - _15906) : _15944)) ? (1u + _15947) : _15947;
                        uint _15961 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_108 + 224u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2((((_15719 ^ 4u) + 4u) * (_15907 - (_15951 * _15906))) + (7u & _15803), (_15951 << 3u) + _15843), 0u)).x);
                        float _15966 = float((_15961 >> 2u) & 255u);
                        float _15967 = 0.01587301678955554962158203125f * _15966;
                        float _15970 = (_15966 == 0.0f) ? 0.0f : _15967;
                        float _15974 = _15970 * _15970;
                        _18930 = asuint(float((_15961 & 3u) & 255u));
                        _18931 = asuint((_15970 == 0.0f) ? 0.0f : _15974);
                    }
                    else
                    {
                        _18930 = asuint(float(asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_108 + 352u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_15857, _15858), 0u)).x)));
                        _18931 = asuint(((_15877 == 0.0f) || (_15882 == 0.0f)) ? 0.0f : _15883);
                    }
                    _15978 = _18930;
                    _15979 = _18931;
                }
                else
                {
                    _15978 = 0u;
                    _15979 = _15284;
                }
                bool _15982 = 0u != _383;
                float _15987 = 0.5f + float(int(uint(int(_15692)) + _15802));
                float _15988 = 0.5f + float(int(uint(int(_15696)) + _15804));
                float _15989 = _15598 * _15987;
                float _15992 = (_15680 || (_15987 == 0.0f)) ? 0.0f : _15989;
                float _15993 = _15602 * _15988;
                float _15996 = (_15686 || (_15988 == 0.0f)) ? 0.0f : _15993;
                float _15997 = mad(_15992, 2.0f, -1.0f);
                bool _16001 = abs(_15997) < 1.0f;
                bool _16003 = abs(mad(_15996, 2.0f, -1.0f)) < 1.0f;
                uint _16004 = _15982 ? 4294967295u : 0u;
                uint _16239;
                uint _16240;
                uint _16241;
                uint _16242;
                if (_16001 ? (!_16003) : true)
                {
                    _16239 = _16004;
                    _16240 = _15284;
                    _16241 = 1065353216u;
                    _16242 = 0u;
                }
                else
                {
                    float _16019 = _15574 + _15574;
                    float _16020 = 1.0f / _15594;
                    float _16021 = _15622 + _15622;
                    float _16023 = asfloat(_15978);
                    float _16025 = abs(_15709);
                    float _16026 = _16025 * _16019;
                    float _16030 = ((_16025 == 0.0f) || (_16019 == 0.0f)) ? 0.0f : _16026;
                    float _16031 = mad(_16021, _15598, -1.0f);
                    float _16032 = _16030 * _16020;
                    float _16036 = ((_16030 == 0.0f) || (_16020 == 0.0f)) ? 0.0f : _16032;
                    float _16037 = _667 + _667;
                    uint _16048 = min(asuint(asfloat(_54.Load<uint>((_246 >> 2u) * 4 + 0))), 999999u);
                    float _16086 = (-0.0f) - _16037;
                    float _16087 = mad(_16086, _15602, 1.0f);
                    float _16094 = 1.0f - mad(_15602, _15988, _15996);
                    uint _16104 = asuint(asfloat(_54.Load<uint>((min((((_112 + 5824u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                    uint4 _16108 = asuint(table_cbv(_16104, 0u));
                    uint4 _16114 = asuint(table_cbv(_16104, 1u));
                    uint4 _16120 = asuint(table_cbv(_16104, 2u));
                    uint4 _16126 = asuint(table_cbv(_16104, 3u));
                    float _16140 = mad(asfloat(_16108.x), _15997, mad(asfloat(_16108.y), _16094, asfloat(_16108.z)));
                    float _16142 = mad(asfloat(_16114.x), _15997, mad(asfloat(_16114.y), _16094, asfloat(_16114.z)));
                    float _16144 = mad(asfloat(_16120.x), _15997, mad(asfloat(_16120.y), _16094, asfloat(_16120.z)));
                    float _16145 = abs(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_108 + 256u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).SampleLevel(_75, float2(_15992, _15996), 0.0f).x);
                    float _16146 = _16140 * _16145;
                    bool _16148 = _16145 == 0.0f;
                    float _16151 = _16142 * _16145;
                    float _16155 = _16144 * _16145;
                    float _16159 = (-0.0f) - (((_16140 == 0.0f) || _16148) ? 0.0f : _16146);
                    float _16161 = (-0.0f) - (((_16142 == 0.0f) || _16148) ? 0.0f : _16151);
                    float _16163 = (-0.0f) - (((_16144 == 0.0f) || _16148) ? 0.0f : _16155);
                    float _16166 = asfloat(_16126.x) + mad(mad(asfloat(heap_srv_raw(_16048).Load<uint>(shifted(_16048, (_573 >> 2u) * 4 + 0))), _16031, mad(_16087, asfloat(heap_srv_raw(_16048).Load<uint>(shifted(_16048, (_579 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_16048).Load<uint>(shifted(_16048, (_585 >> 2u) * 4 + 0))))), _16025, _16159);
                    float _16168 = asfloat(_16126.y) + mad(mad(asfloat(heap_srv_raw(_16048).Load<uint>(shifted(_16048, (_591 >> 2u) * 4 + 0))), _16031, mad(_16087, asfloat(heap_srv_raw(_16048).Load<uint>(shifted(_16048, (_597 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_16048).Load<uint>(shifted(_16048, (_603 >> 2u) * 4 + 0))))), _16025, _16161);
                    float _16170 = asfloat(_16126.z) + mad(mad(asfloat(heap_srv_raw(_16048).Load<uint>(shifted(_16048, (_508 >> 2u) * 4 + 0))), _16031, mad(_16087, asfloat(heap_srv_raw(_16048).Load<uint>(shifted(_16048, (_514 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_16048).Load<uint>(shifted(_16048, (_520 >> 2u) * 4 + 0))))), _16025, _16163);
                    float _16171 = _16168 * _15665;
                    bool _16172 = _16168 == 0.0f;
                    float _16176 = _16168 * _16168;
                    float _16180 = mad(_16170, _15669, mad(_16166, _15652, (_16172 || (_15665 == 0.0f)) ? 0.0f : _16171));
                    float _16187 = (-0.0f) - _16180;
                    float _16189 = asfloat((_16001 && (_16003 && (0.0f > _15709))) ? 1086324736u : 1108344832u);
                    float _16190 = _16036 * _16189;
                    bool _16196 = sqrt(mad(_16187, _16180, mad(_16170, _16170, mad(_16166, _16166, _16172 ? 0.0f : _16176)))) < (((_16036 == 0.0f) || (_16189 == 0.0f)) ? 0.0f : _16190);
                    uint _16199 = uint(_16001 && (_16003 && _16196));
                    uint _16203 = (_16001 && (_16003 && ((0.0f == _16023) && _16196))) ? 0u : _16199;
                    bool _16204 = 0u == _16203;
                    bool _16206 = _16001 && (_16003 && _16204);
                    bool _16210 = _15982 ? false : (!_16204);
                    float _16211 = 1.0f + _16023;
                    uint _16213 = _16210 ? asuint(_16211) : _16199;
                    float _16215 = asfloat(_15979);
                    float _16216 = asfloat(_15284) - _16215;
                    uint _16221 = 1077936128u | _16213;
                    uint _16228 = _16210 ? asuint(((_16221 & 2147483647u) == 0u) ? asfloat(_16221) : min(3.0f, asfloat(_16213))) : (_16206 ? 1065353216u : _15978);
                    float _16230 = 1.0f / asfloat(_16228);
                    _16239 = _16210 ? 0u : _16004;
                    _16240 = _16210 ? asuint(mad(asfloat(_16210 ? asuint(_16230) : _16199), asfloat(_16210 ? asuint(_16216) : _16004), _16215)) : (_16206 ? _15284 : _15979);
                    _16241 = _16228;
                    _16242 = _16203;
                }
                _16247 = _16240;
                _16248 = uint((0u == _16242) && (4294967295u == _16239));
                _16249 = _16241;
                _16250 = _16242;
            }
            bool _16253 = 0u != _16248;
            float _16254 = abs(_15709);
            float _16255 = 1.0f / _16254;
            float _16258 = abs(_909);
            float _16259 = (-0.0f) - _16258;
            uint _16363;
            uint _16364;
            if (0u != (_16253 ? ((_16253 && (0.0199999995529651641845703125f <= abs(asfloat(_16253 ? asuint(mad(_16259, asfloat(_16253 ? asuint(_16255) : _16250), 1.0f)) : 0u)))) ? _16248 : 0u) : 0u))
            {
                float _16273 = 1.0f / abs(asfloat(_15492));
                float _16274 = asfloat(_15478);
                float _16275 = 0.25f * _16274;
                bool _16276 = _16274 == 0.0f;
                float _16278 = 1.0f / _16258;
                float _16279 = asfloat(_15284);
                float _16283 = 1.0f / abs(asfloat(_15494));
                float _16284 = (-0.0f) - _16254;
                float _16286 = asfloat(_15491);
                float _16290 = 1.0f / abs(asfloat(_15493));
                bool _16293 = 0.02500000037252902984619140625f > abs(mad(_16284, _16273, 1.0f));
                float _16295 = asfloat(_15490);
                bool _16300 = 0.02500000037252902984619140625f > abs(mad(_16284, _16278, 1.0f));
                bool _16303 = 0.02500000037252902984619140625f > abs(mad(_16284, _16283, 1.0f));
                bool _16307 = 0.02500000037252902984619140625f > abs(mad(_16284, _16290, 1.0f));
                uint _16359;
                uint _16360;
                if (_16293 ? false : (_16300 ? false : (_16303 ? false : (!_16307))))
                {
                    _16359 = 0u;
                    _16360 = asuint(mad(0.25f, _16295, mad(0.25f, _16286, mad(0.25f, _16279, _16276 ? 0.0f : _16275))));
                }
                else
                {
                    float _16314 = asfloat(_16300 ? 1065353216u : 0u);
                    float _16315 = asfloat(_16293 ? 1065353216u : 0u);
                    float _16316 = _16314 + _16315;
                    float _16317 = asfloat(_16307 ? 1065353216u : 0u);
                    float _16318 = asfloat(_16303 ? 1065353216u : 0u);
                    float _16319 = _16317 + _16318;
                    float _16320 = _16316 + _16319;
                    float _16321 = 1.0f / _16320;
                    float _16322 = _16321 * _16315;
                    bool _16323 = _16321 == 0.0f;
                    float _16326 = (_16323 || (_16315 == 0.0f)) ? 0.0f : _16322;
                    float _16327 = _16321 * _16314;
                    float _16330 = (_16323 || (_16314 == 0.0f)) ? 0.0f : _16327;
                    float _16331 = _16321 * _16318;
                    float _16334 = (_16323 || (_16318 == 0.0f)) ? 0.0f : _16331;
                    float _16335 = _16321 * _16317;
                    float _16338 = (_16323 || (_16317 == 0.0f)) ? 0.0f : _16335;
                    float _16339 = _16274 * _16326;
                    bool _16340 = _16326 == 0.0f;
                    float _16343 = asfloat(_15480);
                    float _16344 = _16343 * _16326;
                    _16359 = asuint(mad(asfloat(_15484), _16338, mad(asfloat(_15489), _16334, mad(asfloat(_15469), _16330, ((_16343 == 0.0f) || _16340) ? 0.0f : _16344))));
                    _16360 = asuint(mad(_16295, _16338, mad(_16286, _16334, mad(_16279, _16330, (_16276 || _16340) ? 0.0f : _16339))));
                }
                _16363 = uint(asfloat(_16359));
                _16364 = _16360;
            }
            else
            {
                _16363 = uint(asfloat(_16249));
                _16364 = _16247;
            }
            uint _16389 = 1u | _347;
            uint _16401 = _351 + _16389;
            float4 _16403 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15502 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_16401, _353), 0u));
            uint _16413 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_436 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_16401, _353), 0u)).y);
            float _16418 = 0.5f + float(_16401);
            float _16419 = _16403.x + _16418;
            float _16420 = _15620 - heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15420 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_16401, _353), 0u)).x;
            float _16421 = _16403.y + _667;
            float _16424 = _15598 * _16419;
            float _16428 = 1.0f / _16420;
            float _16430 = _15602 * _16421;
            float _16435 = mad(_15590, (_15680 || (_16419 == 0.0f)) ? 0.0f : _16424, -0.5f);
            float _16439 = ((_15657 == 0.0f) ? 0.0f : _15658) + heap_tex2darray(min(asuint(asfloat(_54.Load<uint>((_333 >> 2u) * 4 + 0))), 999999u)).Load(int4(uint3(63u & _16389, _343, 0u), 0u)).x;
            uint _16440 = uint(_16435);
            float _16441 = asfloat((6.103515625e-05f <= asfloat(_16364)) ? _16364 : 0u);
            float _16444 = _15578 * _16428;
            float _16447 = (_15671 || (_16428 == 0.0f)) ? 0.0f : _16444;
            float _16448 = mad(_15594, (_15686 || (_16421 == 0.0f)) ? 0.0f : _16430, -0.5f);
            float _16451 = frac(_16439);
            float _16453 = (_16451 >= 1.0f) ? 0.999999940395355224609375f : _16451;
            float _16457 = (-0.0f) - _16447;
            float _16458 = ((1u == (3u & _16413)) || ((2u == (7u & _16413)) || (1u == (1u & (_16413 >> 6u))))) ? _16457 : _16447;
            float _16459 = _16441 * _16441;
            uint _16463 = uint(_16448);
            uint _16992;
            uint _16993;
            uint _16994;
            uint _16995;
            if ((_15645 < _16440) || (_15640 > _16440))
            {
                _16992 = _15653;
                _16993 = _15284;
                _16994 = 1065353216u;
                _16995 = 0u;
            }
            else
            {
                uint _16466 = _135 + 1u;
                uint _16470 = (_134 << 2u) & 4u;
                float _16471 = frac(_16435);
                float _16473 = (_16471 >= 1.0f) ? 0.999999940395355224609375f : _16471;
                float _16475 = frac(_16448);
                float _16477 = (_16475 >= 1.0f) ? 0.999999940395355224609375f : _16475;
                float _16478 = 1.0f / float(_16466 & 255u);
                float _16479 = 1.0f - _16473;
                float _16481 = 1.0f - _16477;
                float _16482 = mad(_16479, _16477, _16481);
                float _16483 = 4294966784.0f * _16478;
                float _16486 = mad(_16477, _16473, _16482);
                uint _16489 = WaveReadLaneFirst(uint((_16478 == 0.0f) ? 0.0f : _16483));
                uint _16501 = uint((uint64_t(_16440) * uint64_t(_16489 + uint((uint64_t(_16489) * uint64_t((~_135) * _16489)) >> 32ull))) >> 32ull);
                uint _16503 = _16440 - (_16501 * _16466);
                bool _16505 = _16466 <= _16503;
                uint _16508 = _16505 ? (1u + _16501) : _16501;
                uint _16513 = _15628 + _16440;
                uint _16518 = _15635 + _16463;
                bool _16526 = (0.0f < _16486) || (0.0f > _16486);
                float _16527 = _16481 * _16479;
                uint _16533 = _16526 ? asuint(((_16481 == 0.0f) || (_16479 == 0.0f)) ? 0.0f : _16527) : asuint(_16479);
                float _16534 = _16486 * _16453;
                uint _16541 = _16526 ? 0u : 4294967295u;
                float _16542 = asfloat(_16526 ? asuint(((_16486 == 0.0f) || (_16453 == 0.0f)) ? 0.0f : _16534) : asuint(_16453));
                bool _16544 = _16542 > asfloat(_16533);
                bool _16546 = _16526 && _16544;
                uint _16555 = _16546 ? ((_16526 && (_16544 && (_16542 > _16481))) ? (_16546 ? ((_16526 && (_16544 && (_16542 > _16482))) ? 3u : 2u) : _16541) : 1u) : _16541;
                uint _16556 = 1u & _16555;
                uint _16557 = _16555 >> 1u;
                uint _16558 = _16556 + ((_16470 ^ 7u) & ((_16466 <= (_16505 ? (_16503 - _16466) : _16503)) ? (1u + _16508) : _16508));
                uint _16559 = _16557 + (7u & _16463);
                bool _16564 = int(7u) < int(_16559);
                uint _16570 = _16564 ? (_16559 + (_16564 ? ((_16564 ? uint(int(_16559) >> int(31u)) : _16558) >> 29u) : _16558)) : _16558;
                uint _16572 = _16564 ? (4294967288u & _16570) : _16533;
                uint _16576 = _16564 ? (_16559 - _16572) : _16559;
                uint _16596;
                uint _16597;
                if (_16564)
                {
                    _16596 = _16564 ? uint(int(_16570) >> int(3u)) : asuint(_16486);
                    _16597 = _16576;
                }
                else
                {
                    bool _16577 = int(0u) > int(_16576);
                    uint _16579 = _16577 ? (1u + _16576) : _16576;
                    uint _16585 = _16577 ? (_16579 + (_16577 ? ((_16577 ? uint(int(_16579) >> int(31u)) : _16570) >> 29u) : _16570)) : _16570;
                    _16596 = _16577 ? (4294967295u + (_16577 ? uint(int(_16585) >> int(3u)) : _16570)) : 0u;
                    _16597 = _16577 ? (7u + (_16577 ? (_16579 - (_16577 ? (4294967288u & _16585) : _16572)) : _16576)) : _16576;
                }
                uint _16610 = ((7u < _16558) ? (_16558 >> 3u) : 0u) + uint(int(_16513 + (uint(int(_16513) >> int(31u)) >> 29u)) >> int(3u));
                uint _16611 = _16596 + uint(int(_16518 + (uint(int(_16518) >> int(31u)) >> 29u)) >> int(3u));
                uint _16615 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_108 + 320u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_16610, _16611), 0u)).x);
                uint _16725;
                uint _16726;
                if (4294967295u != _16615)
                {
                    float _16629 = 1.0f / 255.0f;
                    float _16630 = float(_16615);
                    float _16631 = _16630 * _16629;
                    uint _18928;
                    uint _18929;
                    if (255u < _16615)
                    {
                        uint4 _16653 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_119 >> 2u) * 4 + 0))), 5u));
                        uint _16654 = _16653.x;
                        uint _16655 = 4294967040u + _16615;
                        float _16660 = 1.0f / float(_16654);
                        float _16661 = 4294966784.0f * _16660;
                        uint _16665 = WaveReadLaneFirst(uint((_16660 == 0.0f) ? 0.0f : _16661));
                        uint _16677 = uint((uint64_t(_16655) * uint64_t(_16665 + uint((uint64_t(_16665) * uint64_t((-_16654) * _16665)) >> 32ull))) >> 32ull);
                        uint _16692 = _16655 - (_16677 * _16654);
                        bool _16693 = _16654 <= _16692;
                        uint _16695 = _16693 ? (1u + _16677) : _16677;
                        uint _16699 = (_16654 <= (_16693 ? (_16692 - _16654) : _16692)) ? (1u + _16695) : _16695;
                        uint _16709 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_108 + 224u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2((((_16470 ^ 4u) + 4u) * (_16655 - (_16699 * _16654))) + (7u & _16558), (_16699 << 3u) + _16597), 0u)).x);
                        float _16714 = float((_16709 >> 2u) & 255u);
                        float _16715 = 0.01587301678955554962158203125f * _16714;
                        float _16717 = (_16714 == 0.0f) ? 0.0f : _16715;
                        float _16721 = _16717 * _16717;
                        _18928 = asuint((_16717 == 0.0f) ? 0.0f : _16721);
                        _18929 = asuint(float((_16709 & 3u) & 255u));
                    }
                    else
                    {
                        _18928 = asuint(((_16630 == 0.0f) || (_16629 == 0.0f)) ? 0.0f : _16631);
                        _18929 = asuint(float(asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_108 + 352u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_16610, _16611), 0u)).x)));
                    }
                    _16725 = _18928;
                    _16726 = _18929;
                }
                else
                {
                    _16725 = _15284;
                    _16726 = 0u;
                }
                bool _16729 = 1u != _383;
                uint _16732 = _16729 ? 4294967295u : 0u;
                float _16735 = 0.5f + float(int(uint(int(_16435)) + _16556));
                float _16736 = 0.5f + float(int(uint(int(_16448)) + _16557));
                float _16737 = _15598 * _16735;
                float _16740 = (_15680 || (_16735 == 0.0f)) ? 0.0f : _16737;
                float _16741 = _15602 * _16736;
                float _16744 = (_15686 || (_16736 == 0.0f)) ? 0.0f : _16741;
                float _16745 = mad(_16740, 2.0f, -1.0f);
                bool _16749 = abs(_16745) < 1.0f;
                bool _16751 = abs(mad(_16744, 2.0f, -1.0f)) < 1.0f;
                uint _16983;
                uint _16984;
                uint _16985;
                uint _16986;
                uint _16987;
                if (_16749 ? (!_16751) : true)
                {
                    _16983 = _16732;
                    _16984 = _15653;
                    _16985 = _15284;
                    _16986 = 0u;
                    _16987 = 1065353216u;
                }
                else
                {
                    float _16766 = _667 + _667;
                    float _16767 = _16418 + _16418;
                    float _16768 = _15574 + _15574;
                    float _16769 = 1.0f / _15594;
                    float _16771 = (-0.0f) - _16766;
                    float _16772 = mad(_16771, _15602, 1.0f);
                    float _16773 = mad(_16767, _15598, -1.0f);
                    float _16774 = abs(_16458);
                    float _16775 = _16774 * _16768;
                    float _16779 = ((_16774 == 0.0f) || (_16768 == 0.0f)) ? 0.0f : _16775;
                    float _16780 = asfloat(_16726);
                    float _16782 = _16779 * _16769;
                    float _16786 = ((_16779 == 0.0f) || (_16769 == 0.0f)) ? 0.0f : _16782;
                    uint _16797 = min(asuint(asfloat(_54.Load<uint>((_246 >> 2u) * 4 + 0))), 999999u);
                    float _16841 = 1.0f - mad(_15602, _16736, _16744);
                    uint _16851 = asuint(asfloat(_54.Load<uint>((min((((_112 + 5824u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                    uint4 _16855 = asuint(table_cbv(_16851, 0u));
                    uint4 _16861 = asuint(table_cbv(_16851, 1u));
                    uint4 _16867 = asuint(table_cbv(_16851, 2u));
                    uint4 _16873 = asuint(table_cbv(_16851, 3u));
                    float _16887 = mad(asfloat(_16855.x), _16745, mad(asfloat(_16855.y), _16841, asfloat(_16855.z)));
                    float _16889 = mad(asfloat(_16861.x), _16745, mad(asfloat(_16861.y), _16841, asfloat(_16861.z)));
                    float _16891 = mad(asfloat(_16867.x), _16745, mad(asfloat(_16867.y), _16841, asfloat(_16867.z)));
                    float _16892 = abs(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_108 + 256u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).SampleLevel(_75, float2(_16740, _16744), 0.0f).x);
                    float _16893 = _16887 * _16892;
                    bool _16895 = _16892 == 0.0f;
                    float _16898 = _16889 * _16892;
                    float _16902 = _16891 * _16892;
                    float _16906 = (-0.0f) - (((_16887 == 0.0f) || _16895) ? 0.0f : _16893);
                    float _16908 = (-0.0f) - (((_16889 == 0.0f) || _16895) ? 0.0f : _16898);
                    float _16910 = (-0.0f) - (((_16891 == 0.0f) || _16895) ? 0.0f : _16902);
                    float _16913 = asfloat(_16873.x) + mad(mad(asfloat(heap_srv_raw(_16797).Load<uint>(shifted(_16797, (_573 >> 2u) * 4 + 0))), _16773, mad(_16772, asfloat(heap_srv_raw(_16797).Load<uint>(shifted(_16797, (_579 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_16797).Load<uint>(shifted(_16797, (_585 >> 2u) * 4 + 0))))), _16774, _16906);
                    float _16915 = asfloat(_16873.y) + mad(mad(asfloat(heap_srv_raw(_16797).Load<uint>(shifted(_16797, (_591 >> 2u) * 4 + 0))), _16773, mad(_16772, asfloat(heap_srv_raw(_16797).Load<uint>(shifted(_16797, (_597 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_16797).Load<uint>(shifted(_16797, (_603 >> 2u) * 4 + 0))))), _16774, _16908);
                    float _16917 = asfloat(_16873.z) + mad(mad(asfloat(heap_srv_raw(_16797).Load<uint>(shifted(_16797, (_508 >> 2u) * 4 + 0))), _16773, mad(_16772, asfloat(heap_srv_raw(_16797).Load<uint>(shifted(_16797, (_514 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_16797).Load<uint>(shifted(_16797, (_520 >> 2u) * 4 + 0))))), _16774, _16910);
                    float _16918 = _16915 * _15665;
                    bool _16919 = _16915 == 0.0f;
                    float _16924 = mad(_16917, _15669, mad(_16913, _15652, (_16919 || (_15665 == 0.0f)) ? 0.0f : _16918));
                    float _16925 = _16915 * _16915;
                    float _16929 = (-0.0f) - _16924;
                    float _16935 = asfloat((_16749 && (_16751 && (0.0f > _16458))) ? 1086324736u : 1108344832u);
                    float _16936 = _16786 * _16935;
                    bool _16941 = sqrt(mad(_16929, _16924, mad(_16917, _16917, mad(_16913, _16913, _16919 ? 0.0f : _16925)))) < (((_16786 == 0.0f) || (_16935 == 0.0f)) ? 0.0f : _16936);
                    uint _16944 = uint(_16749 && (_16751 && _16941));
                    uint _16948 = (_16749 && (_16751 && ((0.0f == _16780) && _16941))) ? 0u : _16944;
                    bool _16949 = 0u == _16948;
                    bool _16951 = _16749 && (_16751 && _16949);
                    bool _16955 = _16729 ? false : (!_16949);
                    float _16956 = 1.0f + _16780;
                    uint _16958 = _16955 ? asuint(_16956) : _16732;
                    float _16960 = asfloat(_16725);
                    float _16961 = asfloat(_15284) - _16960;
                    uint _16966 = 1077936128u | _16958;
                    uint _16972 = _16955 ? asuint(((_16966 & 2147483647u) == 0u) ? asfloat(_16966) : min(3.0f, asfloat(_16958))) : (_16951 ? 1065353216u : _16726);
                    float _16974 = 1.0f / asfloat(_16972);
                    _16983 = _16955 ? 0u : _16732;
                    _16984 = 1086324736u;
                    _16985 = _16955 ? asuint(mad(asfloat(_16955 ? asuint(_16974) : _16732), asfloat(_16955 ? asuint(_16961) : _16944), _16960)) : (_16951 ? _15284 : _16725);
                    _16986 = _16948;
                    _16987 = _16972;
                }
                _16992 = _16984;
                _16993 = _16985;
                _16994 = _16987;
                _16995 = ((0u == _16986) && (4294967295u == _16983)) ? 4294967295u : 0u;
            }
            bool _16996 = 4294967295u == _16995;
            float _17000 = abs(_16458);
            float _17001 = 1.0f / _17000;
            uint _17102;
            uint _17103;
            if (0u != (_16996 ? ((_16996 && (0.0199999995529651641845703125f <= abs(asfloat(_16996 ? asuint(mad(_16259, asfloat(_16996 ? asuint(_17001) : _16992), 1.0f)) : _16992)))) ? uint(_16996) : 0u) : 0u))
            {
                float _17015 = 1.0f / _16258;
                float _17016 = asfloat(_15478);
                float _17017 = 0.25f * _17016;
                bool _17018 = _17016 == 0.0f;
                float _17022 = 1.0f / abs(asfloat(_15492));
                float _17023 = asfloat(_15284);
                float _17027 = 1.0f / abs(asfloat(_15493));
                float _17028 = (-0.0f) - _17000;
                float _17030 = asfloat(_15491);
                float _17034 = 1.0f / abs(asfloat(_15494));
                bool _17037 = 0.02500000037252902984619140625f > abs(mad(_17028, _17015, 1.0f));
                float _17038 = asfloat(_15490);
                bool _17043 = 0.02500000037252902984619140625f > abs(mad(_17028, _17022, 1.0f));
                bool _17046 = 0.02500000037252902984619140625f > abs(mad(_17028, _17027, 1.0f));
                bool _17049 = 0.02500000037252902984619140625f > abs(mad(_17028, _17034, 1.0f));
                uint _18926;
                uint _18927;
                if (_17037 ? false : (_17043 ? false : (_17046 ? false : (!_17049))))
                {
                    _18926 = 0u;
                    _18927 = asuint(mad(0.25f, _17038, mad(0.25f, _17030, mad(0.25f, _17023, _17018 ? 0.0f : _17017))));
                }
                else
                {
                    float _17057 = asfloat(_17037 ? 1065353216u : 0u);
                    float _17058 = asfloat(_17043 ? 1065353216u : 0u);
                    float _17059 = _17057 + _17058;
                    float _17060 = asfloat(_17046 ? 1065353216u : 0u);
                    float _17061 = asfloat(_17049 ? 1065353216u : 0u);
                    float _17062 = _17060 + _17061;
                    float _17063 = _17059 + _17062;
                    float _17064 = 1.0f / _17063;
                    float _17065 = _17064 * _17058;
                    bool _17066 = _17064 == 0.0f;
                    float _17069 = (_17066 || (_17058 == 0.0f)) ? 0.0f : _17065;
                    float _17070 = _17064 * _17057;
                    float _17073 = (_17066 || (_17057 == 0.0f)) ? 0.0f : _17070;
                    float _17074 = _17064 * _17061;
                    float _17077 = (_17066 || (_17061 == 0.0f)) ? 0.0f : _17074;
                    float _17078 = _17064 * _17060;
                    float _17081 = (_17066 || (_17060 == 0.0f)) ? 0.0f : _17078;
                    float _17082 = asfloat(_15480);
                    float _17083 = _17082 * _17069;
                    bool _17085 = _17069 == 0.0f;
                    float _17088 = _17016 * _17069;
                    _18926 = uint(mad(asfloat(_15484), _17081, mad(asfloat(_15489), _17077, mad(asfloat(_15469), _17073, ((_17082 == 0.0f) || _17085) ? 0.0f : _17083))));
                    _18927 = asuint(mad(_17038, _17081, mad(_17030, _17077, mad(_17023, _17073, (_17018 || _17085) ? 0.0f : _17088))));
                }
                _17102 = _18926;
                _17103 = _18927;
            }
            else
            {
                _17102 = uint(asfloat(_16994));
                _17103 = _16993;
            }
            float _17107 = asfloat((6.103515625e-05f <= asfloat(_17103)) ? _17103 : 0u);
            float _17110 = _17107 + _16441;
            _17480 = _17102;
            _17481 = asuint(mad(_17107, 255.0f, 0.5f));
            _17482 = asuint(mad(_17107, _17107, (_16441 == 0.0f) ? 0.0f : _16459));
            _17483 = _16363;
            _17484 = asuint(_17110);
            _17485 = uint(mad(_16441, 255.0f, 0.5f));
        }
        uint _17487 = uint(asfloat(_17481));
        uint _17513;
        if (countbits(WaveActiveBallot(!(WaveReadLaneAt(_17485, firstbitlow(WaveActiveBallot(true).x)) == _17485)).x) != 0u)
        {
            _17513 = 0u;
        }
        else
        {
            _17513 = ((_17487 == _17485) && (((countbits(WaveActiveBallot(!(WaveReadLaneAt(_17487, firstbitlow(WaveActiveBallot(true).x)) == _17487)).x) != 0u) ? 0u : 1u) != 0u)) ? 4294967295u : 0u;
        }
        uint _17539;
        if (countbits(WaveActiveBallot(!(WaveReadLaneAt(_17483, firstbitlow(WaveActiveBallot(true).x)) == _17483)).x) != 0u)
        {
            _17539 = 0u;
        }
        else
        {
            _17539 = ((_17480 == _17483) && (((countbits(WaveActiveBallot(!(WaveReadLaneAt(_17480, firstbitlow(WaveActiveBallot(true).x)) == _17480)).x) != 0u) ? 0u : 1u) != 0u)) ? 4294967295u : 0u;
        }
        uint _17546 = WaveActiveMin((_17483 < _17480) ? _17483 : _17480);
        float _17548 = WaveActiveSum(asfloat(_17484));
        float _17550 = WaveActiveSum(asfloat(_17482));
        float _17551 = 1.0f / _15370;
        float _17556 = _15374 * _17551;
        float _17565 = WaveActiveMin(asfloat((((-1000.0f) < _15365) || ((-1000.0f) > _15365)) ? asuint(((_15374 == 0.0f) || (_17551 == 0.0f)) ? 0.0f : _17556) : 1176256512u));
        bool _17571 = 4294967295u == _17513;
        uint _17572 = ((10000.0f < _17565) || (10000.0f > _17565)) ? asuint(_17565) : 0u;
        float _17573 = asfloat(_17572);
        uint4 _17579 = WaveActiveBallot(_17571 ? false : (4.0f < float(uint(_17573))));
        bool _17584 = uint(countbits(_17579.x) != 0u) != 0u;
        float _17597 = 1.0f / float((_17546 > 1u) ? _17546 : 1u);
        float _17598 = asfloat(_15428 ? asuint((((1077936128u | _17572) & 2147483647u) == 0u) ? asfloat(1077936128u & _17572) : max(3.0f, _17573)) : _17572);
        float _17599 = _17597 * _17598;
        uint _17605 = _17571 ? 0u : asuint(((_17597 == 0.0f) || (_17598 == 0.0f)) ? 0.0f : _17599);
        float _17606 = asfloat(_17605);
        float _17607 = min(_17606, 0.0f);
        uint _17616 = uint(((_17605 & 2147483647u) > 2139095040u) ? min(_17607, 64.0f) : max(_17607, min(max(_17606, 0.0f), 64.0f)));
        heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((min((((_108 + 512u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u))[uint2(_270, _271)] = asfloat(_17616).xxxx;
        uint tile_entry = 0u;
        if (0u == ((_106 << 2u) + _103))
        {
            uint _17633 = min((((_108 + 384u) >> 5u) << 2u), 2147483584u);
            float _17634 = 0.015625f * _17548;
            float _17637 = (_17548 == 0.0f) ? 0.0f : _17634;
            bool _17638 = 4294967295u == _17539;
            float _17639 = _17637 * _17637;
            float _17642 = (-0.0f) - ((_17637 == 0.0f) ? 0.0f : _17639);
            uint _17657;
            if (_17638)
            {
                _17657 = asuint(heap_rwbuf_float(min(asuint(asfloat(_54.Load<uint>((_17633 >> 2u) * 4 + 0))), 999999u))[min(3u, 134217727u)].xxxx.x);
            }
            else
            {
                _17657 = 0u;
            }
            uint _17665;
            uint _17666;
            uint _17667;
            uint _17668;
            if (_17584)
            {
                _17665 = _17616 << 24u;
                _17666 = (_213 << 16u) | _217;
                _17667 = (_271 << 14u) & 16760832u;
                _17668 = _270 & 16383u;
            }
            else
            {
                _17665 = 0u;
                _17666 = 0u;
                _17667 = 0u;
                _17668 = 0u;
            }
            bool _17670 = mad(0.015625f, _17550, _17642) > asfloat(_17657);
            uint _17671 = WaveReadLaneFirst(_17668);
            uint _17672 = WaveReadLaneFirst(_17667);
            bool _17673 = !_17670;
            uint _17819;
            if (_17571 ? (_17638 || _17673) : _17673)
            {
                _17819 = 4294967295u;
            }
            else
            {
                bool _17684 = _17571 ? (_17638 ? false : _17670) : _17670;
                uint4 _17685 = WaveActiveBallot(_17684);
                uint _17686 = _17685.x;
                bool _17689 = !(firstbitlow(_17686) == countbits((WaveGetLaneIndex() >= 32u) ? 4294967295u : ((1u << (WaveGetLaneIndex() & 31u)) - 1u)));
                uint _17705;
                if (_17571 ? (_17638 || _17689) : _17689)
                {
                    _17705 = 0u;
                }
                else
                {
                    uint _18925;
                    if (_17571 && _17638)
                    {
                        _18925 = 0u;
                    }
                    else
                    {
                        uint _17704;
                        heap_uav_raw(min(asuint(asfloat(_54.Load<uint>((_17633 >> 2u) * 4 + 0))), 999999u)).InterlockedAdd(shifted(min(asuint(asfloat(_54.Load<uint>((_17633 >> 2u) * 4 + 0))), 999999u), (min(0u, 2147483584u) >> 2u) * 4 + 0), countbits(_17686), _17704);
                        _18925 = _17704;
                    }
                    _17705 = _18925;
                }
                uint4 _17706 = _17685; // larp#3958: reuse pre-branch ballot
                uint _17707 = _17706.x;
                uint _17709 = WaveReadLaneAt(_17705, firstbitlow(_17707));
                uint _17718 = _17709 + countbits(_17707 & ((WaveGetLaneIndex() >= 32u) ? 4294967295u : ((1u << (WaveGetLaneIndex() & 31u)) - 1u)));
                bool _17719 = _826 > _17718;
                bool _17720 = !_17719;
                uint _18923;
                if (_17571 ? (_17638 || _17720) : _17720)
                {
                    _18923 = 4294967295u;
                }
                else
                {
                    bool _17723 = _17571 && _17638;
                    if (!_17723)
                    {
                        uint _17734;
                        heap_uav_raw(min(asuint(asfloat(_54.Load<uint>((_17633 >> 2u) * 4 + 0))), 999999u)).InterlockedMax(shifted(min(asuint(asfloat(_54.Load<uint>((_17633 >> 2u) * 4 + 0))), 999999u), (min(4u, 2147483584u) >> 2u) * 4 + 0), _17718, _17734);
                    }
                    bool _17736 = _17571 ? (!_17638) : true;
                    if (!(((1u & (_306 >> 4u)) == 1u) ? (_15465 ? (_17584 ? false : _17736) : _17736) : _17736))
                    {
                        bool _17747 = _17670 && _17719;
                        bool _17749 = _17571 ? (_17638 ? false : _17747) : _17747;
                        uint4 _17750 = WaveActiveBallot(_17749);
                        uint _17751 = _17750.x;
                        bool _17754 = !(firstbitlow(_17751) == countbits((WaveGetLaneIndex() >= 32u) ? 4294967295u : ((1u << (WaveGetLaneIndex() & 31u)) - 1u)));
                        uint _17768;
                        if (_17571 ? (_17638 || _17754) : _17754)
                        {
                            _17768 = 0u;
                        }
                        else
                        {
                            uint _18924;
                            if (_17723)
                            {
                                _18924 = 0u;
                            }
                            else
                            {
                                uint _17767;
                                heap_uav_raw(min(asuint(asfloat(_54.Load<uint>((_17633 >> 2u) * 4 + 0))), 999999u)).InterlockedAdd(shifted(min(asuint(asfloat(_54.Load<uint>((_17633 >> 2u) * 4 + 0))), 999999u), (_573 >> 2u) * 4 + 0), countbits(_17751), _17767);
                                _18924 = _17767;
                            }
                            _17768 = _18924;
                        }
                        uint4 _17769 = _17750; // larp#3958: reuse pre-branch ballot
                        if (!_17723)
                        {
                            uint _17780 = min(asuint(asfloat(_54.Load<uint>((min((((_108 + 416u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
                            uint _17796 = min(((WaveReadLaneFirst(_17768) + countbits(_17769.x & ((WaveGetLaneIndex() >= 32u) ? 4294967295u : ((1u << (WaveGetLaneIndex() & 31u)) - 1u)))) * 12u), 2147483584u) >> 2u;
                            heap_uav_raw(_17780).Store<uint>(shifted(_17780, _17796 * 4 + 0), (_17672 | _17671) | _17665);
                            heap_uav_raw(_17780).Store<uint>(shifted(_17780, (_17796 + 1u) * 4 + 0), _17666);
                            heap_uav_raw(_17780).Store<uint>(shifted(_17780, (_17796 + 2u) * 4 + 0), 0u);
                            uint _17807 = min(asuint(asfloat(_54.Load<uint>((_176 >> 2u) * 4 + 0))), 999999u);
                            heap_rwtex2d_float(_17807)[uint2(_270, _271)] = asfloat(WaveReadLaneFirst(asuint(heap_rwtex2d_float(_17807)[uint2(_270, _271)].xxxx.x)) | 1u).x;
                        }
                    }
                    _18923 = _17718;
                }
                _17819 = _18923;
            }
            bool _17858 = 4294967295u != _17819;
            uint _17859 = 256u + _17819;
            uint _17861 = _17858 ? _17859 : _17485;
            tile_entry = _17861;
            heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((min((((_108 + 640u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u))[uint2(_270, _271)] = asfloat(_17861).xxxx;
            heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((min((((_108 + 544u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u))[uint2(_270, _271)] = asfloat(_17858 ? _17859 : _17483).xxxx;
            heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((min((((_108 + 480u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u))[uint2(_270, _271)] = asfloat(_240).xxxx;
        }
        uint atlas_entry = shadow_rays_tile_entry(tile_entry, 0u);
        float _17872 = float(_17485);
        uint _17877 = min((((_108 + 576u) >> 5u) << 2u), 2147483584u);
        float _17880 = 0.0039215688593685626983642578125f * _17872;
        uint _17887 = min((((_108 + 608u) >> 5u) << 2u), 2147483584u);
        float _17888 = 0.5f + float(_17483);
        uint _17890 = uint(_17888);
        uint _17895 = 4294967040u + atlas_entry;
        bool _17901 = (255u < atlas_entry) ? (!(_826 > _17895)) : true;
        if (!_17901)
        {
            uint4 _17911 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_119 >> 2u) * 4 + 0))), 5u));
            uint _17912 = _17911.x;
            float _17919 = 1.0f / float(_17912);
            float _17920 = 4294966784.0f * _17919;
            uint _17924 = WaveReadLaneFirst(uint((_17919 == 0.0f) ? 0.0f : _17920));
            uint _17936 = uint((uint64_t(_17895) * uint64_t(_17924 + uint((uint64_t(_17924) * uint64_t((-_17912) * _17924)) >> 32ull))) >> 32ull);
            uint _17939 = _17895 - (_17936 * _17912);
            bool _17940 = _17912 <= _17939;
            uint _17942 = WaveReadLaneFirst(_17940 ? (1u + _17936) : _17936);
            uint _17948 = (_17912 <= WaveReadLaneFirst(_17940 ? (_17939 - _17912) : _17939)) ? (_17942 + 1u) : _17942;
            uint _17951 = (_17948 << 3u) + _196;
            uint _17954 = (((4u & (~(_134 << 2u))) + 4u) * (_17895 - (_17948 * _17912))) + _347;
            float _17955 = asfloat((uint(mad(63.0f, sqrt((_17872 == 0.0f) ? 0.0f : _17880), 0.5f)) << 2u) | ((3u < _17890) ? 3u : _17890));
            heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((_17877 >> 2u) * 4 + 0))), 999999u))[uint2(_17954, _17951)] = _17955.xxxx;
            heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((_17887 >> 2u) * 4 + 0))), 999999u))[uint2(_17954, _17951)] = _17955.xxxx;
        }
        float _17976 = float(_17487);
        float _17978 = 0.0039215688593685626983642578125f * _17976;
        float _17981 = 0.5f + float(_17480);
        uint _17983 = uint(_17981);
        if (!_17901)
        {
            uint4 _17999 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_119 >> 2u) * 4 + 0))), 5u));
            uint _18000 = _17999.x;
            float _18008 = 1.0f / float(_18000);
            float _18009 = 4294966784.0f * _18008;
            uint _18013 = WaveReadLaneFirst(uint((_18008 == 0.0f) ? 0.0f : _18009));
            uint _18025 = uint((uint64_t(_17895) * uint64_t(_18013 + uint((uint64_t(_18013) * uint64_t((-_18000) * _18013)) >> 32ull))) >> 32ull);
            uint _18028 = _17895 - (_18025 * _18000);
            bool _18029 = _18000 <= _18028;
            uint _18031 = WaveReadLaneFirst(_18029 ? (1u + _18025) : _18025);
            uint _18037 = (_18000 <= WaveReadLaneFirst(_18029 ? (_18028 - _18000) : _18028)) ? (_18031 + 1u) : _18031;
            uint _18040 = (_18037 << 3u) + _196;
            uint _18043 = (((4u & (~(_134 << 2u))) + 4u) * (_17895 - (_18037 * _18000))) + (1u | _347);
            float _18044 = asfloat((uint(mad(63.0f, sqrt((_17976 == 0.0f) ? 0.0f : _17978), 0.5f)) << 2u) | ((3u < _17983) ? 3u : _17983));
            heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((_17877 >> 2u) * 4 + 0))), 999999u))[uint2(_18043, _18040)] = _18044.xxxx;
            heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((_17887 >> 2u) * 4 + 0))), 999999u))[uint2(_18043, _18040)] = _18044.xxxx;
        }
    }
}

[WaveSize(32)] // the translation's wave size
[numthreads(32, 1, 1)]
void main(SPIRV_Cross_Input stage_input)
{
    gl_WorkGroupID = stage_input.gl_WorkGroupID;
    gl_LocalInvocationIndex = stage_input.gl_LocalInvocationIndex;
    comp_main();
}
