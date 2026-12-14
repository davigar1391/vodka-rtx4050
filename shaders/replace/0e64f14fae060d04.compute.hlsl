// 0e64f14fae060d04 (CS_TraceShadowRays_Quarter): the program with its two walks of the light's structure replaced by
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
static uint _4225;
static bool _20866;

static const uint _85[78] = { 0u, 2u, 4u, 6u, 0u, 2u, 4u, 6u, 0u, 2u, 4u, 6u, 0u, 2u, 4u, 6u, 0u, 0u, 0u, 0u, 2u, 2u, 2u, 2u, 4u, 4u, 4u, 4u, 6u, 6u, 6u, 6u, 1065353216u, 1065353216u, 1065353216u, 1065353216u, 1065353216u, 1065353216u, 1065353216u, 1065353216u, 3212902400u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u };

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

groupshared uint _91[640];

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
    uint4 _103 = asuint(_71_m0[1u]);
    uint _108 = WaveReadLaneFirst(gl_LocalInvocationIndex);
    uint _113 = (_108 & 4294967264u) + WaveGetLaneIndex();
    uint _114 = _113 % 8u;
    uint _117 = (_113 / 8u) % 4u;
    uint _118 = _103.y;
    uint _119 = _103.x;
    uint _126 = min((((_119 + 5696u) >> 5u) << 2u), 2147483584u);
    uint4 _140 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_126 >> 2u) * 4 + 0))), 8u));
    uint _141 = _140.z;
    uint _142 = 1u & _141;
    if (!(_142 == 1u))
    {
        uint _162 = min(asuint(asfloat(_54.Load<uint>((min((((_118 + 416u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
        uint _167 = min((((_118 + 672u) >> 5u) << 2u), 2147483584u);
        uint _181 = min((((_119 + 864u) >> 5u) << 2u), 2147483584u);
        uint _187 = min(asuint(asfloat(_54.Load<uint>((_181 >> 2u) * 4 + 0))), 999999u);
        uint _188 = _114 >> 1u;
        uint _194 = min((((_118 + 192u) >> 5u) << 2u), 2147483584u);
        uint _203 = heap_uav_raw(_162).Load<uint>(shifted(_162, (min(((gl_WorkGroupID.x + _103.w) * 4u), 2147483584u) >> 2u) * 4 + 0));
        uint _206 = WaveReadLaneFirst(asuint(asfloat(_203)));
        uint _211 = (_206 >> 22u) & 511u;
        uint _215 = _211 << 9u;
        uint _219 = (_117 & 4294967294u) | (_188 & 1u);
        float _228 = asfloat(heap_srv_raw(_187).Load<uint>(shifted(_187, (min(_215, 2147483584u) >> 2u) * 4 + 0)));
        float _234 = asfloat(heap_srv_raw(_187).Load<uint>(shifted(_187, (min((_215 + 4u), 2147483584u) >> 2u) * 4 + 0)));
        float _240 = asfloat(heap_srv_raw(_187).Load<uint>(shifted(_187, (min((_215 + 8u), 2147483584u) >> 2u) * 4 + 0)));
        uint _257 = min(asuint(asfloat(_54.Load<uint>((min((((_118 + 64u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
        uint _259 = (((_117 << 2u) & 4u) | (1u & _114)) + (2147483646u & _188);
        uint _261 = _259 >> 2u;
        bool _262 = 2u == _261;
        uint _263 = asuint(asfloat(heap_srv_raw(_187).Load<uint>(shifted(_187, (min((_215 | 84u), 2147483584u) >> 2u) * 4 + 0)))) & 511u;
        uint _264 = _206 & 2047u;
        uint _266 = _263 << 3u;
        uint _269 = (_206 >> 11u) & 2047u;
        uint _275 = asuint(asfloat(heap_srv_raw(_257).Load<uint>(shifted(_257, (min(_266, 2147483584u) >> 2u) * 4 + 0))));
        uint _282 = asuint(asfloat(heap_srv_raw(_257).Load<uint>(shifted(_257, (min((_266 + 4u), 2147483584u) >> 2u) * 4 + 0))));
        uint _283 = _264 + 1u;
        bool _285 = 3u == _261;
        uint _290 = (_262 || _285) ? (_269 + 1u) : _269;
        uint _291 = _285 ? _283 : (_262 ? _264 : ((1u == _261) ? _283 : _264));
        uint _302 = uint(int(_275 + (uint(int(_275) >> int(31u)) >> 29u)) >> int(3u)) + _291;
        uint _303 = uint(int(_282 + (uint(int(_282) >> int(31u)) >> 29u)) >> int(3u)) + _290;
        float4 _316 = heap_rwtex2d_float(min(asuint(asfloat(_54.Load<uint>((_167 >> 2u) * 4 + 0))), 999999u))[uint2(_302, _303)].xxxx;
        uint _320 = asuint(_316.x);
        uint _325 = min((((_119 + 768u) >> 5u) << 2u), 2147483584u);
        uint _335 = min((((_119 + 1728u) >> 5u) << 2u), 2147483584u);
        uint _345 = (_259 & 3u) | (_219 << 2u);
        bool _346 = 1u == (1u & (_320 >> 4u));
        uint _347 = (0u == (2u & _320)) ? uint(asfloat(asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_126 >> 2u) * 4 + 0))), 12u)).y)) : 0u;
        heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((_167 >> 2u) * 4 + 0))), 999999u))[uint2(_302, _303)] = 0.0f.xxxx;
        uint _364 = min((((_119 + 4384u) >> 5u) << 2u), 2147483584u);
        uint _393 = _291 << 3u;
        uint _394 = _290 << 3u;
        uint _403 = uint((uint64_t(_345) | (uint64_t(uint(int(_345) >> int(31u))) << 32ull)) << 2ull);
        uint _424 = min((((_119 + 3968u) >> 5u) << 2u), 2147483584u);
        uint _438 = min(asuint(asfloat(_54.Load<uint>((_325 >> 2u) * 4 + 0))), 999999u);
        uint _467 = ((_403 + 45832u) - 45832u) >> 2u;
        uint _470 = (_467 > 77u) ? 77u : _467;
        uint _473 = _85[_470];
        uint _475 = ((_403 + 45896u) - 45832u) >> 2u;
        uint _477 = (_475 > 77u) ? 77u : _475;
        uint _479 = _85[_477];
        float _480 = asfloat(heap_srv_raw(_438).Load<uint>(shifted(_438, (min(308u, 2147483584u) >> 2u) * 4 + 0))) * 0.5f;
        float _483 = 5.75904178619384765625f * _480;
        float _485 = 0.61803400516510009765625f * float((63u & _347) & 255u);
        float _487 = _485 + heap_tex2darray(min(asuint(asfloat(_54.Load<uint>((_364 >> 2u) * 4 + 0))), 999999u)).Load(int4(uint3(63u & _259, 63u & _219, 0u), 0u)).x;
        float _488 = frac(_487);
        float _493 = 4.0f * ((_488 >= 1.0f) ? 0.999999940395355224609375f : _488);
        uint _495 = uint(_493);
        uint _499 = ((_495 & 1u) | _393) + _473;
        uint _501 = ((_495 >> 1u) + _394) + _479;
        float4 _502 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_119 + 4672u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_499, _501), 0u));
        float4 _518 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_119 + 4000u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_499, _501), 0u));
        float _520 = _518.x;
        uint _521 = asuint(_520);
        uint _552 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_335 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_499, _501), 0u)).y);
        float4 _553 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_119 + 3008u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_499, _501), 0u));
        uint _556 = asuint(_553.y);
        uint _558 = asuint(_553.z);
        float _559 = _553.w;
        uint _560 = asuint(_559);
        uint _566 = min(asuint(asfloat(_54.Load<uint>((_194 >> 2u) * 4 + 0))), 999999u);
        uint _568 = min(68u, 2147483584u);
        float _573 = asfloat(heap_srv_raw(_566).Load<uint>(shifted(_566, (_568 >> 2u) * 4 + 0)));
        uint _574 = min(72u, 2147483584u);
        float _579 = asfloat(heap_srv_raw(_566).Load<uint>(shifted(_566, (_574 >> 2u) * 4 + 0)));
        uint _580 = min(76u, 2147483584u);
        float _585 = asfloat(heap_srv_raw(_566).Load<uint>(shifted(_566, (_580 >> 2u) * 4 + 0)));
        uint _586 = min(80u, 2147483584u);
        float _591 = asfloat(heap_srv_raw(_566).Load<uint>(shifted(_566, (_586 >> 2u) * 4 + 0)));
        uint _592 = min(40u, 2147483584u);
        float _597 = asfloat(heap_srv_raw(_566).Load<uint>(shifted(_566, (_592 >> 2u) * 4 + 0)));
        uint _598 = min(44u, 2147483584u);
        float _603 = asfloat(heap_srv_raw(_566).Load<uint>(shifted(_566, (_598 >> 2u) * 4 + 0)));
        uint _604 = min(48u, 2147483584u);
        float _609 = asfloat(heap_srv_raw(_566).Load<uint>(shifted(_566, (_604 >> 2u) * 4 + 0)));
        float4 _610 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_119 + 5056u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_499, _501), 0u));
        float _612 = _610.x;
        float _615 = _610.z;
        uint _616 = asuint(_615);
        float _617 = _610.w;
        uint _618 = asuint(_617);
        uint _619 = min(8u, 2147483584u);
        float _623 = asfloat(heap_srv_raw(_566).Load<uint>(shifted(_566, (_619 >> 2u) * 4 + 0)));
        uint _624 = min(12u, 2147483584u);
        uint _629 = min(16u, 2147483584u);
        float _633 = asfloat(heap_srv_raw(_566).Load<uint>(shifted(_566, (_629 >> 2u) * 4 + 0)));
        uint _634 = min(20u, 2147483584u);
        float _639 = asfloat(heap_srv_raw(_566).Load<uint>(shifted(_566, (_634 >> 2u) * 4 + 0)));
        uint _640 = min(24u, 2147483584u);
        float _645 = asfloat(heap_srv_raw(_566).Load<uint>(shifted(_566, (_640 >> 2u) * 4 + 0)));
        uint _646 = min(28u, 2147483584u);
        float _651 = asfloat(heap_srv_raw(_566).Load<uint>(shifted(_566, (_646 >> 2u) * 4 + 0)));
        uint _652 = min(32u, 2147483584u);
        float _657 = asfloat(heap_srv_raw(_566).Load<uint>(shifted(_566, (_652 >> 2u) * 4 + 0)));
        uint _658 = min(36u, 2147483584u);
        float _663 = asfloat(heap_srv_raw(_566).Load<uint>(shifted(_566, (_658 >> 2u) * 4 + 0)));
        float _664 = 255.0f * _502.y;
        float _666 = 255.0f * _502.z;
        float _667 = 255.0f * _502.w;
        float _668 = 255.0f * heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_119 + 2336u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_499, _501), 0u)).w;
        float _669 = 255.0f * _518.w;
        uint _673 = uint(_668);
        uint _676 = (uint(_666) << 8u) | uint(_664);
        float _681 = float(_501);
        float _686 = 0.5f + _681;
        float _688 = 0.00024420025874860584735870361328125f * float(4095u & _676);
        float _690 = _591 * _686;
        float _691 = 0.00024420025874860584735870361328125f * float((((uint(_667) << 16u) | _676) >> 12u) & 4095u);
        float _692 = _688 * 2.0f;
        float _694 = _692 + (-1.0f);
        float _696 = _690 * (-2.0f);
        float _698 = _696 + 1.0f;
        float _699 = _691 * 2.0f;
        float _700 = _699 + (-1.0f);
        float _702 = 1.0f - abs(_694);
        float _703 = _657 * _698;
        float _706 = _702 - abs(_700);
        float _707 = float(_499);
        float _709 = (-0.0f) - _706;
        float _717 = clamp(((asuint(_709) & 2147483647u) == 0u) ? _709 : max(_709, _709), 0.0f, 1.0f);
        float _718 = 0.5f + _707;
        float _719 = (-0.0f) - _717;
        float _722 = _585 * _718;
        float _723 = _700 + ((0.0f <= _700) ? _719 : _717);
        float _726 = _722 * 2.0f;
        float _727 = _726 + (-1.0f);
        float _728 = _639 * _698;
        float _729 = _603 * _698;
        float _730 = _694 + ((0.0f <= _694) ? _719 : _717);
        float _731 = _723 * _723;
        float _732 = _633 * _727;
        float _733 = _732 + _728;
        float _734 = _597 * _727;
        float _735 = _734 + _729;
        float _736 = _651 * _727;
        float _737 = _736 + _703;
        float _738 = 255.0f * _518.z;
        float _739 = _730 * _730;
        float _740 = _739 + _731;
        float _741 = _645 + _733;
        float _742 = _609 + _735;
        float _743 = _520 * 2.0f;
        float _744 = _743 + (-1.0f);
        float _747 = _706 * _706;
        float _748 = _747 + _740;
        float _749 = _663 + _737;
        uint _750 = asuint(_749);
        uint _751 = 31u & _673;
        float _753 = _744 * abs(_744);
        float _755 = rsqrt(_748);
        float _758 = _753 * _483;
        uint _759 = asuint(_758);
        uint _762 = (uint(_669) << 8u) | uint(_738);
        float _763 = _730 * _755;
        uint _764 = asuint(_763);
        float _765 = _723 * _755;
        uint _766 = asuint(_765);
        float _767 = _706 * _755;
        uint _768 = asuint(_767);
        uint _825;
        if (0u != _751)
        {
            uint _21847;
            if (1u != _751)
            {
                uint _21846;
                if (2u != _751)
                {
                    uint _21845;
                    if (3u != _751)
                    {
                        uint _21844;
                        if (4u != _751)
                        {
                            uint _21843;
                            if (5u != _751)
                            {
                                uint _21842;
                                if (6u != _751)
                                {
                                    uint _21841;
                                    if (7u != _751)
                                    {
                                        uint _21840;
                                        if (8u != _751)
                                        {
                                            uint _21839;
                                            if (9u != _751)
                                            {
                                                uint _21838;
                                                if (10u != _751)
                                                {
                                                    uint _21837;
                                                    if (11u != _751)
                                                    {
                                                        uint _21836;
                                                        if (12u != _751)
                                                        {
                                                            uint _21835;
                                                            if (28u != _751)
                                                            {
                                                                uint _21834;
                                                                if (29u != _751)
                                                                {
                                                                    uint _21833;
                                                                    if (13u != _751)
                                                                    {
                                                                        uint _21832;
                                                                        if (14u != _751)
                                                                        {
                                                                            uint _21831;
                                                                            if (15u != _751)
                                                                            {
                                                                                uint _21830;
                                                                                if (16u != _751)
                                                                                {
                                                                                    uint _21829;
                                                                                    if (17u != _751)
                                                                                    {
                                                                                        uint _21828;
                                                                                        if (18u != _751)
                                                                                        {
                                                                                            uint _21827;
                                                                                            if (19u != _751)
                                                                                            {
                                                                                                uint _21826;
                                                                                                if (20u != _751)
                                                                                                {
                                                                                                    uint _21825;
                                                                                                    if (21u != _751)
                                                                                                    {
                                                                                                        uint _21824;
                                                                                                        if (22u != _751)
                                                                                                        {
                                                                                                            uint _21823;
                                                                                                            if (23u != _751)
                                                                                                            {
                                                                                                                bool _804 = 24u != _751;
                                                                                                                bool _808 = 25u != _751;
                                                                                                                bool _812 = _804 && _808;
                                                                                                                _21823 = _812 ? ((_804 && (_808 && (26u != _751))) ? (_812 ? ((_804 && (_808 && (27u == _751))) ? 135184u : 0u) : asuint(_723)) : 135168u) : (_804 ? 33280u : 32832u);
                                                                                                            }
                                                                                                            else
                                                                                                            {
                                                                                                                _21823 = 576u;
                                                                                                            }
                                                                                                            _21824 = _21823;
                                                                                                        }
                                                                                                        else
                                                                                                        {
                                                                                                            _21824 = 1570u;
                                                                                                        }
                                                                                                        _21825 = _21824;
                                                                                                    }
                                                                                                    else
                                                                                                    {
                                                                                                        _21825 = 1058u;
                                                                                                    }
                                                                                                    _21826 = _21825;
                                                                                                }
                                                                                                else
                                                                                                {
                                                                                                    _21826 = 10u;
                                                                                                }
                                                                                                _21827 = _21826;
                                                                                            }
                                                                                            else
                                                                                            {
                                                                                                _21827 = 44u;
                                                                                            }
                                                                                            _21828 = _21827;
                                                                                        }
                                                                                        else
                                                                                        {
                                                                                            _21828 = 12u;
                                                                                        }
                                                                                        _21829 = _21828;
                                                                                    }
                                                                                    else
                                                                                    {
                                                                                        _21829 = 4097u;
                                                                                    }
                                                                                    _21830 = _21829;
                                                                                }
                                                                                else
                                                                                {
                                                                                    _21830 = 3u;
                                                                                }
                                                                                _21831 = _21830;
                                                                            }
                                                                            else
                                                                            {
                                                                                _21831 = 98305u;
                                                                            }
                                                                            _21832 = _21831;
                                                                        }
                                                                        else
                                                                        {
                                                                            _21832 = 32769u;
                                                                        }
                                                                        _21833 = _21832;
                                                                    }
                                                                    else
                                                                    {
                                                                        _21833 = 5u;
                                                                    }
                                                                    _21834 = _21833;
                                                                }
                                                                else
                                                                {
                                                                    _21834 = 8224u;
                                                                }
                                                                _21835 = _21834;
                                                            }
                                                            else
                                                            {
                                                                _21835 = 262144u;
                                                            }
                                                            _21836 = _21835;
                                                        }
                                                        else
                                                        {
                                                            _21836 = 98304u;
                                                        }
                                                        _21837 = _21836;
                                                    }
                                                    else
                                                    {
                                                        _21837 = 32768u;
                                                    }
                                                    _21838 = _21837;
                                                }
                                                else
                                                {
                                                    _21838 = 16384u;
                                                }
                                                _21839 = _21838;
                                            }
                                            else
                                            {
                                                _21839 = 512u;
                                            }
                                            _21840 = _21839;
                                        }
                                        else
                                        {
                                            _21840 = 4096u;
                                        }
                                        _21841 = _21840;
                                    }
                                    else
                                    {
                                        _21841 = 8u;
                                    }
                                    _21842 = _21841;
                                }
                                else
                                {
                                    _21842 = 128u;
                                }
                                _21843 = _21842;
                            }
                            else
                            {
                                _21843 = 16u;
                            }
                            _21844 = _21843;
                        }
                        else
                        {
                            _21844 = 64u;
                        }
                        _21845 = _21844;
                    }
                    else
                    {
                        _21845 = 2u;
                    }
                    _21846 = _21845;
                }
                else
                {
                    _21846 = 4u;
                }
                _21847 = _21846;
            }
            else
            {
                _21847 = 1u;
            }
            _825 = _21847;
        }
        else
        {
            _825 = 0u;
        }
        float _839 = float(int(_499));
        float _840 = _573 + (-1.0f);
        float _841 = _579 + (-1.0f);
        float _842 = float(int(_501));
        uint _848 = min(asuint(asfloat(_54.Load<uint>((_424 >> 2u) * 4 + 0))), 999999u);
        uint _865 = uint(int(_841));
        uint _866 = uint(int(_840));
        float _867 = asfloat(heap_srv_raw(_566).Load<uint>(shifted(_566, (_624 >> 2u) * 4 + 0))) + 1.0f;
        float _868 = 0.5f + _839;
        uint _869 = (_839 == _840) ? 4294967295u : 1u;
        uint _873 = (int(_501) < int(0u)) ? _501 : 0u;
        uint _875 = (int(_501) > int(0u)) ? _501 : 0u;
        uint _877 = (int(_875) < int(_865)) ? _875 : _865;
        float _881 = _867 - asfloat(2147483647u & asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_424 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_499, _501), 0u)).x));
        float _882 = 0.5f + _842;
        uint _883 = _869 + _499;
        uint _884 = (_842 == _841) ? 4294967295u : 1u;
        float _885 = _585 * _868;
        float _886 = float(int(_869));
        float _887 = _591 * _882;
        uint _889 = (int(_883) < int(0u)) ? _883 : 0u;
        uint _891 = (int(_883) > int(0u)) ? _883 : 0u;
        uint _893 = (int(_891) < int(_866)) ? _891 : _866;
        uint _896 = _884 + _501;
        uint _898 = (int(_499) < int(0u)) ? _499 : 0u;
        uint _900 = (int(_499) > int(0u)) ? _499 : 0u;
        uint _902 = (int(_900) < int(_866)) ? _900 : _866;
        float _905 = float(int(_884));
        float _906 = _887 * (-2.0f);
        float _907 = _906 + 1.0f;
        float _908 = 1.0f / _881;
        uint _910 = (int(_896) < int(0u)) ? _896 : 0u;
        uint _912 = (int(_896) > int(0u)) ? _896 : 0u;
        uint _914 = (int(_912) < int(_865)) ? _912 : _865;
        float _920 = _905 + _905;
        float _921 = _885 * 2.0f;
        float _922 = _921 + (-1.0f);
        float _923 = _886 + _886;
        float4 _927 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_119 + 3488u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_499, _501), 0u));
        float _932 = _927.w;
        float _934 = 0.0f * _591;
        float _935 = _934 + _907;
        float _936 = (-0.0f) - _920;
        float _937 = _936 * _591;
        float _938 = _937 + _907;
        float _939 = _585 * _923;
        float _940 = _939 + _922;
        float _941 = (-0.0f) - _585;
        float _942 = _941 * 0.0f;
        float _943 = _942 + _922;
        float _944 = _623 * _908;
        uint _945 = asuint(_944);
        float _946 = _639 * _935;
        float _947 = _657 * _935;
        float _948 = _603 * _935;
        float _949 = _639 * _938;
        float _950 = _657 * _938;
        float _951 = _603 * _938;
        float _952 = _741 * _944;
        float _953 = _952 + 0.0f;
        float _954 = _597 * _940;
        float _955 = _954 + _948;
        float _956 = _633 * _943;
        float _957 = _956 + _949;
        float _958 = _742 * _944;
        float _959 = _958 + 0.0f;
        float _960 = _597 * _943;
        float _961 = _960 + _951;
        float _962 = _633 * _940;
        float _963 = _962 + _946;
        float _964 = _651 * _940;
        float _965 = _964 + _947;
        float _966 = _651 * _943;
        float _967 = _966 + _950;
        float _968 = _609 + _955;
        float _969 = _645 + _957;
        float _970 = _749 * _944;
        float _971 = _970 + 0.0f;
        float _972 = _663 + _965;
        float _973 = _609 + _961;
        uint4 _983 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_126 >> 2u) * 4 + 0))), 5u));
        uint _984 = _983.y;
        float _986 = _867 - abs(heap_tex2d(_848).Load(int3(uint2((int(_889) > int(_893)) ? _889 : _893, (int(_873) > int(_877)) ? _873 : _877), 0u)).x);
        float _988 = _867 - abs(heap_tex2d(_848).Load(int3(uint2((int(_898) > int(_902)) ? _898 : _902, (int(_910) > int(_914)) ? _910 : _914), 0u)).x);
        float _989 = 255.0f * _927.x;
        float _990 = 255.0f * _927.y;
        float _991 = 1.0f / _986;
        float _992 = 255.0f * _927.z;
        float _993 = _645 + _963;
        float _996 = 1.0f / _988;
        uint _999 = (uint(_990) << 8u) | uint(_989);
        float _1000 = _623 * _991;
        float _1001 = _663 + _967;
        float _1004 = _623 * _996;
        float _1006 = (-0.0f) - _959;
        float _1007 = _1000 * _968;
        float _1008 = _1007 + _1006;
        float _1009 = (-0.0f) - _953;
        float _1010 = _1000 * _993;
        float _1011 = _1010 + _1009;
        float _1014 = _1004 * _969;
        float _1015 = _1014 + _1009;
        float _1017 = (-0.0f) - _971;
        float _1018 = _1000 * _972;
        float _1019 = _1018 + _1017;
        float _1020 = _1004 * _973;
        float _1021 = _1020 + _1006;
        float _1022 = _1004 * _1001;
        float _1023 = _1022 + _1017;
        float _1024 = _1008 * _1015;
        float _1026 = 0.00024420025874860584735870361328125f * float(4095u & _999);
        float _1027 = _1019 * _1021;
        float _1028 = _1011 * _1023;
        float _1029 = (-0.0f) - _1024;
        float _1030 = _1011 * _1021;
        float _1031 = _1030 + _1029;
        float _1032 = 0.00024420025874860584735870361328125f * float((((uint(_992) << 16u) | _999) >> 12u) & 4095u);
        float _1033 = _1026 * 2.0f;
        float _1034 = _1033 + (-1.0f);
        float _1035 = (-0.0f) - _1027;
        float _1036 = _1008 * _1023;
        float _1037 = _1036 + _1035;
        float _1038 = (-0.0f) - _1028;
        float _1039 = _1019 * _1015;
        float _1040 = _1039 + _1038;
        float _1041 = _1031 * _1031;
        float _1042 = _1032 * 2.0f;
        float _1043 = _1042 + (-1.0f);
        float _1045 = 1.0f - abs(_1034);
        float _1047 = _1037 * _1037;
        float _1048 = _1047 + _1041;
        float _1051 = _1045 - abs(_1043);
        float _1053 = _1040 * _1040;
        float _1054 = _1053 + _1048;
        float _1055 = (-0.0f) - _1051;
        float _1061 = clamp(((asuint(_1055) & 2147483647u) == 0u) ? _1055 : max(_1055, _1055), 0.0f, 1.0f);
        uint _1062 = asuint(_1061);
        float _1063 = rsqrt(_1054);
        float _1064 = (-0.0f) - _1061;
        float _1067 = _1043 + ((0.0f <= _1043) ? _1064 : _1061);
        float _1072 = _1063 * _1031;
        float _1073 = _1063 * _1037;
        float _1074 = _1063 * _1040;
        float _1076 = asfloat((_869 != _884) ? 3212836864u : 1065353216u);
        float _1077 = _1076 * _1072;
        float _1079 = _1076 * _1073;
        float _1080 = _1076 * _1074;
        uint _1081 = 7u & _552;
        float _1082 = _1034 + ((0.0f <= _1034) ? _1064 : _1061);
        float _1083 = _1067 * _1067;
        float _1084 = _1077 * _1077;
        bool _1085 = 4u == _1081;
        float _1086 = 1.0f - _932;
        uint _1087 = asuint(_1086);
        float _1088 = _1082 * _1082;
        float _1089 = _1088 + _1083;
        float _1090 = _1079 * _1079;
        float _1091 = _1090 + _1084;
        float _1092 = _1051 * _1051;
        float _1093 = _1092 + _1089;
        float _1094 = _1080 * _1080;
        float _1095 = _1094 + _1091;
        float _1096 = rsqrt(_1093);
        uint _1097 = asuint(_1096);
        float _1098 = rsqrt(_1095);
        float _1099 = _1082 * _1096;
        uint _1100 = asuint(_1099);
        float _1101 = _1067 * _1096;
        uint _1102 = asuint(_1101);
        float _1103 = _1051 * _1096;
        uint _1104 = asuint(_1103);
        float _1105 = _1098 * _1079;
        float _1106 = _1098 * _1077;
        float _1107 = _1098 * _1080;
        bool _1108 = 0u == (128u & _825);
        uint _1828;
        uint _1829;
        uint _1830;
        uint _1831;
        uint _1832;
        uint _1833;
        uint _1834;
        uint _1835;
        uint _1836;
        uint _1837;
        uint _1838;
        uint _1839;
        uint _1840;
        if (_1108)
        {
            uint _1109 = 9216u & _825;
            bool _1111 = 0u == _1109;
            uint _1279;
            uint _1280;
            uint _1281;
            uint _1282;
            uint _1283;
            if (_1111)
            {
                uint _1112 = 5u & _825;
                bool _1113 = 5u == _1112;
                uint _1114 = _1113 ? _825 : _1062;
                uint _1115 = _1113 ? 0u : _1109;
                uint _1116 = _1113 ? 0u : _1112;
                uint _21788;
                uint _21792;
                uint _21796;
                uint _21800;
                uint _21804;
                if (_1113)
                {
                    _21788 = _1116;
                    _21792 = _558;
                    _21796 = _1116;
                    _21800 = _1115;
                    _21804 = _1114;
                }
                else
                {
                    uint _1117 = 32769u & _825;
                    bool _1118 = 32769u == _1117;
                    uint _1119 = _1118 ? _825 : _1114;
                    uint _1120 = _1118 ? 0u : _1115;
                    uint _1121 = _1118 ? 0u : _1117;
                    uint _21787;
                    uint _21791;
                    uint _21795;
                    uint _21799;
                    uint _21803;
                    if (_1118)
                    {
                        _21787 = _1121;
                        _21791 = _558;
                        _21795 = _1121;
                        _21799 = _1120;
                        _21803 = _1119;
                    }
                    else
                    {
                        uint _1122 = 3u & _825;
                        bool _1123 = 3u == _1122;
                        uint _1124 = _1123 ? _825 : _1119;
                        uint _1125 = _1123 ? 0u : _1120;
                        uint _1126 = _1123 ? 0u : _1122;
                        uint _21786;
                        uint _21790;
                        uint _21794;
                        uint _21798;
                        uint _21802;
                        if (_1123)
                        {
                            _21786 = _1126;
                            _21790 = _558;
                            _21794 = _1126;
                            _21798 = _1125;
                            _21802 = _1124;
                        }
                        else
                        {
                            uint _1127 = 4097u & _825;
                            bool _1128 = 4097u == _1127;
                            uint _1129 = _1128 ? _825 : _1124;
                            uint _1130 = _1128 ? 0u : _1125;
                            uint _1131 = _1128 ? 0u : _1127;
                            uint _21785;
                            uint _21789;
                            uint _21793;
                            uint _21797;
                            uint _21801;
                            if (_1128)
                            {
                                _21785 = _1131;
                                _21789 = _558;
                                _21793 = _1131;
                                _21797 = _1130;
                                _21801 = _1129;
                            }
                            else
                            {
                                bool _1133 = 12u == (12u & _825);
                                uint _1179;
                                uint _1180;
                                uint _1181;
                                if (_1133)
                                {
                                    bool _1135 = 0u == (32u & _825);
                                    uint _1136 = _1135 ? 0u : _1130;
                                    uint _1174;
                                    uint _1175;
                                    if (_1135)
                                    {
                                        _1174 = _558;
                                        _1175 = _1136;
                                    }
                                    else
                                    {
                                        float _1137 = 255.0f * _615;
                                        float _1138 = 255.0f * _617;
                                        uint _1140 = uint(_1138);
                                        bool _1143 = 32767u < ((_1140 << 8u) + uint(_1137));
                                        uint _1159;
                                        if (_1143)
                                        {
                                            uint _1150 = min(asuint(asfloat(_54.Load<uint>((_325 >> 2u) * 4 + 0))), 999999u);
                                            _1159 = asuint(asfloat(heap_srv_raw(_1150).Load<uint>(shifted(_1150, (min(1504u, 2147483584u) >> 2u) * 4 + 0))));
                                        }
                                        else
                                        {
                                            _1159 = _1136;
                                        }
                                        uint _21821;
                                        uint _21822;
                                        if (_1143)
                                        {
                                            _21821 = _1140;
                                            _21822 = _1159;
                                        }
                                        else
                                        {
                                            uint _1165 = min(asuint(asfloat(_54.Load<uint>((_325 >> 2u) * 4 + 0))), 999999u);
                                            _21821 = _1140;
                                            _21822 = asuint(asfloat(heap_srv_raw(_1165).Load<uint>(shifted(_1165, (min(1508u, 2147483584u) >> 2u) * 4 + 0))));
                                        }
                                        _1174 = _21821;
                                        _1175 = _21822;
                                    }
                                    _1179 = _1174;
                                    _1180 = _1175;
                                    _1181 = (0.0f < _559) ? (16u | _825) : _825;
                                }
                                else
                                {
                                    _1179 = _558;
                                    _1180 = _1130;
                                    _1181 = _1129;
                                }
                                uint _1271;
                                uint _1272;
                                uint _1273;
                                uint _1274;
                                if (_1133)
                                {
                                    _1271 = _1179;
                                    _1272 = _560;
                                    _1273 = _1180;
                                    _1274 = _1181;
                                }
                                else
                                {
                                    uint _1182 = 10u & _825;
                                    bool _1183 = 10u == _1182;
                                    uint _1184 = 16u | _825;
                                    bool _1186 = 0.0f < _559;
                                    uint _21805;
                                    uint _21806;
                                    uint _21808;
                                    if (_1183)
                                    {
                                        _21805 = _1179;
                                        _21806 = _560;
                                        _21808 = _1183 ? ((_1183 && _1186) ? (_1183 ? _1184 : _1182) : _825) : _1181;
                                    }
                                    else
                                    {
                                        uint _1190 = 32832u & _825;
                                        uint _1265;
                                        uint _1266;
                                        uint _1267;
                                        if (32832u != _1190)
                                        {
                                            uint _1192 = 4096u & _825;
                                            bool _1193 = 0u == _1192;
                                            uint _1239;
                                            uint _1240;
                                            uint _1241;
                                            if (_1193)
                                            {
                                                uint _1194 = 16u & _825;
                                                bool _1195 = 0u == _1194;
                                                uint _1215;
                                                uint _1216;
                                                uint _1217;
                                                if (_1195)
                                                {
                                                    uint _1196 = 16896u & _825;
                                                    uint _21818;
                                                    uint _21819;
                                                    uint _21820;
                                                    if (0u == _1196)
                                                    {
                                                        uint _1199 = 1u & _825;
                                                        bool _1200 = 0u == _1199;
                                                        uint _1202 = _1200 ? _1184 : _1196;
                                                        bool _1204 = _1200 && ((0u != _825) && _1186);
                                                        bool _1209 = !_1200;
                                                        _21818 = _1209 ? 0u : (_1200 ? (_1204 ? _560 : 0u) : _1199);
                                                        _21819 = _1202;
                                                        _21820 = _1209 ? _825 : (_1200 ? (_1204 ? _1202 : _825) : _825);
                                                    }
                                                    else
                                                    {
                                                        _21818 = 0u;
                                                        _21819 = _1196;
                                                        _21820 = _825;
                                                    }
                                                    _1215 = _21818;
                                                    _1216 = _21819;
                                                    _1217 = _21820;
                                                }
                                                else
                                                {
                                                    _1215 = _1194;
                                                    _1216 = _1190;
                                                    _1217 = _825;
                                                }
                                                uint _21815;
                                                uint _21816;
                                                uint _21817;
                                                if (_1195)
                                                {
                                                    _21815 = _1215;
                                                    _21816 = _1216;
                                                    _21817 = _1217;
                                                }
                                                else
                                                {
                                                    bool _1218 = 27u == _751;
                                                    float _1219 = 255.0f * _559;
                                                    float _1233 = 0.066666670143604278564453125f * asfloat(_1218 ? asuint(float((_1218 ? (((_1218 ? uint(asfloat(_1218 ? asuint(_1219) : _1215)) : _1215) >> 4u) & 15u) : _1215) & 255u)) : _1215);
                                                    _21815 = _1218 ? asuint(_1233) : _560;
                                                    _21816 = _1216;
                                                    _21817 = _825;
                                                }
                                                _1239 = _21815;
                                                _1240 = _21816;
                                                _1241 = _21817;
                                            }
                                            else
                                            {
                                                _1239 = _1192;
                                                _1240 = _1190;
                                                _1241 = _825;
                                            }
                                            uint _21810;
                                            uint _21812;
                                            uint _21814;
                                            if (_1193)
                                            {
                                                _21810 = _1239;
                                                _21812 = _1240;
                                                _21814 = _1241;
                                            }
                                            else
                                            {
                                                uint _1243 = 1u & (_825 >> 17u);
                                                uint _21809;
                                                uint _21811;
                                                uint _21813;
                                                if (1u == _1243)
                                                {
                                                    float _1245 = 255.0f * _559;
                                                    uint _1249 = uint((_559 == 0.0f) ? 0.0f : _1245);
                                                    bool _1251 = 1u == (1u & (_825 >> 4u));
                                                    float _1260 = 0.066666670143604278564453125f * asfloat(_1251 ? asuint(float((_1251 ? ((_1249 >> 4u) & 15u) : 0u) & 255u)) : 0u);
                                                    _21809 = _1251 ? asuint(_1260) : 0u;
                                                    _21811 = _1249;
                                                    _21813 = _825;
                                                }
                                                else
                                                {
                                                    _21809 = 0u;
                                                    _21811 = _1243;
                                                    _21813 = _825;
                                                }
                                                _21810 = _21809;
                                                _21812 = _21811;
                                                _21814 = _21813;
                                            }
                                            _1265 = _21810;
                                            _1266 = _21812;
                                            _1267 = _21814;
                                        }
                                        else
                                        {
                                            _1265 = 0u;
                                            _1266 = _1190;
                                            _1267 = _825;
                                        }
                                        _21805 = _1266;
                                        _21806 = _1265;
                                        _21808 = _1267;
                                    }
                                    _1271 = _21805;
                                    _1272 = _21806;
                                    _1273 = 0u;
                                    _1274 = _21808;
                                }
                                _21785 = _1272;
                                _21789 = _1271;
                                _21793 = _1272;
                                _21797 = _1273;
                                _21801 = _1274;
                            }
                            _21786 = _21785;
                            _21790 = _21789;
                            _21794 = _21793;
                            _21798 = _21797;
                            _21802 = _21801;
                        }
                        _21787 = _21786;
                        _21791 = _21790;
                        _21795 = _21794;
                        _21799 = _21798;
                        _21803 = _21802;
                    }
                    _21788 = _21787;
                    _21792 = _21791;
                    _21796 = _21795;
                    _21800 = _21799;
                    _21804 = _21803;
                }
                _1279 = _21788;
                _1280 = _21792;
                _1281 = _21796;
                _1282 = _21800;
                _1283 = _21804;
            }
            else
            {
                _1279 = _556;
                _1280 = _558;
                _1281 = _560;
                _1282 = _1109;
                _1283 = _1062;
            }
            uint _21734;
            uint _21735;
            uint _21736;
            uint _21737;
            uint _21738;
            uint _21740;
            uint _21741;
            uint _21742;
            uint _21744;
            uint _21745;
            if (_1111)
            {
                _21734 = _759;
                _21735 = _1283;
                _21736 = _764;
                _21737 = _768;
                _21738 = _766;
                _21740 = _616;
                _21741 = _1281;
                _21742 = _1282;
                _21744 = _1097;
                _21745 = _750;
            }
            else
            {
                float _1297 = _573 * _681;
                float _1298 = _1297 + _707;
                uint _1299 = uint(_1298);
                uint _1308 = (1u << (_1299 & 31u)) & asuint(heap_buf(min(asuint(asfloat(_54.Load<uint>((min((((_119 + 416u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(min((_1299 >> 5u), 134217727u)).x);
                uint _1309 = 8192u & _825;
                bool _1311 = 0u != _1308;
                bool _1312 = 0u == _1309;
                uint _1706;
                uint _1707;
                uint _1708;
                uint _1709;
                uint _1710;
                uint _1711;
                uint _1712;
                uint _1713;
                uint _1714;
                uint _1715;
                uint _1716;
                uint _1717;
                uint _1718;
                uint _1719;
                uint _1720;
                if (_1312)
                {
                    uint _21758;
                    uint _21759;
                    uint _21761;
                    uint _21762;
                    uint _21763;
                    uint _21764;
                    uint _21765;
                    uint _21766;
                    uint _21767;
                    uint _21768;
                    uint _21769;
                    uint _21770;
                    uint _21771;
                    uint _21772;
                    if (1u == (1u & (_825 >> 10u)))
                    {
                        float _1316 = 255.0f * _520;
                        float _1317 = 255.0f * _610.y;
                        uint _1323 = min(asuint(asfloat(_54.Load<uint>((_325 >> 2u) * 4 + 0))), 999999u);
                        float _1333 = 255.0f * _612;
                        uint _1334 = uint(_1317);
                        uint _1341 = ((_1334 << 8u) & 1792u) | uint(_1333);
                        bool _1345 = 2047u != _1341;
                        uint _1523;
                        uint _1524;
                        uint _1525;
                        uint _1526;
                        uint _1527;
                        uint _1528;
                        uint _1529;
                        uint _1530;
                        uint _1531;
                        uint _1532;
                        uint _1533;
                        uint _1534;
                        if (_1345)
                        {
                            uint _1356 = min(asuint(asfloat(_54.Load<uint>((min((((_119 + 992u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
                            uint _1357 = _1341 * 32u;
                            uint _1360 = min(_1357, 2147483584u) >> 2u;
                            float3 _1371 = asfloat(uint3(heap_srv_raw(_1356).Load<uint>(shifted(_1356, _1360 * 4 + 0)), heap_srv_raw(_1356).Load<uint>(shifted(_1356, (_1360 + 1u) * 4 + 0)), heap_srv_raw(_1356).Load<uint>(shifted(_1356, (_1360 + 2u) * 4 + 0))));
                            float _1372 = _1371.x;
                            float _1373 = _1371.y;
                            float _1374 = _1371.z;
                            uint _1377 = min((_1357 + 12u), 2147483584u) >> 2u;
                            float3 _1387 = asfloat(uint3(heap_srv_raw(_1356).Load<uint>(shifted(_1356, _1377 * 4 + 0)), heap_srv_raw(_1356).Load<uint>(shifted(_1356, (_1377 + 1u) * 4 + 0)), heap_srv_raw(_1356).Load<uint>(shifted(_1356, (_1377 + 2u) * 4 + 0))));
                            float _1388 = _1387.x;
                            uint _1389 = asuint(_1388);
                            float _1390 = _1387.y;
                            uint _1391 = asuint(_1390);
                            float _1392 = _1387.z;
                            uint _1393 = asuint(_1392);
                            float _1394 = _1373 * _1390;
                            float _1395 = _1372 * _1388;
                            float _1396 = _1395 + _1394;
                            float _1397 = _1374 * _1392;
                            float _1398 = _1397 + _1396;
                            float _1399 = (-0.0f) - _1390;
                            float _1400 = _1399 * _1398;
                            float _1401 = _1400 + _1373;
                            float _1402 = (-0.0f) - _1388;
                            float _1403 = _1402 * _1398;
                            float _1404 = _1403 + _1372;
                            float _1405 = (-0.0f) - _1392;
                            float _1406 = _1405 * _1398;
                            float _1407 = _1406 + _1374;
                            float _1408 = _1401 * _1401;
                            float _1409 = _1404 * _1404;
                            float _1410 = _1409 + _1408;
                            float _1411 = _1407 * _1407;
                            float _1412 = _1411 + _1410;
                            float _1413 = rsqrt(_1412);
                            float _1414 = _1404 * _1413;
                            uint _1415 = asuint(_1414);
                            float _1416 = _1401 * _1413;
                            uint _1417 = asuint(_1416);
                            float _1418 = _1407 * _1413;
                            uint _1419 = asuint(_1418);
                            float _1420 = _1372 * _1392;
                            float _1421 = _1374 * _1390;
                            float _1422 = (-0.0f) - _1420;
                            float _1423 = _1374 * _1388;
                            float _1424 = _1423 + _1422;
                            float _1425 = (-0.0f) - _1421;
                            float _1426 = _1373 * _1392;
                            float _1427 = _1426 + _1425;
                            float _1428 = _1373 * _1388;
                            float _1429 = _1424 * _1424;
                            float _1430 = (-0.0f) - _1428;
                            float _1431 = _1372 * _1390;
                            float _1432 = _1431 + _1430;
                            float _1433 = _1427 * _1427;
                            float _1434 = _1433 + _1429;
                            float _1435 = _1432 * _1432;
                            float _1436 = _1435 + _1434;
                            float _1437 = rsqrt(_1436);
                            float _1438 = _1437 * _1427;
                            uint _1439 = asuint(_1438);
                            float _1440 = _1437 * _1424;
                            uint _1441 = asuint(_1440);
                            float _1442 = _1437 * _1432;
                            uint _1443 = asuint(_1442);
                            uint _21773;
                            uint _21774;
                            uint _21775;
                            uint _21776;
                            uint _21777;
                            uint _21778;
                            uint _21779;
                            uint _21780;
                            uint _21781;
                            uint _21782;
                            uint _21783;
                            uint _21784;
                            if (1.0f > _615)
                            {
                                uint4 _1459 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((min((((_119 + 5568u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 3u));
                                float _1475 = 1.0f - _615;
                                float _1476 = asfloat(_1459.w);
                                float _1478 = _1476 * asfloat(_1279);
                                float _1480 = _1476 * asfloat(_1280);
                                float4 _1484 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_119 + 1472u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).SampleLevel(_74, float2(_1478, _1480), 0.0f);
                                float _1489 = _1484.y * 2.0f;
                                float _1490 = _1489 + (-1.0f);
                                float _1491 = _1484.x * 2.0f;
                                float _1492 = _1491 + (-1.0f);
                                float _1493 = asfloat(_1459.z);
                                float _1494 = _1493 * _1490;
                                float _1495 = _1493 * _1492;
                                float _1496 = _1440 * _1494;
                                float _1497 = _1438 * _1494;
                                float _1498 = _1442 * _1494;
                                float _1499 = _1416 * _1495;
                                float _1500 = _1499 + _1496;
                                float _1501 = _1414 * _1495;
                                float _1502 = _1501 + _1497;
                                float _1503 = _1418 * _1495;
                                float _1504 = _1503 + _1498;
                                float _1505 = _1475 * _1500;
                                float _1506 = _1505 + _765;
                                float _1507 = _1475 * _1502;
                                float _1508 = _1507 + _763;
                                float _1509 = _1475 * _1504;
                                float _1510 = _1509 + _767;
                                float _1511 = _1506 * _1506;
                                float _1512 = _1508 * _1508;
                                float _1513 = _1512 + _1511;
                                float _1514 = _1510 * _1510;
                                float _1515 = _1514 + _1513;
                                float _1516 = rsqrt(_1515);
                                float _1517 = _1516 * _1508;
                                float _1519 = _1516 * _1506;
                                float _1521 = _1516 * _1510;
                                _21773 = _1419;
                                _21774 = _1415;
                                _21775 = _1417;
                                _21776 = asuint(_1521);
                                _21777 = _1389;
                                _21778 = _1391;
                                _21779 = _1393;
                                _21780 = _1443;
                                _21781 = _1439;
                                _21782 = _1441;
                                _21783 = asuint(_1519);
                                _21784 = asuint(_1517);
                            }
                            else
                            {
                                _21773 = _1419;
                                _21774 = _1415;
                                _21775 = _1417;
                                _21776 = _768;
                                _21777 = _1389;
                                _21778 = _1391;
                                _21779 = _1393;
                                _21780 = _1443;
                                _21781 = _1439;
                                _21782 = _1441;
                                _21783 = _766;
                                _21784 = _764;
                            }
                            _1523 = _21773;
                            _1524 = _21774;
                            _1525 = _21775;
                            _1526 = _21776;
                            _1527 = _21777;
                            _1528 = _21778;
                            _1529 = _21779;
                            _1530 = _21780;
                            _1531 = _21781;
                            _1532 = _21782;
                            _1533 = _21783;
                            _1534 = _21784;
                        }
                        else
                        {
                            _1523 = 0u;
                            _1524 = 1065353216u;
                            _1525 = 0u;
                            _1526 = _768;
                            _1527 = 0u;
                            _1528 = 0u;
                            _1529 = 1065353216u;
                            _1530 = 0u;
                            _1531 = 0u;
                            _1532 = 1065353216u;
                            _1533 = _766;
                            _1534 = _764;
                        }
                        float _1535 = asfloat(_1534);
                        float _1536 = _1099 - _1535;
                        float _1538 = asfloat(_1533);
                        float _1539 = _1101 - _1538;
                        float _1540 = asfloat(_1526);
                        float _1541 = _1103 - _1540;
                        float _1542 = asfloat((0u == (8u & _1334)) ? _616 : 0u);
                        float _1545 = _1086 * _1536;
                        float _1546 = _1545 + _1535;
                        float _1547 = _1086 * _1539;
                        float _1548 = _1547 + _1538;
                        float _1549 = _1086 * _1541;
                        float _1550 = _1549 + _1540;
                        float _1551 = _1548 * _1548;
                        float _1552 = _1546 * _1546;
                        float _1553 = _1552 + _1551;
                        float _1554 = _1550 * _1550;
                        float _1555 = _1554 + _1553;
                        float _1556 = rsqrt(_1555);
                        float _1557 = _1546 * _1556;
                        float _1559 = _1548 * _1556;
                        float _1561 = _1550 * _1556;
                        uint _1687;
                        uint _1688;
                        uint _1689;
                        uint _1690;
                        uint _1691;
                        if ((0.01960784383118152618408203125f < _1542) ? (!_1345) : true)
                        {
                            _1687 = asuint(_1536);
                            _1688 = 1u | _825;
                            _1689 = _764;
                            _1690 = _766;
                            _1691 = _768;
                        }
                        else
                        {
                            float _1568 = asfloat(_1280) * 2.0f;
                            float _1569 = _1568 + (-1.0f);
                            float _1571 = asfloat(_1279) * 2.0f;
                            float _1572 = _1571 + (-1.0f);
                            uint4 _1586 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((min((((_119 + 5568u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 5u));
                            float _1593 = _1569 * asfloat(_1532);
                            float _1594 = _1569 * _1569;
                            float _1596 = _1569 * asfloat(_1531);
                            float _1598 = _1569 * asfloat(_1530);
                            float _1600 = _1572 * asfloat(_1525);
                            float _1601 = _1600 + _1593;
                            float _1602 = _1572 * _1572;
                            float _1603 = _1602 + _1594;
                            float _1605 = _1572 * asfloat(_1524);
                            float _1606 = _1605 + _1596;
                            float _1608 = _1572 * asfloat(_1523);
                            float _1609 = _1608 + _1598;
                            float _1610 = _1601 * _1601;
                            float _1612 = _1606 * _1606;
                            float _1613 = _1612 + _1610;
                            float _1614 = _1609 * _1609;
                            float _1615 = _1614 + _1613;
                            float _1617 = sqrt(_1603) * asfloat(_1586.x);
                            float _1621 = (-0.0f) - rsqrt(_1615);
                            float _1622 = asfloat(_1528);
                            float _1623 = (-0.0f) - _1622;
                            float _1624 = _1601 * _1621;
                            float _1625 = _1624 + _1623;
                            float _1626 = asfloat(_1527);
                            float _1627 = (-0.0f) - _1626;
                            float _1628 = _1606 * _1621;
                            float _1629 = _1628 + _1627;
                            float _1630 = asfloat(_1529);
                            float _1631 = (-0.0f) - _1630;
                            float _1632 = _1609 * _1621;
                            float _1633 = _1632 + _1631;
                            float _1635 = asfloat(_1586.z) * log2(clamp(_1617, 0.0f, 1.0f));
                            float _1636 = asfloat(_1586.y);
                            float _1637 = _1636 * _1625;
                            float _1638 = _1637 + _1622;
                            float _1639 = _1636 * _1629;
                            float _1640 = _1639 + _1626;
                            float _1641 = _1636 * _1633;
                            float _1642 = _1641 + _1630;
                            float _1643 = exp2(_1635);
                            float _1644 = _1622 - _1638;
                            float _1645 = _1626 - _1640;
                            float _1646 = _1630 - _1642;
                            float _1647 = _1644 * _1643;
                            float _1648 = _1647 + _1638;
                            float _1649 = _1645 * _1643;
                            float _1650 = _1649 + _1640;
                            float _1651 = _1646 * _1643;
                            float _1652 = _1651 + _1642;
                            float _1653 = _1648 * _1648;
                            float _1654 = _1650 * _1650;
                            float _1655 = _1654 + _1653;
                            float _1656 = _1652 * _1652;
                            float _1657 = _1656 + _1655;
                            float _1658 = rsqrt(_1657);
                            float _1659 = (-0.0f) - _765;
                            float _1660 = _1648 * _1658;
                            float _1661 = _1660 + _1659;
                            float _1662 = (-0.0f) - _763;
                            float _1663 = _1650 * _1658;
                            float _1664 = _1663 + _1662;
                            float _1665 = (-0.0f) - _767;
                            float _1666 = _1652 * _1658;
                            float _1667 = _1666 + _1665;
                            float _1668 = _1542 * _1661;
                            float _1669 = _1668 + _765;
                            float _1670 = _1542 * _1664;
                            float _1671 = _1670 + _763;
                            float _1672 = _1669 * _1669;
                            float _1673 = _1542 * _1667;
                            float _1674 = _1673 + _767;
                            float _1675 = _1671 * _1671;
                            float _1676 = _1675 + _1672;
                            float _1677 = _1674 * _1674;
                            float _1678 = _1677 + _1676;
                            float _1680 = rsqrt(_1678);
                            float _1681 = _1680 * _1671;
                            float _1683 = _1680 * _1669;
                            float _1685 = _1680 * _1674;
                            _1687 = asuint(_1678);
                            _1688 = 2053u | _825;
                            _1689 = asuint(_1681);
                            _1690 = asuint(_1683);
                            _1691 = asuint(_1685);
                        }
                        _21758 = 0u;
                        _21759 = _1687;
                        _21761 = asuint(asfloat(heap_srv_raw(_1323).Load<uint>(shifted(_1323, (min(1500u, 2147483584u) >> 2u) * 4 + 0))));
                        _21762 = _1525;
                        _21763 = asuint(_1561);
                        _21764 = asuint(_1557);
                        _21765 = asuint(_1559);
                        _21766 = (uint(_1316) >> 6u) & 1u;
                        _21767 = _1688;
                        _21768 = _1087;
                        _21769 = _1530;
                        _21770 = _1689;
                        _21771 = _1690;
                        _21772 = _1691;
                    }
                    else
                    {
                        _21758 = _759;
                        _21759 = _616;
                        _21761 = 0u;
                        _21762 = _521;
                        _21763 = _1104;
                        _21764 = _1100;
                        _21765 = _1102;
                        _21766 = 0u;
                        _21767 = _825;
                        _21768 = 0u;
                        _21769 = _1097;
                        _21770 = _764;
                        _21771 = _766;
                        _21772 = _768;
                    }
                    _1706 = _21758;
                    _1707 = _21759;
                    _1708 = 0u;
                    _1709 = _21761;
                    _1710 = _21762;
                    _1711 = _21763;
                    _1712 = _21764;
                    _1713 = _21765;
                    _1714 = _21766;
                    _1715 = _21767;
                    _1716 = _21768;
                    _1717 = _21769;
                    _1718 = _21770;
                    _1719 = _21771;
                    _1720 = _21772;
                }
                else
                {
                    _1706 = _759;
                    _1707 = _616;
                    _1708 = _1309;
                    _1709 = _1282;
                    _1710 = _521;
                    _1711 = _1104;
                    _1712 = _1100;
                    _1713 = _1102;
                    _1714 = asuint(_1051);
                    _1715 = _1283;
                    _1716 = asuint(_1077);
                    _1717 = _1097;
                    _1718 = asuint(_1067);
                    _1719 = 0u;
                    _1720 = _750;
                }
                uint _1769;
                uint _1770;
                uint _1771;
                uint _1772;
                uint _1773;
                uint _1774;
                uint _1775;
                uint _1776;
                uint _1777;
                uint _1778;
                uint _1779;
                uint _1780;
                if (_1312)
                {
                    _1769 = _1706;
                    _1770 = _1708;
                    _1771 = _1709;
                    _1772 = _1711;
                    _1773 = _1712;
                    _1774 = _1713;
                    _1775 = _1714;
                    _1776 = _1715;
                    _1777 = _1716;
                    _1778 = _1718;
                    _1779 = _1719;
                    _1780 = _1720;
                }
                else
                {
                    float _1721 = 255.0f * _612;
                    uint _1722 = 16u | _825;
                    uint _1723 = uint(_1721);
                    uint _1725 = 127u & _1723;
                    uint _1728 = (_1723 & 128u) | _1308;
                    bool _1729 = 0u != _1728;
                    float _1731 = 255.0f * asfloat(_1710);
                    uint _1739 = _1729 ? (((_1729 ? uint(asfloat(_1729 ? asuint(_1731) : _1728)) : _1728) >> 6u) & 1u) : 0u;
                    uint _21747;
                    uint _21748;
                    uint _21749;
                    uint _21750;
                    uint _21751;
                    uint _21752;
                    uint _21753;
                    uint _21754;
                    uint _21755;
                    uint _21756;
                    uint _21757;
                    if (_1311)
                    {
                        float _1741 = asfloat(_1713) - _765;
                        float _1743 = asfloat(_1712) - _763;
                        float _1745 = asfloat(_1711) - _767;
                        float _1746 = asfloat(_1311 ? _1087 : 0u);
                        float _1747 = _1741 * _1746;
                        float _1748 = _1747 + _765;
                        float _1749 = _1743 * _1746;
                        float _1750 = _1749 + _763;
                        float _1751 = _1745 * _1746;
                        float _1752 = _1751 + _767;
                        float _1753 = _1748 * _1748;
                        float _1754 = _1750 * _1750;
                        float _1755 = _1754 + _1753;
                        float _1756 = _1752 * _1752;
                        float _1757 = _1756 + _1755;
                        float _1758 = rsqrt(_1757);
                        float _1759 = _1750 * _1758;
                        float _1761 = _1748 * _1758;
                        float _1763 = _1752 * _1758;
                        _21747 = _618;
                        _21748 = _1725;
                        _21749 = asuint(_1763);
                        _21750 = asuint(_1759);
                        _21751 = asuint(_1761);
                        _21752 = _1739;
                        _21753 = _1722;
                        _21754 = _1087;
                        _21755 = _764;
                        _21756 = _766;
                        _21757 = _768;
                    }
                    else
                    {
                        _21747 = _618;
                        _21748 = _1725;
                        _21749 = _1711;
                        _21750 = _1712;
                        _21751 = _1713;
                        _21752 = _1739;
                        _21753 = _1722;
                        _21754 = 0u;
                        _21755 = _764;
                        _21756 = _766;
                        _21757 = _768;
                    }
                    _1769 = 0u;
                    _1770 = _21747;
                    _1771 = _21748;
                    _1772 = _21749;
                    _1773 = _21750;
                    _1774 = _21751;
                    _1775 = _21752;
                    _1776 = _21753;
                    _1777 = _21754;
                    _1778 = _21755;
                    _1779 = _21756;
                    _1780 = _21757;
                }
                uint _1815;
                uint _1816;
                uint _1817;
                if ((0u == _1775) || (0u == ((_1776 & 1024u) | _1308)))
                {
                    _1815 = _1778;
                    _1816 = _1779;
                    _1817 = _1780;
                }
                else
                {
                    float _1788 = asfloat(_1779);
                    float _1789 = asfloat(_1774) - _1788;
                    float _1791 = asfloat(_1778);
                    float _1792 = asfloat(_1773) - _1791;
                    float _1793 = asfloat(_1777);
                    float _1794 = _1789 * _1793;
                    float _1795 = _1794 + _1788;
                    float _1797 = asfloat(_1780);
                    float _1798 = asfloat(_1772) - _1797;
                    float _1799 = _1792 * _1793;
                    float _1800 = _1799 + _1791;
                    float _1801 = _1795 * _1795;
                    float _1802 = _1798 * _1793;
                    float _1803 = _1802 + _1797;
                    float _1804 = _1800 * _1800;
                    float _1805 = _1804 + _1801;
                    float _1806 = _1803 * _1803;
                    float _1807 = _1806 + _1805;
                    float _1808 = rsqrt(_1807);
                    float _1809 = _1800 * _1808;
                    float _1811 = _1795 * _1808;
                    float _1813 = _1803 * _1808;
                    _1815 = asuint(_1809);
                    _1816 = asuint(_1811);
                    _1817 = asuint(_1813);
                }
                _21734 = _1769;
                _21735 = _1776;
                _21736 = _1815;
                _21737 = _1817;
                _21738 = _1816;
                _21740 = _1707;
                _21741 = _1770;
                _21742 = _1771;
                _21744 = _1717;
                _21745 = _1817;
            }
            _1828 = 0u;
            _1829 = _21734;
            _1830 = _21735;
            _1831 = _21736;
            _1832 = _21737;
            _1833 = _21738;
            _1834 = 1065353216u;
            _1835 = _21740;
            _1836 = _21741;
            _1837 = _21742;
            _1838 = 0u;
            _1839 = _21744;
            _1840 = _21745;
        }
        else
        {
            _1828 = _556;
            _1829 = _759;
            _1830 = _825;
            _1831 = _764;
            _1832 = _768;
            _1833 = _766;
            _1834 = asuint(_612);
            _1835 = _616;
            _1836 = _560;
            _1837 = asuint(_932);
            _1838 = _1087;
            _1839 = _1097;
            _1840 = _750;
        }
        uint _1876;
        uint _1877;
        uint _1878;
        uint _1879;
        if (_1108)
        {
            _1876 = _1828;
            _1877 = _1834;
            _1878 = _1837;
            _1879 = _1838;
        }
        else
        {
            float _1842 = asfloat(_1835) * 2.0f;
            float _1843 = _1842 + (-1.0f);
            float _1844 = _617 * 2.0f;
            float _1845 = _1844 + (-1.0f);
            float _1847 = 1.0f - abs(_1843);
            float _1850 = _1847 - abs(_1845);
            float _1851 = (-0.0f) - _1850;
            float _1857 = clamp(((asuint(_1851) & 2147483647u) == 0u) ? _1851 : max(_1851, _1851), 0.0f, 1.0f);
            float _1858 = (-0.0f) - _1857;
            float _1861 = _1845 + ((0.0f <= _1845) ? _1858 : _1857);
            float _1863 = _1861 * _1861;
            float _1864 = _1843 + ((0.0f <= _1843) ? _1858 : _1857);
            float _1865 = _1864 * _1864;
            float _1866 = _1865 + _1863;
            float _1867 = _1850 * _1850;
            float _1868 = _1867 + _1866;
            float _1869 = rsqrt(_1868);
            float _1870 = _1864 * _1869;
            float _1872 = _1861 * _1869;
            float _1874 = _1850 * _1869;
            _1876 = asuint(_1872);
            _1877 = asuint(_1874);
            _1878 = 0u;
            _1879 = asuint(_1870);
        }
        bool _1881 = 5u == _1081;
        bool _1885 = _1881 || (0u == (128u & _1830));
        uint _1888 = _1885 ? _1831 : _1879;
        uint _15390;
        uint _15391;
        uint _15392;
        uint _15393;
        uint _15394;
        uint _15395;
        uint _15396;
        uint _15397;
        uint _15398;
        uint _15399;
        uint _15400;
        uint _15401;
        if ((_579 <= _681) || (_573 <= _707))
        {
            _15390 = asuint(_681);
            _15391 = asuint(_707);
            _15392 = _1876;
            _15393 = 3296329728u;
            _15394 = 0u;
            _15395 = _1832;
            _15396 = _1833;
            _15397 = _1888;
            _15398 = _1835;
            _15399 = 0u;
            _15400 = _1839;
            _15401 = _1840;
        }
        else
        {
            uint _1890 = _215 + 104u;
            uint _1897 = min(asuint(asfloat(_54.Load<uint>((_181 >> 2u) * 4 + 0))), 999999u);
            uint _1911 = asuint(asfloat(heap_srv_raw(_1897).Load<uint>(shifted(_1897, (min((_1890 + 4u), 2147483584u) >> 2u) * 4 + 0))));
            float _1912 = _240 - _958;
            float _1914 = _234 - _970;
            float _1916 = _228 - _952;
            uint _20970;
            uint _20978;
            uint _20986;
            uint _20994;
            uint _21002;
            uint _21010;
            uint _21018;
            uint _21026;
            uint _21034;
            uint _21042;
            uint _21050;
            uint _21058;
            if (((_1911 >> 21u) & 1u) == 0u)
            {
                _20970 = asuint(_1912);
                _20978 = asuint(_1916);
                _20986 = asuint(_1914);
                _20994 = 3296329728u;
                _21002 = 1065353216u;
                _21010 = _1832;
                _21018 = _1833;
                _21026 = _1888;
                _21034 = _1835;
                _21042 = 0u;
                _21050 = _1839;
                _21058 = _1840;
            }
            else
            {
                uint _1921 = _215 + 20u;
                uint _1927 = min(asuint(asfloat(_54.Load<uint>((_181 >> 2u) * 4 + 0))), 999999u);
                uint _1934 = asuint(asfloat(heap_srv_raw(_1927).Load<uint>(shifted(_1927, (min(_1921, 2147483584u) >> 2u) * 4 + 0))));
                uint _1941 = asuint(asfloat(heap_srv_raw(_1927).Load<uint>(shifted(_1927, (min((_1921 + 4u), 2147483584u) >> 2u) * 4 + 0))));
                uint _20969;
                uint _20977;
                uint _20985;
                uint _20993;
                uint _21001;
                uint _21009;
                uint _21017;
                uint _21025;
                uint _21033;
                uint _21041;
                uint _21049;
                uint _21057;
                if ((_1941 & 268435456u) == 0u)
                {
                    _20969 = 0u;
                    _20977 = 0u;
                    _20985 = 0u;
                    _20993 = 3296329728u;
                    _21001 = 1065353216u;
                    _21009 = _1832;
                    _21017 = _1833;
                    _21025 = _1888;
                    _21033 = _1835;
                    _21041 = 0u;
                    _21049 = _1839;
                    _21057 = _1840;
                }
                else
                {
                    uint _1965 = min((((_119 + 1344u) >> 5u) << 2u), 2147483584u);
                    uint _1967 = _215 + 32u;
                    uint _1982 = min(asuint(asfloat(_54.Load<uint>((_181 >> 2u) * 4 + 0))), 999999u);
                    uint _1989 = asuint(asfloat(heap_srv_raw(_1982).Load<uint>(shifted(_1982, (min(_1967, 2147483584u) >> 2u) * 4 + 0))));
                    uint _1996 = asuint(asfloat(heap_srv_raw(_1982).Load<uint>(shifted(_1982, (min((_1967 + 4u), 2147483584u) >> 2u) * 4 + 0))));
                    uint _2015 = min((((_119 + 224u) >> 5u) << 2u), 2147483584u);
                    uint _2026 = min(asuint(asfloat(_54.Load<uint>((min((((_119 + 320u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
                    uint _2037 = asuint(heap_buf(min(asuint(asfloat(_54.Load<uint>((min((((_119 + 1312u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(min((((127u & uint(_718)) | (114688u & (_347 << 12u))) | (16256u & (uint(_686) << 7u))), 134217727u)).x);
                    float2 _2040 = spvUnpackHalf2x16(asuint(asfloat(heap_srv_raw(_1897).Load<uint>(shifted(_1897, (min(_1890, 2147483584u) >> 2u) * 4 + 0)))) & 65535u);
                    float _2041 = _2040.x;
                    float _2042 = 0.5f * _944;
                    float _2044 = 0.004999999888241291046142578125f * _2042;
                    float _2046 = _2044 + 0.0f;
                    uint _2064 = asuint(asfloat(heap_srv_raw(_1982).Load<uint>(shifted(_1982, (min((_215 + 128u), 2147483584u) >> 2u) * 4 + 0))));
                    bool _2070 = 1u == (3u & _552);
                    float _2079 = 0.5f + float(_2037 & 255u);
                    float _2080 = 0.5f + float((_2037 >> 8u) & 255u);
                    float _2081 = 0.5f + float((_2037 >> 16u) & 255u);
                    float _2082 = 0.00390625f * _2079;
                    float _2084 = 0.00390625f * _2080;
                    float _2086 = 0.00390625f * _2081;
                    uint _2087 = _2070 ? 0u : asuint(_2046);
                    uint _2126;
                    if (65535u != _762)
                    {
                        uint _2096 = min(asuint(asfloat(_54.Load<uint>((_1965 >> 2u) * 4 + 0))), 999999u);
                        uint _2112 = min(asuint(asfloat(_54.Load<uint>((_2015 >> 2u) * 4 + 0))), 999999u);
                        float _2123 = 0.0039215688593685626983642578125f * float((asuint(asfloat(heap_srv_raw(_2112).Load<uint>(shifted(_2112, (min((((asuint(asfloat(heap_srv_raw(_2096).Load<uint>((min(((_762 * 48u) + 12u), 2147483584u) >> 2u) * 4 + 0))) >> 16u) * 32u) + 24u), 2147483584u) >> 2u) * 4 + 0)))) >> 24u) & 255u);
                        _2126 = asuint(_2123);
                    }
                    else
                    {
                        _2126 = 0u;
                    }
                    float _2130 = _1106 * asfloat(_1833);
                    float _2131 = asfloat(_1836);
                    float2 _2134 = spvUnpackHalf2x16(_2064 & 65535u);
                    float _2135 = _2134.x;
                    uint _2136 = asuint(_2135);
                    uint _2137 = ((_1996 << 5u) & 4292870144u) | (_1911 & 2097151u);
                    float _2140 = _1105 * asfloat(_1831);
                    float _2141 = _2140 + _2130;
                    float2 _2143 = spvUnpackHalf2x16(_1996 & 65535u);
                    float _2144 = _2143.x;
                    uint _2145 = asuint(_2144);
                    float _2154 = (((1008981770u | _2136) & 2147483647u) == 0u) ? asfloat(1008981770u & _2136) : max(0.00999999977648258209228515625f, _2135);
                    float _2157 = _1107 * asfloat(_1832);
                    float _2158 = _2157 + _2141;
                    uint _2159 = ((((_1911 >> 23u) & 1u) != 0u) ? 2147483648u : 0u) | ((asuint(asfloat(heap_srv_raw(_1982).Load<uint>(shifted(_1982, (min((_215 + 140u), 2147483584u) >> 2u) * 4 + 0)))) >> 3u) & 2097151u);
                    float _2160 = _2158 * _2158;
                    float _2168 = (-0.0f) - _2160;
                    float _2169 = _2168 * _2160;
                    float _2170 = _2169 + 1.0f;
                    float _2172 = asfloat(((0.0f < _2131) && ((0u == (3104u & _1830)) && (5u != _1081))) ? 1000593162u : 981668463u);
                    float _2173 = _2086 * _2172;
                    float _2174 = _2173 + _2172;
                    float _2175 = clamp(_2170, 0.0f, 1.0f) * _2174;
                    uint _2176 = asuint(_2175);
                    float _2184 = (((_2176 | _2087) & 2147483647u) == 0u) ? asfloat(_2176 & _2087) : max(_2175, asfloat(_2087));
                    float2 _2192 = spvUnpackHalf2x16((_2064 >> 16u) & 65535u);
                    float _2193 = _2192.x;
                    uint _2194 = asuint(_2193);
                    uint _2197 = 1028443341u | asuint(_2184);
                    float2 _2205 = spvUnpackHalf2x16((_1934 >> 16u) & 65535u);
                    float _2206 = _2205.x;
                    float _2209 = (((_2197 & 2147483647u) == 0u) ? asfloat(_2197) : min(0.0500000007450580596923828125f, _2184)) + asfloat(((1u == (1u & (_673 >> 7u))) ? _1085 : (_1085 && (75.0f < _944))) ? 1042200658u : 0u);
                    uint _2210 = asuint(_2209);
                    float2 _2212 = spvUnpackHalf2x16(_1941 & 65535u);
                    float _2213 = _2212.x;
                    float2 _2215 = spvUnpackHalf2x16((_1989 >> 16u) & 65535u);
                    float _2216 = _2215.x;
                    float _2223 = (((1008981770u | _2194) & 2147483647u) == 0u) ? asfloat(1008981770u & _2194) : max(0.00999999977648258209228515625f, _2193);
                    uint _2224 = _1941 >> 30u;
                    float _2234 = (((_2210 | _2126) & 2147483647u) == 0u) ? asfloat(_2210 & _2126) : max(_2209, asfloat(_2126));
                    uint _2235 = asuint(_2234);
                    float2 _2237 = spvUnpackHalf2x16(_1934 & 65535u);
                    float _2238 = _2237.x;
                    float _2239 = _2206 * _2206;
                    float _2240 = asfloat(_1888);
                    float _2241 = _2240 * _2234;
                    float _2242 = _2241 + _953;
                    uint _2243 = asuint(_2242);
                    float _2244 = asfloat(_1885 ? _1833 : _1876);
                    float _2245 = _2244 * _2234;
                    float _2246 = _2245 + _971;
                    uint _2247 = asuint(_2246);
                    float _2248 = _2238 * _2238;
                    float _2249 = _2248 + _2239;
                    float _2250 = asfloat(_1885 ? _1832 : _1877);
                    float _2251 = _2250 * _2234;
                    float _2252 = _2251 + _959;
                    uint _2253 = asuint(_2252);
                    float _2254 = _2213 * _2213;
                    float _2255 = _2254 + _2249;
                    float _2256 = rsqrt(_2255);
                    float _2257 = _2216 * _2216;
                    float _2258 = _2238 * _2256;
                    float2 _2261 = spvUnpackHalf2x16(_1989 & 65535u);
                    float _2262 = _2261.x;
                    float _2263 = _2213 * _2256;
                    uint _2264 = asuint(_2263);
                    float _2265 = _2206 * _2256;
                    float _2266 = _2262 * _2262;
                    float _2267 = _2266 + _2257;
                    float _2268 = _2144 * _2144;
                    float _2269 = _2268 + _2267;
                    float _2270 = rsqrt(_2269);
                    float _2271 = _2144 * _2270;
                    float _2272 = _2262 * _2270;
                    float _2273 = _2216 * _2270;
                    float _2274 = _2258 * _2271;
                    float _2275 = _2265 * _2272;
                    float _2276 = _2263 * _2273;
                    float _2277 = (-0.0f) - _2274;
                    float _2278 = _2263 * _2272;
                    float _2279 = _2278 + _2277;
                    float _2280 = (-0.0f) - _2275;
                    float _2281 = _2258 * _2273;
                    float _2282 = _2281 + _2280;
                    float _2283 = (-0.0f) - _2276;
                    float _2284 = _2265 * _2271;
                    float _2285 = _2284 + _2283;
                    uint _2719;
                    uint _2720;
                    uint _2721;
                    uint _2722;
                    if (_2224 != 0u)
                    {
                        uint _21723;
                        uint _21726;
                        uint _21729;
                        uint _21732;
                        if (_2224 != 3u)
                        {
                            uint _21722;
                            uint _21725;
                            uint _21728;
                            uint _21731;
                            if (_2224 != 1u)
                            {
                                uint _21721;
                                uint _21724;
                                uint _21727;
                                uint _21730;
                                if (_2224 != 2u)
                                {
                                    _21721 = 0u;
                                    _21724 = 0u;
                                    _21727 = 0u;
                                    _21730 = _1835;
                                }
                                else
                                {
                                    float _2564 = 0.5f * _2223;
                                    float _2566 = (-0.0f) - _2564;
                                    float _2567 = _2566 * _2265;
                                    float _2568 = _2567 + _234;
                                    float _2569 = _2566 * _2258;
                                    float _2570 = _2569 + _228;
                                    float _2571 = _2566 * _2263;
                                    float _2572 = _2571 + _240;
                                    float _2573 = _2568 - _2246;
                                    float _2574 = _2570 - _2242;
                                    float _2575 = _2572 - _2252;
                                    float _2576 = _2573 * _2573;
                                    float _2577 = _2265 * _2573;
                                    float _2578 = _2574 * _2574;
                                    float _2579 = _2578 + _2576;
                                    float _2580 = _2258 * _2574;
                                    float _2581 = _2580 + _2577;
                                    float _2582 = _2575 * _2575;
                                    float _2583 = _2582 + _2579;
                                    float _2584 = _2263 * _2575;
                                    float _2585 = _2584 + _2581;
                                    float _2586 = (-0.0f) - _2585;
                                    float _2587 = _2586 * _2585;
                                    float _2588 = _2587 + _2583;
                                    float _2589 = _2223 + _2585;
                                    float _2591 = rsqrt(_2588);
                                    float _2592 = _2589 * _2589;
                                    float _2593 = _2592 + _2588;
                                    float _2594 = _2585 * rsqrt(_2583);
                                    float _2596 = (-0.0f) - _2594;
                                    float _2597 = _2589 * rsqrt(_2593);
                                    float _2598 = _2597 + _2596;
                                    float _2599 = (-0.0f) - _2258;
                                    float _2600 = _2599 * _2585;
                                    float _2601 = _2600 + _2574;
                                    float _2602 = _2082 * _2598;
                                    float _2603 = _2602 + _2594;
                                    float _2604 = (-0.0f) - _2265;
                                    float _2605 = _2604 * _2585;
                                    float _2606 = _2605 + _2573;
                                    float _2607 = (-0.0f) - _2263;
                                    float _2608 = _2607 * _2585;
                                    float _2609 = _2608 + _2575;
                                    float _2610 = _2591 * _2601;
                                    float _2611 = (-0.0f) - _2603;
                                    float _2612 = _2611 * _2603;
                                    float _2613 = _2612 + 1.0f;
                                    float _2614 = _2591 * _2606;
                                    float _2615 = _2265 * _2603;
                                    float _2616 = _2258 * _2603;
                                    float _2617 = _2591 * _2609;
                                    float _2618 = sqrt(_2613);
                                    float _2619 = _2263 * _2603;
                                    float _2620 = _2614 * _2618;
                                    float _2621 = _2620 + _2615;
                                    float _2622 = _2610 * _2618;
                                    float _2623 = _2622 + _2616;
                                    float _2624 = _2617 * _2618;
                                    float _2625 = _2624 + _2619;
                                    float _2626 = _2621 * _2265;
                                    float _2627 = (-0.0f) - _2623;
                                    float _2628 = (-0.0f) - _2626;
                                    float _2629 = _2627 * _2258;
                                    float _2630 = _2629 + _2628;
                                    float _2631 = (-0.0f) - _2625;
                                    float _2632 = _2263 * _2631;
                                    float _2633 = _2632 + _2630;
                                    float _2634 = (-0.0f) - _2621;
                                    float _2635 = _2604 * _2633;
                                    float _2636 = _2635 + _2634;
                                    float _2637 = _2599 * _2633;
                                    float _2638 = _2637 + _2627;
                                    float _2639 = _2607 * _2633;
                                    float _2640 = _2639 + _2631;
                                    float _2641 = _2636 * _2636;
                                    float _2642 = _2638 * _2638;
                                    float _2643 = _2642 + _2641;
                                    float _2644 = _2640 * _2640;
                                    float _2645 = _2644 + _2643;
                                    float _2646 = rsqrt(_2645);
                                    float _2647 = _2646 * _2636;
                                    float _2648 = _2646 * _2638;
                                    float _2650 = _2646 * _2640;
                                    float _2651 = _2647 * _2621;
                                    float _2652 = _2648 * _2623;
                                    float _2653 = _2652 + _2651;
                                    float _2654 = _2650 * _2625;
                                    float _2655 = _2654 + _2653;
                                    bool _2657 = 9.9999997473787516355514526367188e-05f < abs(_2655);
                                    uint _2674;
                                    uint _2675;
                                    if (_2657)
                                    {
                                        float _2658 = _2154 * _2647;
                                        float _2659 = _2658 + _2573;
                                        float _2660 = _2154 * _2648;
                                        float _2661 = _2660 + _2574;
                                        float _2662 = _2154 * _2650;
                                        float _2663 = _2662 + _2575;
                                        float _2664 = 1.0f / _2655;
                                        float _2665 = _2659 * _2647;
                                        float _2666 = _2661 * _2648;
                                        float _2667 = _2666 + _2665;
                                        float _2668 = _2663 * _2650;
                                        float _2669 = _2668 + _2667;
                                        float _2670 = _2669 * _2664;
                                        _2674 = uint(!(0.0f <= _2670));
                                        _2675 = asuint(_2670);
                                    }
                                    else
                                    {
                                        _2674 = 0u;
                                        _2675 = asuint(_2648);
                                    }
                                    float _2680 = _2263 * _2623;
                                    float _2681 = _2265 * _2625;
                                    float _2682 = _2258 * _2621;
                                    float _2683 = _2084 * 2.0f;
                                    float _2684 = _2683 + (-1.0f);
                                    float _2685 = (-0.0f) - _2680;
                                    float _2686 = _2258 * _2625;
                                    float _2687 = _2686 + _2685;
                                    float _2688 = (-0.0f) - _2681;
                                    float _2689 = _2263 * _2621;
                                    float _2690 = _2689 + _2688;
                                    float _2691 = (-0.0f) - _2682;
                                    float _2692 = _2265 * _2623;
                                    float _2693 = _2692 + _2691;
                                    float _2694 = _2687 * _2687;
                                    float _2695 = _2690 * _2690;
                                    float _2696 = _2695 + _2694;
                                    float _2697 = _2693 * _2693;
                                    float _2698 = _2697 + _2696;
                                    float _2699 = rsqrt(_2698);
                                    float _2700 = _2690 * _2699;
                                    float _2701 = _2687 * _2699;
                                    float _2702 = _2693 * _2699;
                                    float _2703 = _2684 * _2700;
                                    float _2704 = _2684 * _2701;
                                    float _2705 = _2684 * _2702;
                                    float _2706 = _2154 * _2703;
                                    float _2707 = _2154 * _2704;
                                    float _2708 = _2154 * _2705;
                                    float _2709 = asfloat((0u != ((!_2657) ? 1u : _2674)) ? 3212836864u : _2675);
                                    float _2710 = _2623 * _2709;
                                    float _2711 = _2710 + _2706;
                                    float _2713 = _2621 * _2709;
                                    float _2714 = _2713 + _2707;
                                    float _2716 = _2625 * _2709;
                                    float _2717 = _2716 + _2708;
                                    _21721 = asuint(_2717);
                                    _21724 = asuint(_2711);
                                    _21727 = asuint(_2714);
                                    _21730 = asuint(_2564);
                                }
                                _21722 = _21721;
                                _21725 = _21724;
                                _21728 = _21727;
                                _21731 = _21730;
                            }
                            else
                            {
                                float _2487 = _2082 * 2.0f;
                                float _2488 = _2487 + (-1.0f);
                                float _2490 = _2084 * 2.0f;
                                float _2491 = _2490 + (-1.0f);
                                bool _2495 = abs(_2488) > abs(_2491);
                                float _2496 = 1.0f / _2488;
                                float _2500 = _2491 * asfloat(_2495 ? asuint(_2496) : _2145);
                                float _2504 = 0.785398185253143310546875f * asfloat(_2495 ? asuint(_2500) : asuint(_2084));
                                uint _2506 = _2495 ? asuint(_2504) : _2145;
                                bool _2507 = !_2495;
                                float _2508 = 1.0f / _2491;
                                float _2512 = _2488 * asfloat(_2507 ? asuint(_2508) : _2506);
                                float _2517 = asfloat(_2507 ? asuint(_2512) : asuint(_2258)) * (-0.785398185253143310546875f);
                                float _2518 = _2517 + 1.57079637050628662109375f;
                                float _2521 = asfloat(_2507 ? asuint(_2518) : _2506);
                                float _2522 = 0.15915493667125701904296875f * _2521;
                                float _2524 = (-0.0f) - trunc(_2522);
                                float _2525 = _2521 * 0.15915493667125701904296875f;
                                float _2526 = _2525 + _2524;
                                float _2528 = _2526 - round(_2526);
                                float _2530 = (_2526 == 0.0f) ? _2526 : _2528;
                                float _2531 = _2530 * 6.283185482025146484375f;
                                float _2533 = abs(_2530);
                                float _2539 = asfloat(_2507 ? asuint(_2491) : asuint(_2488));
                                float _2540 = _2539 * ((_2533 == 0.5f) ? 0.0f : sin(_2531));
                                float _2541 = _2539 * ((_2533 == 0.25f) ? 0.0f : cos(_2531));
                                float _2542 = _2285 * _2540;
                                float _2543 = _2279 * _2540;
                                float _2544 = _2282 * _2540;
                                float _2545 = _2272 * _2541;
                                float _2546 = _2545 + _2542;
                                float _2547 = _2273 * _2541;
                                float _2548 = _2547 + _2543;
                                float _2549 = _2271 * _2541;
                                float _2550 = _2549 + _2544;
                                float _2551 = _2154 * _2546;
                                float _2552 = _2551 + _228;
                                float _2553 = _2154 * _2548;
                                float _2554 = _2553 + _234;
                                float _2555 = _2154 * _2550;
                                float _2556 = _2555 + _240;
                                float _2557 = _2552 - _2242;
                                float _2559 = _2554 - _2246;
                                float _2561 = _2556 - _2252;
                                _21722 = asuint(_2561);
                                _21725 = asuint(_2557);
                                _21728 = asuint(_2559);
                                _21731 = _1835;
                            }
                            _21723 = _21722;
                            _21726 = _21725;
                            _21729 = _21728;
                            _21732 = _21731;
                        }
                        else
                        {
                            float _2458 = _2082 * 2.0f;
                            float _2459 = _2458 + (-1.0f);
                            float _2460 = _2084 * 2.0f;
                            float _2461 = _2460 + (-1.0f);
                            float _2462 = _2459 * _2272;
                            float _2463 = _2459 * _2273;
                            float _2464 = _2459 * _2271;
                            float _2465 = _2461 * _2285;
                            float _2466 = _2461 * _2279;
                            float _2467 = _2154 * _2462;
                            float _2468 = _2467 + _228;
                            float _2469 = _2154 * _2463;
                            float _2470 = _2469 + _234;
                            float _2471 = _2461 * _2282;
                            float _2472 = _2154 * _2464;
                            float _2473 = _2472 + _240;
                            float _2474 = _2223 * _2465;
                            float _2475 = _2474 + _2468;
                            float _2476 = _2223 * _2466;
                            float _2477 = _2476 + _2470;
                            float _2478 = _2223 * _2471;
                            float _2479 = _2478 + _2473;
                            float _2480 = _2475 - _2242;
                            float _2482 = _2477 - _2246;
                            float _2484 = _2479 - _2252;
                            _21723 = asuint(_2484);
                            _21726 = asuint(_2480);
                            _21729 = asuint(_2482);
                            _21732 = _1835;
                        }
                        _2719 = _21723;
                        _2720 = _21726;
                        _2721 = _21729;
                        _2722 = _21732;
                    }
                    else
                    {
                        float _2286 = _234 - _2246;
                        float _2287 = _228 - _2242;
                        float _2288 = _240 - _2252;
                        float _2289 = _2154 * _2154;
                        float _2290 = _2286 * _2286;
                        float _2291 = _2287 * _2287;
                        float _2292 = _2291 + _2290;
                        float _2293 = _2288 * _2288;
                        float _2294 = _2293 + _2292;
                        uint _2295 = asuint(_2294);
                        float _2296 = sqrt(_2294);
                        float _2306 = 1.0f / ((((953267991u | _2295) & 2147483647u) == 0u) ? asfloat(953267991u & _2295) : max(9.9999997473787516355514526367188e-05f, _2294));
                        float _2307 = 1.0f / _2296;
                        float _2308 = _2288 * _2307;
                        float _2309 = _2287 * _2307;
                        float _2310 = _2286 * _2307;
                        bool _2312 = 0.9900000095367431640625f > abs(_2308);
                        float _2316 = asfloat(_2312 ? 0u : 1065353216u);
                        float _2317 = _2308 * _2316;
                        float _2318 = asfloat(_2312 ? 1065353216u : 0u);
                        float _2319 = _2310 * _2318;
                        float _2320 = (-0.0f) - _2317;
                        float _2321 = _2309 * _2318;
                        float _2322 = _2321 + _2320;
                        float _2323 = (-0.0f) * _2309;
                        float _2324 = (-0.0f) - _2319;
                        float _2325 = _2308 * 0.0f;
                        float _2326 = _2325 + _2324;
                        float _2327 = _2322 * _2322;
                        float _2328 = _2310 * _2316;
                        float _2329 = _2328 + _2323;
                        float _2330 = _2326 * _2326;
                        float _2331 = _2330 + _2327;
                        float _2332 = _2329 * _2329;
                        float _2333 = _2332 + _2331;
                        float _2334 = rsqrt(_2333);
                        float _2335 = _2289 * _2306;
                        float _2336 = sqrt(_2335);
                        float _2337 = _2084 * 2.0f;
                        float _2338 = _2337 + (-1.0f);
                        float _2340 = _2334 * _2326;
                        float _2341 = _2334 * _2329;
                        float _2342 = _2334 * _2322;
                        float _2343 = _2082 * 2.0f;
                        float _2344 = _2343 + (-1.0f);
                        uint _2345 = asuint(_2344);
                        float _2346 = _2310 * _2340;
                        float _2347 = _2309 * _2341;
                        uint _2348 = asuint(_2347);
                        float _2349 = _2308 * _2342;
                        float _2350 = (-0.0f) - _2347;
                        float _2351 = _2308 * _2340;
                        float _2352 = _2351 + _2350;
                        float _2353 = (-0.0f) - _2349;
                        float _2354 = _2310 * _2341;
                        float _2355 = _2354 + _2353;
                        float _2356 = (-0.0f) - _2346;
                        float _2357 = _2309 * _2342;
                        float _2358 = _2357 + _2356;
                        bool _2361 = abs(_2344) > abs(_2338);
                        float _2362 = 1.0f / _2344;
                        float _2366 = _2338 * asfloat(_2361 ? asuint(_2362) : _2348);
                        uint _2368 = _2361 ? asuint(_2366) : asuint(_2338);
                        float _2369 = asfloat(_2368);
                        float _2370 = 0.785398185253143310546875f * _2369;
                        uint _2373 = _2361 ? asuint(_2370) : _2348;
                        bool _2374 = !_2361;
                        float _2375 = 1.0f / _2369;
                        float _2379 = _2344 * asfloat(_2374 ? asuint(_2375) : _2373);
                        float _2383 = asfloat(_2374 ? asuint(_2379) : _2345) * (-0.785398185253143310546875f);
                        float _2385 = _2383 + 1.57079637050628662109375f;
                        float _2390 = asfloat(_2374 ? asuint(_2385) : _2373);
                        float _2391 = 0.15915493667125701904296875f * _2390;
                        float _2394 = (-0.0f) - trunc(_2391);
                        float _2395 = _2390 * 0.15915493667125701904296875f;
                        float _2396 = _2395 + _2394;
                        float _2398 = _2396 - round(_2396);
                        float _2400 = (_2396 == 0.0f) ? _2396 : _2398;
                        float _2401 = _2400 * 6.283185482025146484375f;
                        float _2404 = abs(_2400);
                        float _2411 = asfloat(_2374 ? _2368 : _2345);
                        float _2412 = _2411 * ((_2404 == 0.5f) ? 0.0f : sin(_2401));
                        float _2413 = _2411 * ((_2404 == 0.25f) ? 0.0f : cos(_2401));
                        float _2414 = _2336 * _2412;
                        float _2415 = _2336 * _2413;
                        float _2416 = _2414 * _2414;
                        float _2417 = _2415 * _2415;
                        float _2418 = _2417 + _2416;
                        float _2419 = 1.0f - _2418;
                        float _2420 = sqrt(_2419);
                        float _2421 = _2310 * _2420;
                        float _2422 = _2309 * _2420;
                        float _2423 = _2308 * _2420;
                        float _2424 = _2342 * _2415;
                        float _2425 = _2424 + _2421;
                        float _2426 = _2340 * _2415;
                        float _2427 = _2426 + _2422;
                        float _2428 = _2341 * _2415;
                        float _2429 = _2428 + _2423;
                        float _2430 = _2352 * _2414;
                        float _2431 = _2430 + _2425;
                        float _2432 = _2355 * _2414;
                        float _2433 = _2432 + _2427;
                        float _2434 = _2358 * _2414;
                        float _2435 = _2434 + _2429;
                        float _2436 = _2431 * _2310;
                        float _2437 = _2433 * _2309;
                        float _2438 = _2437 + _2436;
                        float _2439 = _2435 * _2308;
                        float _2440 = _2439 + _2438;
                        uint _2441 = asuint(_2440);
                        float _2449 = 1.0f / ((((953267991u | _2441) & 2147483647u) == 0u) ? asfloat(953267991u & _2441) : max(9.9999997473787516355514526367188e-05f, _2440));
                        float _2450 = _2296 * _2449;
                        float _2451 = _2433 * _2450;
                        float _2453 = _2431 * _2450;
                        float _2455 = _2435 * _2450;
                        _2719 = asuint(_2455);
                        _2720 = asuint(_2451);
                        _2721 = asuint(_2453);
                        _2722 = _1835;
                    }
                    float _2723 = _234 - _971;
                    float _2724 = _228 - _953;
                    float _2725 = _240 - _959;
                    float _2726 = asfloat(_2721);
                    float _2727 = _2726 * _2726;
                    float _2729 = abs(asfloat(_1829));
                    uint _2732 = asuint(_2729) | asuint(_480);
                    float _2737 = _2723 * _2723;
                    float _2744 = (((_2136 | _2194) & 2147483647u) == 0u) ? asfloat(_2136 & _2194) : max(_2135, _2193);
                    uint _2746 = asuint(_2744);
                    float _2752 = (((_2746 | 953267991u) & 2147483647u) == 0u) ? asfloat(_2746 & 953267991u) : max(_2744, 9.9999997473787516355514526367188e-05f);
                    float _2755 = asfloat(_2720);
                    float _2756 = _2755 * _2755;
                    float _2757 = _2756 + _2727;
                    float _2758 = 3.0f * (((_2732 & 2147483647u) == 0u) ? asfloat(_2732) : min(_2729, _480));
                    float _2761 = _2724 * _2724;
                    float _2762 = _2761 + _2737;
                    float _2764 = asfloat(_2719);
                    float _2765 = _2764 * _2764;
                    float _2766 = _2765 + _2757;
                    float _2768 = _2725 * _2725;
                    float _2769 = _2768 + _2762;
                    float _2770 = rsqrt(_2766);
                    float _2772 = sqrt(_2766);
                    float _2773 = 0.001000000047497451305389404296875f * _2086;
                    float _2775 = _2773 + 0.001000000047497451305389404296875f;
                    float _2776 = _2755 * _2770;
                    float _2778 = _2726 * _2770;
                    float _2780 = _2764 * _2770;
                    float _2782 = 1.0f / sqrt(_2769);
                    float _2783 = _2752 * _2782;
                    uint _2888;
                    uint _2889;
                    uint _2890;
                    uint _2891;
                    if (_1881 || (!(0.0f < _2131)))
                    {
                        _2888 = _2243;
                        _2889 = _2247;
                        _2890 = _2253;
                        _2891 = _2235;
                    }
                    else
                    {
                        float _2785 = _2244 * _2778;
                        float _2786 = _2240 * _2776;
                        float _2787 = _2786 + _2785;
                        float _2788 = _2250 * _2780;
                        float _2789 = _2788 + _2787;
                        uint _21714;
                        uint _21716;
                        uint _21718;
                        uint _21720;
                        if (0.0f > _2789)
                        {
                            uint _2827;
                            if (0u == _1081)
                            {
                                uint _2799 = min(asuint(asfloat(_54.Load<uint>((_1965 >> 2u) * 4 + 0))), 999999u);
                                uint _2815 = min(asuint(asfloat(_54.Load<uint>((_2015 >> 2u) * 4 + 0))), 999999u);
                                _2827 = (1u == (1u & (asuint(asfloat(heap_srv_raw(_2815).Load<uint>(shifted(_2815, (min((((asuint(asfloat(heap_srv_raw(_2799).Load<uint>((min(((_762 * 48u) + 12u), 2147483584u) >> 2u) * 4 + 0))) >> 16u) * 32u) + 24u), 2147483584u) >> 2u) * 4 + 0)))) >> 20u))) ? 4294967295u : 0u;
                            }
                            else
                            {
                                _2827 = 0u;
                            }
                            uint _21713;
                            uint _21715;
                            uint _21717;
                            uint _21719;
                            if (4294967295u == _2827)
                            {
                                _21713 = _2243;
                                _21715 = _2247;
                                _21717 = _2253;
                                _21719 = _2235;
                            }
                            else
                            {
                                uint _2872;
                                if (0u != _1878)
                                {
                                    uint _2843 = min(asuint(asfloat(_54.Load<uint>((min((((_119 + 1440u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
                                    float _2844 = 1.0f - _2131;
                                    uint _2846 = _1878 * 48u;
                                    float _2859 = asfloat(heap_srv_raw(_2843).Load<uint>(shifted(_2843, (min((_2846 + 40u), 2147483584u) >> 2u) * 4 + 0)));
                                    float _2866 = asfloat(heap_srv_raw(_2843).Load<uint>(shifted(_2843, (min((_2846 + 36u), 2147483584u) >> 2u) * 4 + 0))) * log2(_2844);
                                    float _2867 = asfloat(heap_srv_raw(_2843).Load<uint>(shifted(_2843, (min((_2846 + 44u), 2147483584u) >> 2u) * 4 + 0))) - _2859;
                                    float _2869 = exp2(_2866) * _2867;
                                    float _2870 = _2869 + _2859;
                                    _2872 = asuint(_2870);
                                }
                                else
                                {
                                    _2872 = _2070 ? 1022739087u : 1036831949u;
                                }
                                float _2873 = (-0.0f) - _2240;
                                float _2874 = asfloat(_2872);
                                float _2875 = _2873 * _2874;
                                float _2876 = _2875 + _953;
                                float _2878 = (-0.0f) - _2244;
                                float _2879 = _2878 * _2874;
                                float _2880 = _2879 + _971;
                                float _2882 = (-0.0f) - _2250;
                                float _2883 = _2882 * _2874;
                                float _2884 = _2883 + _959;
                                float _2886 = 0.0f - _2874;
                                _21713 = asuint(_2876);
                                _21715 = asuint(_2880);
                                _21717 = asuint(_2884);
                                _21719 = asuint(_2886);
                            }
                            _21714 = _21713;
                            _21716 = _21715;
                            _21718 = _21717;
                            _21720 = _21719;
                        }
                        else
                        {
                            _21714 = _2243;
                            _21716 = _2247;
                            _21718 = _2253;
                            _21720 = _2235;
                        }
                        _2888 = _21714;
                        _2889 = _21716;
                        _2890 = _21718;
                        _2891 = _21720;
                    }
                    float _2892 = _2772 - _2041;
                    float _2897 = _2892 - asfloat(heap_srv_raw(_2026).Load<uint>(shifted(_2026, (min(((_211 << 3u) | 4u), 2147483584u) >> 2u) * 4 + 0)));
                    uint _2917;
                    if ((_1941 & 3221225472u) != 1073741824u)
                    {
                        _2917 = 0u;
                    }
                    else
                    {
                        uint _2904 = min(asuint(asfloat(_54.Load<uint>((_181 >> 2u) * 4 + 0))), 999999u);
                        float _2915 = 0.0039215688593685626983642578125f * float((asuint(asfloat(heap_srv_raw(_2904).Load<uint>(shifted(_2904, (min((_215 + 64u), 2147483584u) >> 2u) * 4 + 0)))) >> 24u) & 255u);
                        _2917 = asuint(_2915);
                    }
                    float _2918 = _2778 * _2244;
                    uint _2923 = min((((_119 + 448u) >> 5u) << 2u), 2147483584u);
                    uint _2927 = min((((_119 + 640u) >> 5u) << 2u), 2147483584u);
                    float _2929 = _2897 - asfloat(_2917);
                    float _2931 = _2775 + asfloat((6u != _751) ? asuint(_2758) : 0u);
                    uint _2932 = asuint(_2931);
                    float _2933 = _2776 * _2240;
                    float _2934 = _2933 + _2918;
                    float _2936 = _2780 * _2250;
                    float _2937 = _2936 + _2934;
                    float _2940 = (-0.0f) - asfloat(_2891);
                    float _2941 = abs(_2937) * _2940;
                    float _2942 = _2941 + _2929;
                    uint _2943 = asuint(_2942);
                    uint _2952 = asuint((((_2943 | _2932) & 2147483647u) == 0u) ? asfloat(_2943 & _2932) : max(_2942, _2931));
                    uint _15309;
                    uint _15310;
                    uint _15311;
                    uint _15312;
                    uint _15313;
                    uint _15314;
                    uint _15315;
                    uint _15316;
                    uint _15317;
                    uint _15318;
                    uint _15319;
                    int _20847;
                    uint _20967;
                    uint _20975;
                    uint _20983;
                    uint _20991;
                    uint _20999;
                    uint _21007;
                    uint _21015;
                    uint _21023;
                    uint _21031;
                    uint _21039;
                    uint _21047;
                    uint _21055;
                    uint _21069;
                    uint _21080;
                    uint _21091;
                    uint _21102;
                    uint _21113;
                    uint _21124;
                    uint _21135;
                    uint _21146;
                    bool _21858;
                    if ((asuint(asfloat(heap_srv_raw(_1982).Load<uint>(shifted(_1982, (min((_215 + 96u), 2147483584u) >> 2u) * 4 + 0)))) & 16777215u) == 0u)
                    {
                        uint _9167 = countbits((WaveGetLaneIndex() >= 32u) ? 4294967295u : ((1u << (WaveGetLaneIndex() & 31u)) - 1u)); // set before the walk, read after X
                        // The walk of the fixed copy, replaced by a host ray query (trace_shadow_rays.hlsli); its result in
                        // the registers the code after X reads ("Live at X"). The site: console view 0x4838, root load 0x4898, root skip 0x48BC, E 0x4900, W [0x4900, 0x72D8), X 0x7698.
                        ShadowRaysPass _rpF;
                        _rpF.records = min(asuint(asfloat(_54.Load<uint>((_2927 >> 2u) * 4 + 0))), 999999u);
                        _rpF.palette = min(asuint(asfloat(_54.Load<uint>((_2923 >> 2u) * 4 + 0))), 999999u);
                        _rpF.key52 = _2137;
                        _rpF.key53 = _2159;
                        _rpF.lod_scale = _2783;
                        _rpF.zero_term = float3(asfloat(_2888), asfloat(_2889), asfloat(_2890));
                        // The pass's fixed view: root parameter 1 +0x60 on the console (0x4838), t248 on the host.
                        ShadowRaysHit _rhF = shadow_rays_trace(scene0, float3(asfloat(_2888), asfloat(_2889), asfloat(_2890)), _2931, float3(_2776, _2778, _2780), asfloat(_2952), _rpF, _74);
                        uint _14550 = asuint(_rhF.t); // t, else t max
                        uint _14552 = asuint(_rhF.i); // I
                        uint _14551 = asuint(_rhF.j); // J
                        // The committed triangle and instance pointers: after X only tested (!= 0, the kind & 4 / & 7) and
                        // used as the addresses of the structure reads, which are the committed getters below.
                        uint _14553 = _rhF.hit ? 1u : 0u;
                        uint _14554 = _rhF.hit ? 1u : 0u;
                        // The pass count, which X counts as a hit when > 0xFFFE: the candidate loop's
                        // (trace_shadow_rays.hlsli, shadow_rays_trace_at).
                        uint _14555 = _rhF.count;
                        int _21869 = -1; // the walk's normal exit
                        bool _20849 = true; // the walk's normal exit
                        // Registers the walk uses as scratch (its stack, node and lane words): after X they enter only
                        // the initial values of the later loops that fill one element per iteration before it is read;
                        // they keep the values the console's root skip leaves in them.
                        uint _14556 = _1888;
                        uint _14557 = 0u;
                        uint _14558 = _1839;
                        uint _14559 = _2264;
                        uint _20966;
                        uint _20974;
                        uint _20982;
                        uint _20990;
                        uint _20998;
                        uint _21006;
                        uint _21014;
                        uint _21022;
                        uint _21030;
                        uint _21038;
                        uint _21046;
                        uint _21054;
                        uint _21068;
                        uint _21079;
                        uint _21090;
                        uint _21101;
                        uint _21112;
                        uint _21123;
                        uint _21134;
                        uint _21145;
                        uint _21156;
                        uint _21166;
                        uint _21176;
                        uint _21186;
                        uint _21196;
                        uint _21206;
                        uint _21216;
                        uint _21226;
                        uint _21236;
                        uint _21246;
                        uint _21256;
                        bool _21857;
                        int _21874;
                        if (_20849)
                        {
                            bool _14561 = 65534u < _14555;
                            bool _14564 = 0u != _14553;
                            bool _14566 = 0u != (_14564 ? ((4u > (4u & _14553)) ? 1u : 2u) : 0u);
                            uint _20965;
                            uint _20973;
                            uint _20981;
                            uint _20989;
                            uint _20997;
                            uint _21005;
                            uint _21013;
                            uint _21021;
                            uint _21029;
                            uint _21037;
                            uint _21045;
                            uint _21053;
                            uint _21067;
                            uint _21078;
                            uint _21089;
                            uint _21100;
                            uint _21111;
                            uint _21122;
                            uint _21133;
                            uint _21144;
                            uint _21155;
                            uint _21165;
                            uint _21175;
                            uint _21185;
                            uint _21195;
                            uint _21205;
                            uint _21215;
                            uint _21225;
                            uint _21235;
                            uint _21245;
                            uint _21255;
                            bool _21856;
                            int _21873;
                            if (_14561 ? false : (!_14566))
                            {
                                _20965 = _2719;
                                _20973 = _2720;
                                _20981 = _2721;
                                _20989 = 3296329728u;
                                _20997 = 1065353216u;
                                _21005 = _14554;
                                _21013 = _9167;
                                _21021 = _14556;
                                _21029 = _14557;
                                _21037 = 0u;
                                _21045 = _14558;
                                _21053 = _14559;
                                _21067 = _4225;
                                _21078 = _4225;
                                _21089 = _4225;
                                _21100 = _4225;
                                _21111 = _4225;
                                _21122 = _4225;
                                _21133 = _4225;
                                _21144 = _4225;
                                _21155 = _4225;
                                _21165 = _4225;
                                _21175 = _4225;
                                _21185 = _4225;
                                _21195 = _4225;
                                _21205 = _4225;
                                _21215 = _4225;
                                _21225 = _4225;
                                _21235 = _4225;
                                _21245 = _4225;
                                _21255 = _4225;
                                _21856 = false;
                                _21873 = _21869;
                            }
                            else
                            {
                                bool _14584 = 0u != _14554;
                                uint _14620 = _rhF.contribution; // instance +52 through the committed instance: CommittedInstanceContributionToHitGroupIndex
                                bool _14625 = _14584 ? (!_14564) : true;
                                bool _14627 = _14561 ? _14625 : (_14566 ? _14625 : true);
                                uint _14723;
                                if (_14627)
                                {
                                    _14723 = 0u;
                                }
                                else
                                {
                                    _14723 = _rhF.geometry; // triangle +48 >> 8 through the committed triangle: CommittedGeometryIndex
                                }
                                uint _14730 = min(asuint(asfloat(_54.Load<uint>((_325 >> 2u) * 4 + 0))), 999999u);
                                float _14739 = 0.0f + asfloat(_14550);
                                uint _14740 = asuint(_14739);
                                uint _14741 = (_14723 + (16383u & asuint(asfloat(_14620)))) * 116u;
                                uint _14748 = min(asuint(asfloat(_54.Load<uint>((_2927 >> 2u) * 4 + 0))), 999999u);
                                bool _14756 = asuint(asfloat(heap_srv_raw(_14730).Load<uint>(shifted(_14730, (min(1808u, 2147483584u) >> 2u) * 4 + 0)))) == asuint(asfloat(heap_srv_raw(_14748).Load<uint>(shifted(_14748, (min((_14741 + 8u), 2147483584u) >> 2u) * 4 + 0))));
                                bool _14757 = !_14756;
                                uint _21066;
                                uint _21077;
                                uint _21088;
                                uint _21099;
                                uint _21110;
                                uint _21121;
                                uint _21132;
                                uint _21143;
                                uint _21154;
                                uint _21164;
                                uint _21174;
                                uint _21184;
                                uint _21194;
                                uint _21204;
                                uint _21214;
                                uint _21224;
                                uint _21234;
                                uint _21244;
                                uint _21254;
                                bool _21855;
                                int _21872;
                                if (_14561 ? _14757 : (_14566 ? _14757 : true))
                                {
                                    _21066 = _14740;
                                    _21077 = 0u;
                                    _21088 = _14554;
                                    _21099 = _9167;
                                    _21110 = _14556;
                                    _21121 = _14557;
                                    _21132 = _14558;
                                    _21143 = _14559;
                                    _21154 = _4225;
                                    _21164 = _4225;
                                    _21174 = _4225;
                                    _21184 = _4225;
                                    _21194 = _4225;
                                    _21204 = _4225;
                                    _21214 = _4225;
                                    _21224 = _4225;
                                    _21234 = _4225;
                                    _21244 = _4225;
                                    _21254 = _4225;
                                    _21855 = true;
                                    _21872 = _21869;
                                }
                                else
                                {
                                    uint _14766 = min(asuint(asfloat(_54.Load<uint>((_2927 >> 2u) * 4 + 0))), 999999u);
                                    uint _14773 = asuint(asfloat(heap_srv_raw(_14766).Load<uint>(shifted(_14766, (min((_14741 + 88u), 2147483584u) >> 2u) * 4 + 0))));
                                    uint _14783 = _14773 >> 9u;
                                    uint _14784 = _14773 >> 18u;
                                    bool _14795 = _14756 && (1u == (1u & _14773));
                                    float _14799 = exp2(float(int((_14773 >> 27u) - 24u)));
                                    float _14803 = float(510u & _14773) * _14799;
                                    float _14804 = float(510u & _14783) * _14799;
                                    float _14806 = float(510u & _14784) * _14799;
                                    uint _14807 = asuint(_14806);
                                    bool _14808 = _14756 && (1u == (1u & _14783));
                                    uint _14811 = (_14561 ? _14808 : (_14566 && _14808)) ? 3212836864u : 1065353216u;
                                    float _14814 = asfloat((_14561 ? _14795 : (_14566 && _14795)) ? 3212836864u : 1065353216u) * _14803;
                                    float _14816 = asfloat(_14811) * _14804;
                                    bool _14817 = _14756 && (1u == (1u & _14784));
                                    float _14822 = asfloat((_14561 ? _14817 : (_14566 && _14817)) ? 3212836864u : 1065353216u) * _14806;
                                    bool _14823 = 0u == (8u & asuint(asfloat(heap_srv_raw(_14766).Load<uint>(shifted(_14766, (min((_14741 + 4u), 2147483584u) >> 2u) * 4 + 0)))));
                                    bool _14824 = !_14823;
                                    uint _21065;
                                    uint _21076;
                                    uint _21087;
                                    uint _21098;
                                    uint _21109;
                                    uint _21120;
                                    uint _21131;
                                    uint _21142;
                                    uint _21153;
                                    uint _21163;
                                    uint _21173;
                                    uint _21183;
                                    uint _21193;
                                    uint _21203;
                                    uint _21213;
                                    uint _21223;
                                    uint _21233;
                                    uint _21243;
                                    uint _21253;
                                    bool _21854;
                                    int _21871;
                                    if (_14561 ? _14824 : (_14566 ? _14824 : true))
                                    {
                                        _21065 = _14740;
                                        _21076 = 1065353216u;
                                        _21087 = _14807;
                                        _21098 = _14811;
                                        _21109 = _14556;
                                        _21120 = _14557;
                                        _21131 = _14558;
                                        _21142 = _14559;
                                        _21153 = _4225;
                                        _21163 = _4225;
                                        _21173 = _4225;
                                        _21183 = _4225;
                                        _21193 = _4225;
                                        _21203 = _4225;
                                        _21213 = _4225;
                                        _21223 = _4225;
                                        _21233 = _4225;
                                        _21243 = _4225;
                                        _21253 = _4225;
                                        _21854 = true;
                                        _21871 = _21869;
                                    }
                                    else
                                    {
                                        uint _14833 = min(asuint(asfloat(_54.Load<uint>((_2927 >> 2u) * 4 + 0))), 999999u);
                                        uint _14840 = asuint(asfloat(heap_srv_raw(_14833).Load<uint>(shifted(_14833, (min((_14741 + 20u), 2147483584u) >> 2u) * 4 + 0))));
                                        float _14841 = _14816 * _14816;
                                        float _14842 = _14814 * _14814;
                                        float _14843 = _14842 + _14841;
                                        float _14844 = _14822 * _14822;
                                        float _14845 = _14844 + _14843;
                                        bool _14850 = 0u != _14840;
                                        bool _14851 = !_14850;
                                        uint _21064;
                                        uint _21075;
                                        uint _21086;
                                        uint _21097;
                                        uint _21108;
                                        uint _21119;
                                        uint _21130;
                                        uint _21141;
                                        uint _21152;
                                        uint _21162;
                                        uint _21172;
                                        uint _21182;
                                        uint _21192;
                                        uint _21202;
                                        uint _21212;
                                        uint _21222;
                                        uint _21232;
                                        uint _21242;
                                        uint _21252;
                                        bool _21853;
                                        int _21870;
                                        if (_14561 ? _14851 : (_14566 ? _14851 : true))
                                        {
                                            _21064 = _14740;
                                            _21075 = asuint(clamp(sqrt(_14845), 0.0f, 1.0f));
                                            _21086 = _14807;
                                            _21097 = asuint(_14845);
                                            _21108 = _14556;
                                            _21119 = _14557;
                                            _21130 = _14558;
                                            _21141 = _14559;
                                            _21152 = _4225;
                                            _21162 = _4225;
                                            _21172 = _4225;
                                            _21182 = _4225;
                                            _21192 = _4225;
                                            _21202 = _4225;
                                            _21212 = _4225;
                                            _21222 = _4225;
                                            _21232 = _4225;
                                            _21242 = _4225;
                                            _21252 = _4225;
                                            _21853 = true;
                                            _21870 = _21869;
                                        }
                                        else
                                        {
                                            float _14854 = asfloat(_14552);
                                            float _14855 = 1.0f - _14854;
                                            float _14857 = _14855 - asfloat(_14551);
                                            uint _14977;
                                            uint _14978;
                                            if (_14627)
                                            {
                                                _14977 = 4294967295u;
                                                _14978 = asuint(_14804);
                                            }
                                            else
                                            {
                                                uint _14859 = 7u & _14553;
                                                uint _14897 = (_14859 << 2u) + 52u;
                                                _14977 = _rhF.primitive; // triangle +52 / +56 by the pointer's kind: CommittedPrimitiveIndex
                                                _14978 = _14897;
                                            }
                                            uint _14985 = min(asuint(asfloat(_54.Load<uint>((_2927 >> 2u) * 4 + 0))), 999999u);
                                            uint _14999 = asuint(asfloat(heap_srv_raw(_14985).Load<uint>(shifted(_14985, (min((_14741 + 24u), 2147483584u) >> 2u) * 4 + 0))));
                                            uint _15000 = asuint(asfloat(heap_srv_raw(_14985).Load<uint>(shifted(_14985, (min((_14741 + 12u), 2147483584u) >> 2u) * 4 + 0)))) << 5u;
                                            bool _15001 = int(0u) > int(_14999);
                                            bool _15002 = !_15001;
                                            uint _15123;
                                            uint _15124;
                                            uint _15125;
                                            uint _15126;
                                            if (_14561 ? _15002 : (_14566 ? _15002 : true))
                                            {
                                                _15123 = _15000;
                                                _15124 = _14999;
                                                _15125 = _14977;
                                                _15126 = _14978;
                                            }
                                            else
                                            {
                                                uint _15007 = min(min((_15000 >> 5u), 606782u), 999999u);
                                                uint _15010 = min(0u, 2147483584u) >> 2u;
                                                float2 _15017 = asfloat(uint2(heap_srv_raw(NonUniformResourceIndex(_15007)).Load<uint>(shifted(_15007, _15010 * 4 + 0)), heap_srv_raw(NonUniformResourceIndex(_15007)).Load<uint>(shifted(_15007, (_15010 + 1u) * 4 + 0))));
                                                uint _15024 = ((asuint(_15017.x) << 4u) & 2097136u) | 12u;
                                                uint _15032 = asuint(asfloat(heap_srv_raw(NonUniformResourceIndex(_15007)).Load<uint>(shifted(_15007, (min(((_14977 << 2u) + _15024), 2147483584u) >> 2u) * 4 + 0))));
                                                uint _15037 = min((12u + (32752u & (_15032 >> 17u))), 2147483584u) >> 2u;
                                                float2 _15044 = asfloat(uint2(heap_srv_raw(NonUniformResourceIndex(_15007)).Load<uint>(shifted(_15007, _15037 * 4 + 0)), heap_srv_raw(NonUniformResourceIndex(_15007)).Load<uint>(shifted(_15007, (_15037 + 1u) * 4 + 0))));
                                                uint _15057 = (_15024 + (asuint(_15017.y) << 2u)) + ((((asuint(_15044.x) << 2u) & 65536u) | (65535u & asuint(_15044.y))) << 1u);
                                                uint _15059 = _15057 + (254u & (_15032 << 1u));
                                                uint _15066 = asuint(asfloat(heap_srv_raw(NonUniformResourceIndex(_15007)).Load<uint>(shifted(_15007, (min((2147483644u & _15059), 2147483584u) >> 2u) * 4 + 0))));
                                                uint _15073 = _15057 + (254u & (_15032 >> 6u));
                                                bool _15078 = _14756 && (_14823 && (_14850 && (_15001 && (1u == (1u & (_15059 >> 1u))))));
                                                uint _15088 = asuint(asfloat(heap_srv_raw(NonUniformResourceIndex(_15007)).Load<uint>(shifted(_15007, (min((2147483644u & _15073), 2147483584u) >> 2u) * 4 + 0))));
                                                uint _15095 = _15057 + (254u & (_15032 >> 13u));
                                                bool _15101 = _14756 && (_14823 && (_14850 && (_15001 && (1u == (1u & (_15073 >> 1u))))));
                                                uint _15110 = asuint(asfloat(heap_srv_raw(NonUniformResourceIndex(_15007)).Load<uint>(shifted(_15007, (min((2147483644u & _15095), 2147483584u) >> 2u) * 4 + 0))));
                                                uint _15114 = 1u & (_15095 >> 1u);
                                                bool _15119 = _14756 && (_14823 && (_14850 && (_15001 && (1u == _15114))));
                                                _15123 = _15114;
                                                _15124 = (_14561 ? _15078 : (_14566 && _15078)) ? (_15066 >> 16u) : (65535u & _15066);
                                                _15125 = (_14561 ? _15119 : (_14566 && _15119)) ? (_15110 >> 16u) : (65535u & _15110);
                                                _15126 = (_14561 ? _15101 : (_14566 && _15101)) ? (_15088 >> 16u) : (65535u & _15088);
                                            }
                                            uint _15152;
                                            uint _15153;
                                            uint _15154;
                                            if (_14561 ? _15001 : (_14566 ? _15001 : true))
                                            {
                                                _15152 = _15124;
                                                _15153 = _15125;
                                                _15154 = _15126;
                                            }
                                            else
                                            {
                                                uint _15132 = ((_15125 << 1u) + _15125) + (2147483647u & _15124);
                                                uint _15135 = min(min((_15123 >> 5u), 606782u), 999999u);
                                                _15152 = asuint(heap_buf(NonUniformResourceIndex(_15135)).Load(min(_15132, 134217727u)).x);
                                                _15153 = asuint(heap_buf(NonUniformResourceIndex(_15135)).Load(min((2u + _15132), 134217727u)).x);
                                                _15154 = asuint(heap_buf(NonUniformResourceIndex(_15135)).Load(min((1u + _15132), 134217727u)).x);
                                            }
                                            uint _15161 = min(asuint(asfloat(_54.Load<uint>((_2927 >> 2u) * 4 + 0))), 999999u);
                                            uint _15164 = min((_14741 + 28u), 2147483584u) >> 2u;
                                            float2 _15171 = asfloat(uint2(heap_srv_raw(_15161).Load<uint>(shifted(_15161, _15164 * 4 + 0)), heap_srv_raw(_15161).Load<uint>(shifted(_15161, (_15164 + 1u) * 4 + 0))));
                                            uint _15173 = asuint(_15171.x);
                                            uint _15175 = asuint(_15171.y);
                                            uint _15182 = min(min(((_14840 << 5u) >> 5u), 606782u), 999999u);
                                            uint _15188 = asuint(heap_buf(NonUniformResourceIndex(_15182)).Load(min((1u + ((_15152 + _15173) * _15175)), 134217727u)).x);
                                            uint _15191 = _15188 >> 9u;
                                            uint _15192 = _15188 >> 18u;
                                            bool _15205 = _14756 && (_14823 && (_14850 && (1u == (1u & _15188))));
                                            float _15209 = exp2(float(int((_15188 >> 27u) - 24u)));
                                            bool _15216 = _14756 && (_14823 && (_14850 && (1u == (1u & _15191))));
                                            float _15222 = _15209 * float(510u & _15188);
                                            float _15223 = _15209 * float(510u & _15191);
                                            bool _15226 = _14756 && (_14823 && (_14850 && (1u == (1u & _15192))));
                                            float _15230 = _15209 * float(510u & _15192);
                                            float _15232 = _15222 * asfloat((_14561 ? _15205 : (_14566 && _15205)) ? 3212836864u : 1065353216u);
                                            float _15234 = asfloat((_14561 ? _15216 : (_14566 && _15216)) ? 3212836864u : 1065353216u) * _15223;
                                            float _15236 = asfloat((_14561 ? _15226 : (_14566 && _15226)) ? 3212836864u : 1065353216u) * _15230;
                                            float _15237 = _14857 * _15232;
                                            float _15238 = _15237 + 0.0f;
                                            float _15239 = _14857 * _15234;
                                            float _15240 = _15239 + 0.0f;
                                            float _15242 = _14857 * _15236;
                                            float _15243 = _15242 + 0.0f;
                                            uint _15247 = asuint(heap_buf(NonUniformResourceIndex(_15182)).Load(min((1u + ((_15154 + _15173) * _15175)), 134217727u)).x);
                                            uint _15250 = _15247 >> 18u;
                                            uint _15251 = _15247 >> 9u;
                                            uint _15260 = 1u & _15250;
                                            bool _15264 = _14756 && (_14823 && (_14850 && (1u == (1u & _15247))));
                                            float _15268 = exp2(float(int((_15247 >> 27u) - 24u)));
                                            bool _15275 = _14756 && (_14823 && (_14850 && (1u == (1u & _15251))));
                                            float _15280 = _15268 * float(510u & _15247);
                                            float _15281 = _15268 * float(510u & _15251);
                                            bool _15284 = _14756 && (_14823 && (_14850 && (1u == _15260)));
                                            float _15288 = _15268 * float(510u & _15250);
                                            float _15291 = _15280 * asfloat((_14561 ? _15264 : (_14566 && _15264)) ? 3212836864u : 1065353216u);
                                            float _15293 = asfloat((_14561 ? _15275 : (_14566 && _15275)) ? 3212836864u : 1065353216u) * _15281;
                                            float _15295 = asfloat((_14561 ? _15284 : (_14566 && _15284)) ? 3212836864u : 1065353216u) * _15288;
                                            float _15296 = _14854 * _15291;
                                            float _15297 = _15296 + _15238;
                                            float _15299 = _14854 * _15293;
                                            float _15300 = _15299 + _15240;
                                            float _15302 = _14854 * _15295;
                                            float _15303 = _15302 + _15243;
                                            _21064 = _4225;
                                            _21075 = _4225;
                                            _21086 = _4225;
                                            _21097 = _4225;
                                            _21108 = _4225;
                                            _21119 = _4225;
                                            _21130 = _4225;
                                            _21141 = _4225;
                                            _21152 = _14740;
                                            _21162 = asuint(_15303);
                                            _21172 = asuint(_15297);
                                            _21182 = asuint(_15300);
                                            _21192 = asuint(heap_buf(NonUniformResourceIndex(_15182)).Load(min((1u + ((_15153 + _15173) * _15175)), 134217727u)).x);
                                            _21202 = _14551;
                                            _21212 = _15260;
                                            _21222 = asuint(_15209);
                                            _21232 = _14557;
                                            _21242 = _14558;
                                            _21252 = _14559;
                                            _21853 = false;
                                            _21870 = 0;
                                        }
                                        _21065 = _21064;
                                        _21076 = _21075;
                                        _21087 = _21086;
                                        _21098 = _21097;
                                        _21109 = _21108;
                                        _21120 = _21119;
                                        _21131 = _21130;
                                        _21142 = _21141;
                                        _21153 = _21152;
                                        _21163 = _21162;
                                        _21173 = _21172;
                                        _21183 = _21182;
                                        _21193 = _21192;
                                        _21203 = _21202;
                                        _21213 = _21212;
                                        _21223 = _21222;
                                        _21233 = _21232;
                                        _21243 = _21242;
                                        _21253 = _21252;
                                        _21854 = _21853;
                                        _21871 = _21870;
                                    }
                                    _21066 = _21065;
                                    _21077 = _21076;
                                    _21088 = _21087;
                                    _21099 = _21098;
                                    _21110 = _21109;
                                    _21121 = _21120;
                                    _21132 = _21131;
                                    _21143 = _21142;
                                    _21154 = _21153;
                                    _21164 = _21163;
                                    _21174 = _21173;
                                    _21184 = _21183;
                                    _21194 = _21193;
                                    _21204 = _21203;
                                    _21214 = _21213;
                                    _21224 = _21223;
                                    _21234 = _21233;
                                    _21244 = _21243;
                                    _21254 = _21253;
                                    _21855 = _21854;
                                    _21872 = _21871;
                                }
                                _20965 = _4225;
                                _20973 = _4225;
                                _20981 = _4225;
                                _20989 = _4225;
                                _20997 = _4225;
                                _21005 = _4225;
                                _21013 = _4225;
                                _21021 = _4225;
                                _21029 = _4225;
                                _21037 = _4225;
                                _21045 = _4225;
                                _21053 = _4225;
                                _21067 = _21066;
                                _21078 = _21077;
                                _21089 = _21088;
                                _21100 = _21099;
                                _21111 = _21110;
                                _21122 = _21121;
                                _21133 = _21132;
                                _21144 = _21143;
                                _21155 = _21154;
                                _21165 = _21164;
                                _21175 = _21174;
                                _21185 = _21184;
                                _21195 = _21194;
                                _21205 = _21204;
                                _21215 = _21214;
                                _21225 = _21224;
                                _21235 = _21234;
                                _21245 = _21244;
                                _21255 = _21254;
                                _21856 = _21855;
                                _21873 = _21872;
                            }
                            _20966 = _20965;
                            _20974 = _20973;
                            _20982 = _20981;
                            _20990 = _20989;
                            _20998 = _20997;
                            _21006 = _21005;
                            _21014 = _21013;
                            _21022 = _21021;
                            _21030 = _21029;
                            _21038 = _21037;
                            _21046 = _21045;
                            _21054 = _21053;
                            _21068 = _21067;
                            _21079 = _21078;
                            _21090 = _21089;
                            _21101 = _21100;
                            _21112 = _21111;
                            _21123 = _21122;
                            _21134 = _21133;
                            _21145 = _21144;
                            _21156 = _21155;
                            _21166 = _21165;
                            _21176 = _21175;
                            _21186 = _21185;
                            _21196 = _21195;
                            _21206 = _21205;
                            _21216 = _21215;
                            _21226 = _21225;
                            _21236 = _21235;
                            _21246 = _21245;
                            _21256 = _21255;
                            _21857 = _21856;
                            _21874 = _21873;
                        }
                        else
                        {
                            _20966 = _4225;
                            _20974 = _4225;
                            _20982 = _4225;
                            _20990 = _4225;
                            _20998 = _4225;
                            _21006 = _4225;
                            _21014 = _4225;
                            _21022 = _4225;
                            _21030 = _4225;
                            _21038 = _4225;
                            _21046 = _4225;
                            _21054 = _4225;
                            _21068 = _4225;
                            _21079 = _4225;
                            _21090 = _4225;
                            _21101 = _4225;
                            _21112 = _4225;
                            _21123 = _4225;
                            _21134 = _4225;
                            _21145 = _4225;
                            _21156 = _4225;
                            _21166 = _4225;
                            _21176 = _4225;
                            _21186 = _4225;
                            _21196 = _4225;
                            _21206 = _4225;
                            _21216 = _4225;
                            _21226 = _4225;
                            _21236 = _4225;
                            _21246 = _4225;
                            _21256 = _4225;
                            _21857 = false;
                            _21874 = _21869;
                        }
                        _20967 = _20966;
                        _20975 = _20974;
                        _20983 = _20982;
                        _20991 = _20990;
                        _20999 = _20998;
                        _21007 = _21006;
                        _21015 = _21014;
                        _21023 = _21022;
                        _21031 = _21030;
                        _21039 = _21038;
                        _21047 = _21046;
                        _21055 = _21054;
                        _21069 = _21068;
                        _21080 = _21079;
                        _21091 = _21090;
                        _21102 = _21101;
                        _21113 = _21112;
                        _21124 = _21123;
                        _21135 = _21134;
                        _21146 = _21145;
                        _15309 = _21156;
                        _15310 = _21166;
                        _15311 = _21176;
                        _15312 = _21186;
                        _15313 = _21196;
                        _15314 = _21206;
                        _15315 = _21216;
                        _15316 = _21226;
                        _15317 = _21236;
                        _15318 = _21246;
                        _15319 = _21256;
                        _21858 = _21857;
                        _20847 = _21874;
                    }
                    else
                    {
                        uint _2963 = countbits((WaveGetLaneIndex() >= 32u) ? 4294967295u : ((1u << (WaveGetLaneIndex() & 31u)) - 1u)); // set before the walk, read after X
                        // The walk of the heap copy, replaced by a host ray query (trace_shadow_rays.hlsli); its result in
                        // the registers the code after X reads ("Live at X"). The site: console view 0x1D90, root load 0x1DF4, root skip 0x1E18, E 0x1E58, W [0x1E58, 0x4838), X 0x72E8.
                        ShadowRaysPass _rpH;
                        _rpH.records = min(asuint(asfloat(_54.Load<uint>((_2927 >> 2u) * 4 + 0))), 999999u);
                        _rpH.palette = min(asuint(asfloat(_54.Load<uint>((_2923 >> 2u) * 4 + 0))), 999999u);
                        _rpH.key52 = _2137;
                        _rpH.key53 = _2159;
                        _rpH.lod_scale = _2783;
                        _rpH.zero_term = float3(asfloat(_2888), asfloat(_2889), asfloat(_2890));
                        // The structure in the view-heap slot of light record +0x60 bits 0-23 (0x1D90); title slot i is host
                        // slot i. Departure: a slot past the title's area (606782, where the
                        // translation clamps view slots) is not traced: the ray misses.
                        uint _rsH = asuint(asfloat(heap_srv_raw(_1982).Load<uint>(shifted(_1982, (min((_215 + 96u), 2147483584u) >> 2u) * 4 + 0)))) & 16777215u;
                        ShadowRaysHit _rhH = shadow_rays_miss(asfloat(_2952));
                        if (shows_structure(_rsH))
                        {
                            RaytracingAccelerationStructure _rsS = ResourceDescriptorHeap[_rsH];
                            _rhH = shadow_rays_trace(_rsS, float3(asfloat(_2888), asfloat(_2889), asfloat(_2890)), _2931, float3(_2776, _2778, _2780), asfloat(_2952), _rpH, _74);
                        }
                        uint _8395 = asuint(_rhH.t); // t, else t max
                        uint _8397 = asuint(_rhH.i); // I
                        uint _8396 = asuint(_rhH.j); // J
                        // The committed triangle and instance pointers: after X only tested (!= 0, the kind & 4 / & 7) and
                        // used as the addresses of the structure reads, which are the committed getters below.
                        uint _8398 = _rhH.hit ? 1u : 0u;
                        uint _8399 = _rhH.hit ? 1u : 0u;
                        // The pass count, which X counts as a hit when > 0xFFFE: the candidate loop's
                        // (trace_shadow_rays.hlsli, shadow_rays_trace_at).
                        uint _8400 = _rhH.count;
                        int _21861 = -1; // the walk's normal exit
                        bool _20868 = true; // the walk's normal exit
                        // Registers the walk uses as scratch (its stack, node and lane words): after X they enter only
                        // the initial values of the later loops that fill one element per iteration before it is read;
                        // they keep the values the console's root skip leaves in them.
                        uint _8401 = 0u;
                        uint _8402 = _2722;
                        uint _8403 = _1839;
                        uint _8404 = _2264;
                        uint _20964;
                        uint _20972;
                        uint _20980;
                        uint _20988;
                        uint _20996;
                        uint _21004;
                        uint _21012;
                        uint _21020;
                        uint _21028;
                        uint _21036;
                        uint _21044;
                        uint _21052;
                        uint _21063;
                        uint _21074;
                        uint _21085;
                        uint _21096;
                        uint _21107;
                        uint _21118;
                        uint _21129;
                        uint _21140;
                        uint _21151;
                        uint _21161;
                        uint _21171;
                        uint _21181;
                        uint _21191;
                        uint _21201;
                        uint _21211;
                        uint _21221;
                        uint _21231;
                        uint _21241;
                        uint _21251;
                        bool _21852;
                        int _21866;
                        if (_20868)
                        {
                            bool _8406 = 65534u < _8400;
                            bool _8410 = 0u != _8398;
                            bool _8412 = 0u != (_8410 ? ((4u > (4u & _8398)) ? 1u : 2u) : 0u);
                            uint _20963;
                            uint _20971;
                            uint _20979;
                            uint _20987;
                            uint _20995;
                            uint _21003;
                            uint _21011;
                            uint _21019;
                            uint _21027;
                            uint _21035;
                            uint _21043;
                            uint _21051;
                            uint _21062;
                            uint _21073;
                            uint _21084;
                            uint _21095;
                            uint _21106;
                            uint _21117;
                            uint _21128;
                            uint _21139;
                            uint _21150;
                            uint _21160;
                            uint _21170;
                            uint _21180;
                            uint _21190;
                            uint _21200;
                            uint _21210;
                            uint _21220;
                            uint _21230;
                            uint _21240;
                            uint _21250;
                            bool _21851;
                            int _21865;
                            if (_8406 ? false : (!_8412))
                            {
                                _20963 = _2719;
                                _20971 = _2720;
                                _20979 = _2721;
                                _20987 = 3296329728u;
                                _20995 = 1065353216u;
                                _21003 = _8399;
                                _21011 = _2963;
                                _21019 = _8401;
                                _21027 = _8402;
                                _21035 = 0u;
                                _21043 = _8403;
                                _21051 = _8404;
                                _21062 = _4225;
                                _21073 = _4225;
                                _21084 = _4225;
                                _21095 = _4225;
                                _21106 = _4225;
                                _21117 = _4225;
                                _21128 = _4225;
                                _21139 = _4225;
                                _21150 = _4225;
                                _21160 = _4225;
                                _21170 = _4225;
                                _21180 = _4225;
                                _21190 = _4225;
                                _21200 = _4225;
                                _21210 = _4225;
                                _21220 = _4225;
                                _21230 = _4225;
                                _21240 = _4225;
                                _21250 = _4225;
                                _21851 = false;
                                _21865 = _21861;
                            }
                            else
                            {
                                bool _8430 = 0u != _8399;
                                uint _8466 = _rhH.contribution; // instance +52 through the committed instance: CommittedInstanceContributionToHitGroupIndex
                                bool _8471 = _8430 ? (!_8410) : true;
                                bool _8473 = _8406 ? _8471 : (_8412 ? _8471 : true);
                                uint _8569;
                                if (_8473)
                                {
                                    _8569 = 0u;
                                }
                                else
                                {
                                    _8569 = _rhH.geometry; // triangle +48 >> 8 through the committed triangle: CommittedGeometryIndex
                                }
                                uint _8576 = min(asuint(asfloat(_54.Load<uint>((_325 >> 2u) * 4 + 0))), 999999u);
                                float _8586 = 0.0f + asfloat(_8395);
                                uint _8587 = asuint(_8586);
                                uint _8588 = (_8569 + (16383u & asuint(asfloat(_8466)))) * 116u;
                                uint _8595 = min(asuint(asfloat(_54.Load<uint>((_2927 >> 2u) * 4 + 0))), 999999u);
                                bool _8603 = asuint(asfloat(heap_srv_raw(_8576).Load<uint>(shifted(_8576, (min(1808u, 2147483584u) >> 2u) * 4 + 0)))) == asuint(asfloat(heap_srv_raw(_8595).Load<uint>(shifted(_8595, (min((_8588 + 8u), 2147483584u) >> 2u) * 4 + 0))));
                                bool _8604 = !_8603;
                                uint _21061;
                                uint _21072;
                                uint _21083;
                                uint _21094;
                                uint _21105;
                                uint _21116;
                                uint _21127;
                                uint _21138;
                                uint _21149;
                                uint _21159;
                                uint _21169;
                                uint _21179;
                                uint _21189;
                                uint _21199;
                                uint _21209;
                                uint _21219;
                                uint _21229;
                                uint _21239;
                                uint _21249;
                                bool _21850;
                                int _21864;
                                if (_8406 ? _8604 : (_8412 ? _8604 : true))
                                {
                                    _21061 = _8587;
                                    _21072 = 0u;
                                    _21083 = _8399;
                                    _21094 = _2963;
                                    _21105 = _8401;
                                    _21116 = _8402;
                                    _21127 = _8403;
                                    _21138 = _8404;
                                    _21149 = _4225;
                                    _21159 = _4225;
                                    _21169 = _4225;
                                    _21179 = _4225;
                                    _21189 = _4225;
                                    _21199 = _4225;
                                    _21209 = _4225;
                                    _21219 = _4225;
                                    _21229 = _4225;
                                    _21239 = _4225;
                                    _21249 = _4225;
                                    _21850 = true;
                                    _21864 = _21861;
                                }
                                else
                                {
                                    uint _8614 = min(asuint(asfloat(_54.Load<uint>((_2927 >> 2u) * 4 + 0))), 999999u);
                                    uint _8621 = asuint(asfloat(heap_srv_raw(_8614).Load<uint>(shifted(_8614, (min((_8588 + 88u), 2147483584u) >> 2u) * 4 + 0))));
                                    uint _8632 = _8621 >> 9u;
                                    uint _8633 = _8621 >> 18u;
                                    bool _8644 = _8603 && (1u == (1u & _8621));
                                    float _8648 = exp2(float(int((_8621 >> 27u) - 24u)));
                                    float _8652 = float(510u & _8621) * _8648;
                                    float _8653 = float(510u & _8632) * _8648;
                                    float _8655 = float(510u & _8633) * _8648;
                                    uint _8656 = asuint(_8655);
                                    bool _8657 = _8603 && (1u == (1u & _8632));
                                    uint _8660 = (_8406 ? _8657 : (_8412 && _8657)) ? 3212836864u : 1065353216u;
                                    float _8663 = asfloat((_8406 ? _8644 : (_8412 && _8644)) ? 3212836864u : 1065353216u) * _8652;
                                    float _8665 = asfloat(_8660) * _8653;
                                    bool _8666 = _8603 && (1u == (1u & _8633));
                                    float _8671 = asfloat((_8406 ? _8666 : (_8412 && _8666)) ? 3212836864u : 1065353216u) * _8655;
                                    bool _8672 = 0u == (8u & asuint(asfloat(heap_srv_raw(_8614).Load<uint>(shifted(_8614, (min((_8588 + 4u), 2147483584u) >> 2u) * 4 + 0)))));
                                    bool _8673 = !_8672;
                                    uint _21060;
                                    uint _21071;
                                    uint _21082;
                                    uint _21093;
                                    uint _21104;
                                    uint _21115;
                                    uint _21126;
                                    uint _21137;
                                    uint _21148;
                                    uint _21158;
                                    uint _21168;
                                    uint _21178;
                                    uint _21188;
                                    uint _21198;
                                    uint _21208;
                                    uint _21218;
                                    uint _21228;
                                    uint _21238;
                                    uint _21248;
                                    bool _21849;
                                    int _21863;
                                    if (_8406 ? _8673 : (_8412 ? _8673 : true))
                                    {
                                        _21060 = _8587;
                                        _21071 = 1065353216u;
                                        _21082 = _8656;
                                        _21093 = _8660;
                                        _21104 = _8401;
                                        _21115 = _8402;
                                        _21126 = _8403;
                                        _21137 = _8404;
                                        _21148 = _4225;
                                        _21158 = _4225;
                                        _21168 = _4225;
                                        _21178 = _4225;
                                        _21188 = _4225;
                                        _21198 = _4225;
                                        _21208 = _4225;
                                        _21218 = _4225;
                                        _21228 = _4225;
                                        _21238 = _4225;
                                        _21248 = _4225;
                                        _21849 = true;
                                        _21863 = _21861;
                                    }
                                    else
                                    {
                                        uint _8682 = min(asuint(asfloat(_54.Load<uint>((_2927 >> 2u) * 4 + 0))), 999999u);
                                        uint _8689 = asuint(asfloat(heap_srv_raw(_8682).Load<uint>(shifted(_8682, (min((_8588 + 20u), 2147483584u) >> 2u) * 4 + 0))));
                                        float _8690 = _8665 * _8665;
                                        float _8691 = _8663 * _8663;
                                        float _8692 = _8691 + _8690;
                                        float _8693 = _8671 * _8671;
                                        float _8694 = _8693 + _8692;
                                        bool _8699 = 0u != _8689;
                                        bool _8700 = !_8699;
                                        uint _21059;
                                        uint _21070;
                                        uint _21081;
                                        uint _21092;
                                        uint _21103;
                                        uint _21114;
                                        uint _21125;
                                        uint _21136;
                                        uint _21147;
                                        uint _21157;
                                        uint _21167;
                                        uint _21177;
                                        uint _21187;
                                        uint _21197;
                                        uint _21207;
                                        uint _21217;
                                        uint _21227;
                                        uint _21237;
                                        uint _21247;
                                        bool _21848;
                                        int _21862;
                                        if (_8406 ? _8700 : (_8412 ? _8700 : true))
                                        {
                                            _21059 = _8587;
                                            _21070 = asuint(clamp(sqrt(_8694), 0.0f, 1.0f));
                                            _21081 = _8656;
                                            _21092 = asuint(_8694);
                                            _21103 = _8401;
                                            _21114 = _8402;
                                            _21125 = _8403;
                                            _21136 = _8404;
                                            _21147 = _4225;
                                            _21157 = _4225;
                                            _21167 = _4225;
                                            _21177 = _4225;
                                            _21187 = _4225;
                                            _21197 = _4225;
                                            _21207 = _4225;
                                            _21217 = _4225;
                                            _21227 = _4225;
                                            _21237 = _4225;
                                            _21247 = _4225;
                                            _21848 = true;
                                            _21862 = _21861;
                                        }
                                        else
                                        {
                                            float _8703 = asfloat(_8397);
                                            float _8704 = 1.0f - _8703;
                                            float _8706 = _8704 - asfloat(_8396);
                                            uint _8826;
                                            uint _8827;
                                            if (_8473)
                                            {
                                                _8826 = 4294967295u;
                                                _8827 = asuint(_8653);
                                            }
                                            else
                                            {
                                                uint _8708 = 7u & _8398;
                                                uint _8746 = (_8708 << 2u) + 52u;
                                                _8826 = _rhH.primitive; // triangle +52 / +56 by the pointer's kind: CommittedPrimitiveIndex
                                                _8827 = _8746;
                                            }
                                            uint _8834 = min(asuint(asfloat(_54.Load<uint>((_2927 >> 2u) * 4 + 0))), 999999u);
                                            uint _8848 = asuint(asfloat(heap_srv_raw(_8834).Load<uint>(shifted(_8834, (min((_8588 + 24u), 2147483584u) >> 2u) * 4 + 0))));
                                            uint _8849 = asuint(asfloat(heap_srv_raw(_8834).Load<uint>(shifted(_8834, (min((_8588 + 12u), 2147483584u) >> 2u) * 4 + 0)))) << 5u;
                                            bool _8850 = int(0u) > int(_8848);
                                            bool _8851 = !_8850;
                                            uint _8972;
                                            uint _8973;
                                            uint _8974;
                                            uint _8975;
                                            if (_8406 ? _8851 : (_8412 ? _8851 : true))
                                            {
                                                _8972 = _8849;
                                                _8973 = _8848;
                                                _8974 = _8826;
                                                _8975 = _8827;
                                            }
                                            else
                                            {
                                                uint _8856 = min(min((_8849 >> 5u), 606782u), 999999u);
                                                uint _8859 = min(0u, 2147483584u) >> 2u;
                                                float2 _8866 = asfloat(uint2(heap_srv_raw(NonUniformResourceIndex(_8856)).Load<uint>(shifted(_8856, _8859 * 4 + 0)), heap_srv_raw(NonUniformResourceIndex(_8856)).Load<uint>(shifted(_8856, (_8859 + 1u) * 4 + 0))));
                                                uint _8873 = ((asuint(_8866.x) << 4u) & 2097136u) | 12u;
                                                uint _8881 = asuint(asfloat(heap_srv_raw(NonUniformResourceIndex(_8856)).Load<uint>(shifted(_8856, (min(((_8826 << 2u) + _8873), 2147483584u) >> 2u) * 4 + 0))));
                                                uint _8886 = min((12u + (32752u & (_8881 >> 17u))), 2147483584u) >> 2u;
                                                float2 _8893 = asfloat(uint2(heap_srv_raw(NonUniformResourceIndex(_8856)).Load<uint>(shifted(_8856, _8886 * 4 + 0)), heap_srv_raw(NonUniformResourceIndex(_8856)).Load<uint>(shifted(_8856, (_8886 + 1u) * 4 + 0))));
                                                uint _8906 = (_8873 + (asuint(_8866.y) << 2u)) + ((((asuint(_8893.x) << 2u) & 65536u) | (65535u & asuint(_8893.y))) << 1u);
                                                uint _8908 = _8906 + (254u & (_8881 << 1u));
                                                uint _8915 = asuint(asfloat(heap_srv_raw(NonUniformResourceIndex(_8856)).Load<uint>(shifted(_8856, (min((2147483644u & _8908), 2147483584u) >> 2u) * 4 + 0))));
                                                uint _8922 = _8906 + (254u & (_8881 >> 6u));
                                                bool _8927 = _8603 && (_8672 && (_8699 && (_8850 && (1u == (1u & (_8908 >> 1u))))));
                                                uint _8937 = asuint(asfloat(heap_srv_raw(NonUniformResourceIndex(_8856)).Load<uint>(shifted(_8856, (min((2147483644u & _8922), 2147483584u) >> 2u) * 4 + 0))));
                                                uint _8944 = _8906 + (254u & (_8881 >> 13u));
                                                bool _8950 = _8603 && (_8672 && (_8699 && (_8850 && (1u == (1u & (_8922 >> 1u))))));
                                                uint _8959 = asuint(asfloat(heap_srv_raw(NonUniformResourceIndex(_8856)).Load<uint>(shifted(_8856, (min((2147483644u & _8944), 2147483584u) >> 2u) * 4 + 0))));
                                                uint _8963 = 1u & (_8944 >> 1u);
                                                bool _8968 = _8603 && (_8672 && (_8699 && (_8850 && (1u == _8963))));
                                                _8972 = _8963;
                                                _8973 = (_8406 ? _8927 : (_8412 && _8927)) ? (_8915 >> 16u) : (65535u & _8915);
                                                _8974 = (_8406 ? _8968 : (_8412 && _8968)) ? (_8959 >> 16u) : (65535u & _8959);
                                                _8975 = (_8406 ? _8950 : (_8412 && _8950)) ? (_8937 >> 16u) : (65535u & _8937);
                                            }
                                            uint _9001;
                                            uint _9002;
                                            uint _9003;
                                            if (_8406 ? _8850 : (_8412 ? _8850 : true))
                                            {
                                                _9001 = _8973;
                                                _9002 = _8974;
                                                _9003 = _8975;
                                            }
                                            else
                                            {
                                                uint _8981 = ((_8974 << 1u) + _8974) + (2147483647u & _8973);
                                                uint _8984 = min(min((_8972 >> 5u), 606782u), 999999u);
                                                _9001 = asuint(heap_buf(NonUniformResourceIndex(_8984)).Load(min(_8981, 134217727u)).x);
                                                _9002 = asuint(heap_buf(NonUniformResourceIndex(_8984)).Load(min((2u + _8981), 134217727u)).x);
                                                _9003 = asuint(heap_buf(NonUniformResourceIndex(_8984)).Load(min((1u + _8981), 134217727u)).x);
                                            }
                                            uint _9010 = min(asuint(asfloat(_54.Load<uint>((_2927 >> 2u) * 4 + 0))), 999999u);
                                            uint _9013 = min((_8588 + 28u), 2147483584u) >> 2u;
                                            float2 _9020 = asfloat(uint2(heap_srv_raw(_9010).Load<uint>(shifted(_9010, _9013 * 4 + 0)), heap_srv_raw(_9010).Load<uint>(shifted(_9010, (_9013 + 1u) * 4 + 0))));
                                            uint _9022 = asuint(_9020.x);
                                            uint _9024 = asuint(_9020.y);
                                            uint _9031 = min(min(((_8689 << 5u) >> 5u), 606782u), 999999u);
                                            uint _9037 = asuint(heap_buf(NonUniformResourceIndex(_9031)).Load(min((1u + ((_9001 + _9022) * _9024)), 134217727u)).x);
                                            uint _9040 = _9037 >> 9u;
                                            uint _9041 = _9037 >> 18u;
                                            bool _9054 = _8603 && (_8672 && (_8699 && (1u == (1u & _9037))));
                                            float _9058 = exp2(float(int((_9037 >> 27u) - 24u)));
                                            bool _9065 = _8603 && (_8672 && (_8699 && (1u == (1u & _9040))));
                                            float _9071 = _9058 * float(510u & _9037);
                                            float _9072 = _9058 * float(510u & _9040);
                                            bool _9075 = _8603 && (_8672 && (_8699 && (1u == (1u & _9041))));
                                            float _9079 = _9058 * float(510u & _9041);
                                            float _9081 = _9071 * asfloat((_8406 ? _9054 : (_8412 && _9054)) ? 3212836864u : 1065353216u);
                                            float _9083 = asfloat((_8406 ? _9065 : (_8412 && _9065)) ? 3212836864u : 1065353216u) * _9072;
                                            float _9085 = asfloat((_8406 ? _9075 : (_8412 && _9075)) ? 3212836864u : 1065353216u) * _9079;
                                            float _9086 = _8706 * _9081;
                                            float _9087 = _9086 + 0.0f;
                                            float _9088 = _8706 * _9083;
                                            float _9089 = _9088 + 0.0f;
                                            float _9091 = _8706 * _9085;
                                            float _9092 = _9091 + 0.0f;
                                            uint _9096 = asuint(heap_buf(NonUniformResourceIndex(_9031)).Load(min((1u + ((_9003 + _9022) * _9024)), 134217727u)).x);
                                            uint _9099 = _9096 >> 18u;
                                            uint _9100 = _9096 >> 9u;
                                            uint _9109 = 1u & _9099;
                                            bool _9113 = _8603 && (_8672 && (_8699 && (1u == (1u & _9096))));
                                            float _9117 = exp2(float(int((_9096 >> 27u) - 24u)));
                                            bool _9124 = _8603 && (_8672 && (_8699 && (1u == (1u & _9100))));
                                            float _9129 = _9117 * float(510u & _9096);
                                            float _9130 = _9117 * float(510u & _9100);
                                            bool _9133 = _8603 && (_8672 && (_8699 && (1u == _9109)));
                                            float _9137 = _9117 * float(510u & _9099);
                                            float _9140 = _9129 * asfloat((_8406 ? _9113 : (_8412 && _9113)) ? 3212836864u : 1065353216u);
                                            float _9142 = asfloat((_8406 ? _9124 : (_8412 && _9124)) ? 3212836864u : 1065353216u) * _9130;
                                            float _9144 = asfloat((_8406 ? _9133 : (_8412 && _9133)) ? 3212836864u : 1065353216u) * _9137;
                                            float _9145 = _8703 * _9140;
                                            float _9146 = _9145 + _9087;
                                            float _9148 = _8703 * _9142;
                                            float _9149 = _9148 + _9089;
                                            float _9151 = _8703 * _9144;
                                            float _9152 = _9151 + _9092;
                                            _21059 = _4225;
                                            _21070 = _4225;
                                            _21081 = _4225;
                                            _21092 = _4225;
                                            _21103 = _4225;
                                            _21114 = _4225;
                                            _21125 = _4225;
                                            _21136 = _4225;
                                            _21147 = _8587;
                                            _21157 = asuint(_9152);
                                            _21167 = asuint(_9146);
                                            _21177 = asuint(_9149);
                                            _21187 = asuint(heap_buf(NonUniformResourceIndex(_9031)).Load(min((1u + ((_9002 + _9022) * _9024)), 134217727u)).x);
                                            _21197 = _8396;
                                            _21207 = _9109;
                                            _21217 = asuint(_9058);
                                            _21227 = _8402;
                                            _21237 = _8403;
                                            _21247 = _8404;
                                            _21848 = false;
                                            _21862 = 0;
                                        }
                                        _21060 = _21059;
                                        _21071 = _21070;
                                        _21082 = _21081;
                                        _21093 = _21092;
                                        _21104 = _21103;
                                        _21115 = _21114;
                                        _21126 = _21125;
                                        _21137 = _21136;
                                        _21148 = _21147;
                                        _21158 = _21157;
                                        _21168 = _21167;
                                        _21178 = _21177;
                                        _21188 = _21187;
                                        _21198 = _21197;
                                        _21208 = _21207;
                                        _21218 = _21217;
                                        _21228 = _21227;
                                        _21238 = _21237;
                                        _21248 = _21247;
                                        _21849 = _21848;
                                        _21863 = _21862;
                                    }
                                    _21061 = _21060;
                                    _21072 = _21071;
                                    _21083 = _21082;
                                    _21094 = _21093;
                                    _21105 = _21104;
                                    _21116 = _21115;
                                    _21127 = _21126;
                                    _21138 = _21137;
                                    _21149 = _21148;
                                    _21159 = _21158;
                                    _21169 = _21168;
                                    _21179 = _21178;
                                    _21189 = _21188;
                                    _21199 = _21198;
                                    _21209 = _21208;
                                    _21219 = _21218;
                                    _21229 = _21228;
                                    _21239 = _21238;
                                    _21249 = _21248;
                                    _21850 = _21849;
                                    _21864 = _21863;
                                }
                                _20963 = _4225;
                                _20971 = _4225;
                                _20979 = _4225;
                                _20987 = _4225;
                                _20995 = _4225;
                                _21003 = _4225;
                                _21011 = _4225;
                                _21019 = _4225;
                                _21027 = _4225;
                                _21035 = _4225;
                                _21043 = _4225;
                                _21051 = _4225;
                                _21062 = _21061;
                                _21073 = _21072;
                                _21084 = _21083;
                                _21095 = _21094;
                                _21106 = _21105;
                                _21117 = _21116;
                                _21128 = _21127;
                                _21139 = _21138;
                                _21150 = _21149;
                                _21160 = _21159;
                                _21170 = _21169;
                                _21180 = _21179;
                                _21190 = _21189;
                                _21200 = _21199;
                                _21210 = _21209;
                                _21220 = _21219;
                                _21230 = _21229;
                                _21240 = _21239;
                                _21250 = _21249;
                                _21851 = _21850;
                                _21865 = _21864;
                            }
                            _20964 = _20963;
                            _20972 = _20971;
                            _20980 = _20979;
                            _20988 = _20987;
                            _20996 = _20995;
                            _21004 = _21003;
                            _21012 = _21011;
                            _21020 = _21019;
                            _21028 = _21027;
                            _21036 = _21035;
                            _21044 = _21043;
                            _21052 = _21051;
                            _21063 = _21062;
                            _21074 = _21073;
                            _21085 = _21084;
                            _21096 = _21095;
                            _21107 = _21106;
                            _21118 = _21117;
                            _21129 = _21128;
                            _21140 = _21139;
                            _21151 = _21150;
                            _21161 = _21160;
                            _21171 = _21170;
                            _21181 = _21180;
                            _21191 = _21190;
                            _21201 = _21200;
                            _21211 = _21210;
                            _21221 = _21220;
                            _21231 = _21230;
                            _21241 = _21240;
                            _21251 = _21250;
                            _21852 = _21851;
                            _21866 = _21865;
                        }
                        else
                        {
                            _20964 = _4225;
                            _20972 = _4225;
                            _20980 = _4225;
                            _20988 = _4225;
                            _20996 = _4225;
                            _21004 = _4225;
                            _21012 = _4225;
                            _21020 = _4225;
                            _21028 = _4225;
                            _21036 = _4225;
                            _21044 = _4225;
                            _21052 = _4225;
                            _21063 = _4225;
                            _21074 = _4225;
                            _21085 = _4225;
                            _21096 = _4225;
                            _21107 = _4225;
                            _21118 = _4225;
                            _21129 = _4225;
                            _21140 = _4225;
                            _21151 = _4225;
                            _21161 = _4225;
                            _21171 = _4225;
                            _21181 = _4225;
                            _21191 = _4225;
                            _21201 = _4225;
                            _21211 = _4225;
                            _21221 = _4225;
                            _21231 = _4225;
                            _21241 = _4225;
                            _21251 = _4225;
                            _21852 = false;
                            _21866 = _21861;
                        }
                        _20967 = _20964;
                        _20975 = _20972;
                        _20983 = _20980;
                        _20991 = _20988;
                        _20999 = _20996;
                        _21007 = _21004;
                        _21015 = _21012;
                        _21023 = _21020;
                        _21031 = _21028;
                        _21039 = _21036;
                        _21047 = _21044;
                        _21055 = _21052;
                        _21069 = _21063;
                        _21080 = _21074;
                        _21091 = _21085;
                        _21102 = _21096;
                        _21113 = _21107;
                        _21124 = _21118;
                        _21135 = _21129;
                        _21146 = _21140;
                        _15309 = _21151;
                        _15310 = _21161;
                        _15311 = _21171;
                        _15312 = _21181;
                        _15313 = _21191;
                        _15314 = _21201;
                        _15315 = _21211;
                        _15316 = _21221;
                        _15317 = _21231;
                        _15318 = _21241;
                        _15319 = _21251;
                        _21858 = _21852;
                        _20847 = _21866;
                    }
                    uint _15369;
                    uint _15370;
                    uint _15371;
                    uint _15372;
                    uint _15373;
                    uint _15374;
                    uint _15375;
                    uint _15376;
                    bool _20842;
                    switch (_20847)
                    {
                        case 0:
                        {
                            uint _15321 = _15313 >> 9u;
                            uint _15323 = _15313 >> 18u;
                            float _15335 = exp2(float(int((_15313 >> 27u) - 24u)));
                            float _15340 = _15335 * float(510u & _15321);
                            float _15341 = _15335 * float(510u & _15313);
                            float _15343 = _15335 * float(510u & _15323);
                            float _15346 = asfloat((1u == (1u & _15321)) ? 3212836864u : 1065353216u) * _15340;
                            float _15348 = _15341 * asfloat((1u == (1u & _15313)) ? 3212836864u : 1065353216u);
                            float _15350 = asfloat((1u == (1u & _15323)) ? 3212836864u : 1065353216u) * _15343;
                            float _15351 = asfloat(_15314);
                            float _15353 = _15351 * _15346;
                            float _15354 = _15353 + asfloat(_15312);
                            float _15356 = _15351 * _15348;
                            float _15357 = _15356 + asfloat(_15311);
                            float _15359 = _15351 * _15350;
                            float _15360 = _15359 + asfloat(_15310);
                            float _15361 = _15354 * _15354;
                            float _15362 = _15357 * _15357;
                            float _15363 = _15362 + _15361;
                            float _15364 = _15360 * _15360;
                            float _15365 = _15364 + _15363;
                            _15369 = _15309;
                            _15370 = asuint(clamp(sqrt(_15365), 0.0f, 1.0f));
                            _15371 = _15315;
                            _15372 = asuint(_15341);
                            _15373 = _15316;
                            _15374 = _15317;
                            _15375 = _15318;
                            _15376 = _15319;
                            _20842 = true;
                            break;
                        }
                        case 1:
                        {
                            return;
                        }
                        default:
                        {
                            _15369 = _21069;
                            _15370 = _21080;
                            _15371 = _21091;
                            _15372 = _21102;
                            _15373 = _21113;
                            _15374 = _21124;
                            _15375 = _21135;
                            _15376 = _21146;
                            _20842 = _21858;
                            break;
                        }
                    }
                    uint _20968;
                    uint _20976;
                    uint _20984;
                    uint _20992;
                    uint _21000;
                    uint _21008;
                    uint _21016;
                    uint _21024;
                    uint _21032;
                    uint _21040;
                    uint _21048;
                    uint _21056;
                    if (_20842)
                    {
                        float _15378 = 0.0f + asfloat(_15370);
                        _20968 = _2719;
                        _20976 = _2720;
                        _20984 = _2721;
                        _20992 = _15369;
                        _21000 = 0u;
                        _21008 = _15371;
                        _21016 = _15372;
                        _21024 = _15373;
                        _21032 = _15374;
                        _21040 = asuint(_15378);
                        _21048 = _15375;
                        _21056 = _15376;
                    }
                    else
                    {
                        _20968 = _20967;
                        _20976 = _20975;
                        _20984 = _20983;
                        _20992 = _20991;
                        _21000 = _20999;
                        _21008 = _21007;
                        _21016 = _21015;
                        _21024 = _21023;
                        _21032 = _21031;
                        _21040 = _21039;
                        _21048 = _21047;
                        _21056 = _21055;
                    }
                    _20969 = _20968;
                    _20977 = _20976;
                    _20985 = _20984;
                    _20993 = _20992;
                    _21001 = _21000;
                    _21009 = _21008;
                    _21017 = _21016;
                    _21025 = _21024;
                    _21033 = _21032;
                    _21041 = _21040;
                    _21049 = _21048;
                    _21057 = _21056;
                }
                _20970 = _20969;
                _20978 = _20977;
                _20986 = _20985;
                _20994 = _20993;
                _21002 = _21001;
                _21010 = _21009;
                _21018 = _21017;
                _21026 = _21025;
                _21034 = _21033;
                _21042 = _21041;
                _21050 = _21049;
                _21058 = _21057;
            }
            _15390 = _20970;
            _15391 = _20978;
            _15392 = _20986;
            _15393 = _20994;
            _15394 = _21002;
            _15395 = _21010;
            _15396 = _21018;
            _15397 = _21026;
            _15398 = _21034;
            _15399 = _21042;
            _15400 = _21050;
            _15401 = _21058;
        }
        float _15402 = _234 - _971;
        float _15403 = _228 - _953;
        float _15404 = _240 - _959;
        uint _15405 = _215 + 128u;
        uint _15414 = min(asuint(asfloat(_54.Load<uint>((_181 >> 2u) * 4 + 0))), 999999u);
        float _15422 = _15402 * _15402;
        uint _15428 = asuint(asfloat(heap_srv_raw(_15414).Load<uint>(shifted(_15414, (min(_15405, 2147483584u) >> 2u) * 4 + 0))));
        uint4 _15445 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_126 >> 2u) * 4 + 0))), 12u));
        float _15448 = _15403 * _15403;
        float _15449 = _15448 + _15422;
        float _15450 = _15404 * _15404;
        float _15451 = _15450 + _15449;
        float2 _15455 = spvUnpackHalf2x16(_15428 & 65535u);
        float _15456 = _15455.x;
        uint _15457 = asuint(_15456);
        float2 _15459 = spvUnpackHalf2x16((_15428 >> 16u) & 65535u);
        float _15460 = _15459.x;
        uint _15461 = asuint(_15460);
        float _15462 = 1.0f / sqrt(_15451);
        float _15469 = (((_15457 | _15461) & 2147483647u) == 0u) ? asfloat(_15457 & _15461) : max(_15456, _15460);
        uint _15471 = asuint(_15469);
        float _15482 = asfloat(_15393);
        float _15483 = _15482 * _15462;
        float _15484 = ((((_15471 | 953267991u) & 2147483647u) == 0u) ? asfloat(_15471 & 953267991u) : max(_15469, 9.9999997473787516355514526367188e-05f)) * _15483;
        float _15487 = asfloat(_15445.x) * _944;
        float _15491 = ((asuint(_15484) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _15484);
        float _15492 = 4.0f * _15487;
        uint _15493 = WaveReadLaneFirst(asuint(asfloat(heap_srv_raw(_15414).Load<uint>(shifted(_15414, (min(((_211 * 512u) + 108u), 2147483584u) >> 2u) * 4 + 0)))));
        float _15494 = 0.0199999995529651641845703125f * _15491;
        uint _15496 = asuint(_15494);
        float _15510 = asfloat(_15399) + asfloat((((_15493 >> 22u) & 1u) != 0u) ? asuint(spvUnpackHalf2x16(asuint(asfloat(heap_srv_raw(_15414).Load<uint>(shifted(_15414, (min((_15405 + 4u), 2147483584u) >> 2u) * 4 + 0)))) & 65535u).x) : 0u);
        uint _15532;
        if ((_15510 > ((((981668463u | _15496) & 2147483647u) == 0u) ? asfloat(981668463u & _15496) : max(0.001000000047497451305389404296875f, _15494))) && (_15510 > _15492))
        {
            _15532 = 4294967295u;
        }
        else
        {
            _15532 = (asuint(table_cbv(asuint(asfloat(_54.Load<uint>((min((((_119 + 5824u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 13u)).y != 0u) ? 4294967295u : 0u;
        }
        uint _15537 = min((((_119 + 3520u) >> 5u) << 2u), 2147483584u);
        uint4 _15539 = WaveActiveBallot(4294967295u == _15532);
        uint _15543 = uint(countbits(_15539.x) != 0u);
        bool _15545 = _15543 != 0u;
        uint _15551 = min(asuint(asfloat(_54.Load<uint>((_167 >> 2u) * 4 + 0))), 999999u);
        bool _15558 = ((_15493 >> 21u) & 1u) != 0u;
        uint _15564 = min(asuint(asfloat(_54.Load<uint>((_181 >> 2u) * 4 + 0))), 999999u);
        heap_rwtex2d_float(_15551)[uint2(_302, _303)] = asfloat(_15545 ? 2u : 0u).x;
        uint _15580 = (asuint(asfloat(heap_srv_raw(_15564).Load<uint>(shifted(_15564, (min((_215 + 52u), 2147483584u) >> 2u) * 4 + 0)))) >> 16u) & 511u;
        heap_rwtex2d_float(_15551)[uint2(_302, _303)] = asfloat(asuint(heap_rwtex2d_float(_15551)[uint2(_302, _303)].xxxx.x) | (16u & _320)).x;
        uint _15585 = _15545 ? 0u : 1065353216u;
        uint _15588 = (WaveGetLaneIndex() & 3u) << 1u;
        uint _15592 = WaveGetLaneIndex() & 4294967292u;
        uint _15593 = _15592 | ((177u >> _15588) & 3u);
        uint _15594 = WaveReadLaneAt(_15394, _15593);
        uint _15596 = WaveReadLaneAt(_15585, _15593);
        uint _15599 = _15592 | ((27u >> _15588) & 3u);
        uint _15600 = WaveReadLaneAt(_15585, _15599);
        uint _15603 = _15592 | ((78u >> _15588) & 3u);
        uint _15604 = WaveReadLaneAt(_15585, _15603);
        uint _15605 = WaveReadLaneAt(_15394, _15599);
        uint _15606 = WaveReadLaneAt(_15394, _15603);
        uint _15607 = WaveReadLaneAt(_945, _15593);
        uint _15608 = WaveReadLaneAt(_945, _15599);
        uint _15609 = WaveReadLaneAt(_945, _15603);
        uint _19164;
        uint _19165;
        uint _19166;
        uint _19167;
        uint _19168;
        uint _19169;
        uint _19170;
        uint _19171;
        uint _19172;
        uint _19173;
        if ((_15543 == 0u) ? (_15558 ? (!(_15580 < 511u)) : true) : true)
        {
            uint _18719;
            uint _18721;
            uint _18723;
            uint _18725;
            uint _18729;
            uint _18733;
            uint _18967;
            float _18979;
            uint _18993;
            bool _18994;
            bool _19005;
            bool _19010;
            float _19012;
            uint _19021;
            uint _19022;
            uint _18715;
            uint _18717;
            uint _18727;
            uint _18731;
            uint _18735;
            uint _19141;
            uint _18710 = 0u;
            uint _18712 = 0u;
            uint _18714 = _495;
            uint _18716 = _15390;
            uint _18718 = _15391;
            uint _18720 = _15392;
            uint _18722 = 0u;
            uint _18724 = 0u;
            uint _18726 = _15395;
            uint _18728 = _15397;
            uint _18730 = _15398;
            uint _18732 = _15400;
            uint _18734 = _15401;
            uint _18737;
            uint _18739;
            float _18750;
            float _18778;
            bool _18789;
            bool _18793;
            bool _18799;
            uint _18800;
            bool _18801;
            uint _18804;
            uint _18805;
            uint _18806;
            uint _18810;
            bool _18817;
            uint _18825;
            bool _18826;
            bool _18835;
            for (;;)
            {
                _18737 = _473 + _393;
                _18739 = (_479 + _394) + (_18712 >> 1u);
                uint _18745 = min(asuint(asfloat(_54.Load<uint>((_194 >> 2u) * 4 + 0))), 999999u);
                _18750 = asfloat(heap_srv_raw(_18745).Load<uint>(shifted(_18745, (_619 >> 2u) * 4 + 0)));
                uint _18777 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_335 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_18737, _18739), 0u)).y);
                _18778 = asfloat(heap_srv_raw(_18745).Load<uint>(shifted(_18745, (_624 >> 2u) * 4 + 0))) + 1.0f;
                float _18779 = _18778 - heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15537 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_18737, _18739), 0u)).x;
                float _18783 = 1.0f / _18779;
                float _18788 = _18750 * _18783;
                _18789 = _18750 == 0.0f;
                float _18792 = (_18789 || (_18783 == 0.0f)) ? 0.0f : _18788;
                _18793 = _18712 == 0u;
                float _18796 = (-0.0f) - _18792;
                float _18797 = ((1u == (3u & _18777)) || ((2u == (7u & _18777)) || (1u == (1u & (_18777 >> 6u))))) ? _18796 : _18792;
                uint _18798 = asuint(_18797);
                _18799 = _18712 == 2u;
                _18800 = _18793 ? 0u : _18716;
                _18801 = _18712 == 3u;
                float _18803 = 1.0f / abs(_18797);
                _18804 = _18799 ? 0u : _18734;
                _18805 = _18801 ? 0u : _18714;
                _18806 = 2147483647u & _18798;
                float _18808 = (-0.0f) - abs(_944);
                _18810 = 2147483647u & _945;
                bool _18812 = 0.0199999995529651641845703125f > abs(mad(_18808, _18803, 1.0f));
                _18817 = 0.0f > _944;
                _18825 = _18812 ? ((_18812 ? ((_18812 && (0.0f > _18797)) ? 4294967295u : 0u) : _18730) + uint(_18812 && (0.0f < _18797))) : _18730;
                _18826 = 0.0f < _944;
                _18835 = 4294967295u == (_18812 ? ((_18812 && (_18825 != (_18812 ? ((_18812 ? ((_18812 && _18817) ? 4294967295u : 0u) : 4294967295u) + uint(_18812 && _18826)) : _18798))) ? 4294967295u : 0u) : 4294967295u);
                uint _18934;
                uint _18935;
                uint _18936;
                if (_18835)
                {
                    float _18838 = 1.0f / abs(asfloat(_15607));
                    float _18839 = asfloat(_15594);
                    float _18840 = 0.25f * _18839;
                    bool _18841 = _18839 == 0.0f;
                    float _18844 = 1.0f / asfloat(_18810);
                    float _18845 = asfloat(_15394);
                    float _18849 = 1.0f / abs(asfloat(_15609));
                    float _18851 = (-0.0f) - asfloat(_18806);
                    float _18853 = asfloat(_15606);
                    float _18857 = 1.0f / abs(asfloat(_15608));
                    bool _18860 = 0.02500000037252902984619140625f > abs(mad(_18851, _18838, 1.0f));
                    float _18861 = asfloat(_15605);
                    bool _18866 = 0.02500000037252902984619140625f > abs(mad(_18851, _18844, 1.0f));
                    bool _18869 = 0.02500000037252902984619140625f > abs(mad(_18851, _18849, 1.0f));
                    bool _18873 = 0.02500000037252902984619140625f > abs(mad(_18851, _18857, 1.0f));
                    uint _18926;
                    uint _18927;
                    uint _18928;
                    if (_18860 ? false : (_18866 ? false : (_18869 ? false : (!_18873))))
                    {
                        _18926 = _18825;
                        _18927 = 0u;
                        _18928 = asuint(mad(0.25f, _18861, mad(0.25f, _18853, mad(0.25f, _18845, _18841 ? 0.0f : _18840))));
                    }
                    else
                    {
                        float _18880 = asfloat(_18866 ? 1065353216u : 0u);
                        float _18881 = asfloat(_18860 ? 1065353216u : 0u);
                        float _18882 = _18880 + _18881;
                        float _18883 = asfloat(_18873 ? 1065353216u : 0u);
                        float _18884 = asfloat(_18869 ? 1065353216u : 0u);
                        float _18885 = _18883 + _18884;
                        float _18886 = _18882 + _18885;
                        float _18888 = 1.0f / _18886;
                        float _18889 = _18888 * _18881;
                        bool _18890 = _18888 == 0.0f;
                        float _18893 = (_18890 || (_18881 == 0.0f)) ? 0.0f : _18889;
                        float _18894 = _18888 * _18880;
                        float _18897 = (_18890 || (_18880 == 0.0f)) ? 0.0f : _18894;
                        float _18898 = _18888 * _18884;
                        float _18901 = (_18890 || (_18884 == 0.0f)) ? 0.0f : _18898;
                        float _18902 = _18888 * _18883;
                        float _18905 = (_18890 || (_18883 == 0.0f)) ? 0.0f : _18902;
                        float _18906 = _18839 * _18893;
                        bool _18907 = _18893 == 0.0f;
                        float _18910 = asfloat(_15596);
                        float _18911 = _18910 * _18893;
                        _18926 = asuint(_18886);
                        _18927 = asuint(mad(asfloat(_15600), _18905, mad(asfloat(_15604), _18901, mad(asfloat(_15585), _18897, ((_18910 == 0.0f) || _18907) ? 0.0f : _18911))));
                        _18928 = asuint(mad(_18861, _18905, mad(_18853, _18901, mad(_18845, _18897, (_18841 || _18907) ? 0.0f : _18906))));
                    }
                    uint _18930 = uint(asfloat(_18927));
                    _18934 = _18801 ? _18930 : _18714;
                    _18717 = _18793 ? _18930 : _18716;
                    _18935 = _18799 ? _18930 : _18734;
                    _18731 = _18926;
                    _18936 = _18928;
                }
                else
                {
                    _18934 = _18805;
                    _18717 = _18800;
                    _18935 = _18804;
                    _18731 = _18825;
                    _18936 = _15394;
                }
                uint _18937 = 1u + _18737;
                uint _18960 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_335 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_18937, _18739), 0u)).y);
                _18967 = uint((uint64_t(_18712) | (uint64_t(uint(int(_18712) >> int(31u))) << 32ull)) << 2ull);
                uint _18971 = ((_18967 + 45960u) - 45832u) >> 2u;
                float _18976 = asfloat(_85[(_18971 > 77u) ? 77u : _18971]);
                float _18977 = asfloat(_18936);
                _18979 = mad(_18976, _18977, asfloat(_18722));
                float _18980 = _18778 - heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15537 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_18937, _18739), 0u)).x;
                float _18984 = 1.0f / _18980;
                float _18989 = _18750 * _18984;
                float _18992 = (_18789 || (_18984 == 0.0f)) ? 0.0f : _18989;
                _18993 = _18712 + 1u;
                _18994 = _18993 == 1u;
                float _18997 = (-0.0f) - _18992;
                float _18998 = ((1u == (3u & _18960)) || ((2u == (7u & _18960)) || (1u == (1u & (_18960 >> 6u))))) ? _18997 : _18992;
                float _19000 = _18976 * _18977;
                float _19004 = ((_18976 == 0.0f) || (_18977 == 0.0f)) ? 0.0f : _19000;
                _19005 = _18993 == 2u;
                float _19008 = 1.0f / abs(_18998);
                _19010 = _18993 == 3u;
                _19012 = mad(_19004, _19004, asfloat(_18724));
                uint _19013 = uint(mad(_19004, 255.0f, 0.5f));
                float _19017 = asfloat(_18810);
                float _19018 = (-0.0f) - _19017;
                float _19019 = mad(_19018, _19008, 1.0f);
                _18719 = _18793 ? _19013 : _18718;
                _19021 = _18801 ? _19013 : _18720;
                _19022 = _18799 ? _19013 : _18728;
                bool _19024 = 0.0199999995529651641845703125f > abs(_19019);
                if (4294967295u == (_19024 ? ((_19024 && ((_19024 ? ((_19024 ? ((_19024 && (0.0f > _18998)) ? 4294967295u : 0u) : _18935) + uint(_19024 && (0.0f < _18998))) : _18935) != (_19024 ? ((_19024 ? ((_19024 && _18817) ? 4294967295u : 0u) : 4294967295u) + uint(_19024 && _18826)) : asuint(_19019)))) ? 4294967295u : 0u) : 4294967295u))
                {
                    float _19048 = 1.0f / abs(asfloat(_15607));
                    float _19049 = asfloat(_15594);
                    float _19050 = 0.25f * _19049;
                    bool _19051 = _19049 == 0.0f;
                    float _19053 = 1.0f / _19017;
                    float _19054 = asfloat(_15394);
                    float _19058 = 1.0f / abs(asfloat(_15609));
                    float _19060 = (-0.0f) - asfloat(2147483647u & asuint(_18998));
                    float _19062 = asfloat(_15606);
                    float _19066 = 1.0f / abs(asfloat(_15608));
                    bool _19069 = 0.02500000037252902984619140625f > abs(mad(_19060, _19048, 1.0f));
                    float _19070 = asfloat(_15605);
                    bool _19075 = 0.02500000037252902984619140625f > abs(mad(_19060, _19053, 1.0f));
                    bool _19078 = 0.02500000037252902984619140625f > abs(mad(_19060, _19058, 1.0f));
                    bool _19082 = 0.02500000037252902984619140625f > abs(mad(_19060, _19066, 1.0f));
                    uint _19134;
                    uint _19135;
                    if (_19069 ? false : (_19075 ? false : (_19078 ? false : (!_19082))))
                    {
                        _19134 = asuint(mad(0.25f, _19070, mad(0.25f, _19062, mad(0.25f, _19054, _19051 ? 0.0f : _19050))));
                        _19135 = 0u;
                    }
                    else
                    {
                        float _19089 = asfloat(_19075 ? 1065353216u : 0u);
                        float _19090 = asfloat(_19069 ? 1065353216u : 0u);
                        float _19091 = _19089 + _19090;
                        float _19092 = asfloat(_19082 ? 1065353216u : 0u);
                        float _19093 = asfloat(_19078 ? 1065353216u : 0u);
                        float _19094 = _19092 + _19093;
                        float _19095 = _19091 + _19094;
                        float _19096 = 1.0f / _19095;
                        float _19097 = _19096 * _19090;
                        bool _19098 = _19096 == 0.0f;
                        float _19101 = (_19098 || (_19090 == 0.0f)) ? 0.0f : _19097;
                        float _19102 = _19096 * _19089;
                        float _19105 = (_19098 || (_19089 == 0.0f)) ? 0.0f : _19102;
                        float _19106 = _19096 * _19093;
                        float _19109 = (_19098 || (_19093 == 0.0f)) ? 0.0f : _19106;
                        float _19110 = _19096 * _19092;
                        float _19113 = (_19098 || (_19092 == 0.0f)) ? 0.0f : _19110;
                        float _19114 = _19049 * _19101;
                        bool _19115 = _19101 == 0.0f;
                        float _19118 = asfloat(_15596);
                        float _19119 = _19118 * _19101;
                        _19134 = asuint(mad(_19070, _19113, mad(_19062, _19109, mad(_19054, _19105, (_19051 || _19115) ? 0.0f : _19114))));
                        _19135 = asuint(mad(asfloat(_15600), _19113, mad(asfloat(_15604), _19109, mad(asfloat(_15585), _19105, ((_19118 == 0.0f) || _19115) ? 0.0f : _19119))));
                    }
                    uint _19137 = uint(asfloat(_19135));
                    _18715 = _19010 ? _19137 : _18934;
                    _18727 = _18994 ? _19137 : _18726;
                    _19141 = _19134;
                    _18735 = _19005 ? _19137 : _18935;
                }
                else
                {
                    _18715 = _19010 ? 0u : _18934;
                    _18727 = _18994 ? 0u : _18726;
                    _19141 = _15394;
                    _18735 = _19005 ? 0u : _18935;
                }
                uint _19145 = ((45964u + _18967) - 45832u) >> 2u;
                float _19150 = asfloat(_85[(_19145 > 77u) ? 77u : _19145]);
                float _19151 = asfloat(_19141);
                float _19152 = _19150 * _19151;
                float _19156 = ((_19150 == 0.0f) || (_19151 == 0.0f)) ? 0.0f : _19152;
                _18723 = asuint(mad(_19150, _19151, _18979));
                _18725 = asuint(mad(_19156, _19156, _19012));
                uint _19160 = uint(mad(_19156, 255.0f, 0.5f));
                _18729 = _19005 ? _19160 : _19022;
                _18733 = _18994 ? _19160 : _18732;
                _18721 = _19010 ? _19160 : _19021;
                uint _18713 = _18993 + 1u;
                uint _18711 = _18710 + 1u;
                if ((_18713 == 4u) || (_18711 >= 4096u))
                {
                    break;
                }
                else
                {
                    _18710 = _18711;
                    _18712 = _18713;
                    _18714 = _18715;
                    _18716 = _18717;
                    _18718 = _18719;
                    _18720 = _18721;
                    _18722 = _18723;
                    _18724 = _18725;
                    _18726 = _18727;
                    _18728 = _18729;
                    _18730 = _18731;
                    _18732 = _18733;
                    _18734 = _18735;
                    continue;
                }
            }
            _19164 = _18715;
            _19165 = _18717;
            _19166 = _18719;
            _19167 = _18721;
            _19168 = _18723;
            _19169 = _18725;
            _19170 = _18727;
            _19171 = _18729;
            _19172 = _18733;
            _19173 = _18735;
        }
        else
        {
            uint _15617 = min((((_118 + 288u) >> 5u) << 2u), 2147483584u);
            uint _15626 = _479 + _394;
            uint _15627 = _473 + _393;
            uint _15645 = min(asuint(asfloat(_54.Load<uint>((min((((_118 + 128u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
            uint _15657 = min(asuint(asfloat(_54.Load<uint>((min((((_118 + 160u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
            uint _15659 = 63u & _473;
            uint _15660 = 63u & _479;
            float _15661 = asfloat(_15392);
            float _15662 = _15661 * _15661;
            bool _15663 = _15661 == 0.0f;
            uint _15670 = min(asuint(asfloat(_54.Load<uint>((_194 >> 2u) * 4 + 0))), 999999u);
            float _15676 = asfloat(heap_srv_raw(_15670).Load<uint>(shifted(_15670, (min(4u, 2147483584u) >> 2u) * 4 + 0)));
            float _15680 = asfloat(heap_srv_raw(_15670).Load<uint>(shifted(_15670, (_619 >> 2u) * 4 + 0)));
            float _15690 = asfloat(heap_srv_raw(_15670).Load<uint>(shifted(_15670, (_568 >> 2u) * 4 + 0)));
            float _15694 = asfloat(heap_srv_raw(_15670).Load<uint>(shifted(_15670, (_574 >> 2u) * 4 + 0)));
            float _15698 = asfloat(heap_srv_raw(_15670).Load<uint>(shifted(_15670, (_580 >> 2u) * 4 + 0)));
            float _15702 = asfloat(heap_srv_raw(_15670).Load<uint>(shifted(_15670, (_586 >> 2u) * 4 + 0)));
            float _15704 = asfloat(_15391);
            uint _15706 = WaveReadLaneFirst(uint(asfloat(_15445.y)));
            float _15708 = asfloat(_15390);
            float4 _15710 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15617 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_15627, _15626), 0u));
            uint _15736 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_335 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_15627, _15626), 0u)).y);
            float _15740 = rsqrt(mad(_15708, _15708, mad(_15704, _15704, _15663 ? 0.0f : _15662)));
            float _15741 = 0.5f + float(_15627);
            uint _15742 = _15580 << 3u;
            float _15743 = 0.5f + float(_15626);
            uint _15744 = min(_15742, 2147483584u);
            uint _15749 = asuint(asfloat(heap_srv_raw(_15657).Load<uint>(shifted(_15657, (_15744 >> 2u) * 4 + 0))));
            uint _15751 = min((_15742 + 4u), 2147483584u);
            uint _15756 = asuint(asfloat(heap_srv_raw(_15657).Load<uint>(shifted(_15657, (_15751 >> 2u) * 4 + 0))));
            float _15757 = asfloat(heap_srv_raw(_15670).Load<uint>(shifted(_15670, (_624 >> 2u) * 4 + 0))) + 1.0f;
            uint _15762 = asuint(asfloat(heap_srv_raw(_15645).Load<uint>(shifted(_15645, (_15744 >> 2u) * 4 + 0))));
            uint _15767 = asuint(asfloat(heap_srv_raw(_15645).Load<uint>(shifted(_15645, (_15751 >> 2u) * 4 + 0))));
            float _15770 = float((_15706 & 63u) & 255u);
            float _15771 = _15740 * _15704;
            bool _15772 = _15740 == 0.0f;
            float _15775 = (_15772 || (_15704 == 0.0f)) ? 0.0f : _15771;
            float _15776 = _15740 * _15661;
            float _15778 = (_15772 || _15663) ? 0.0f : _15776;
            float _15779 = 0.61803400516510009765625f * _15770;
            float _15781 = (_15770 == 0.0f) ? 0.0f : _15779;
            float _15782 = _15710.x + _15741;
            float _15783 = _15757 - heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15537 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_15627, _15626), 0u)).x;
            float _15787 = _15698 * _15782;
            bool _15788 = _15698 == 0.0f;
            float _15792 = 1.0f / _15783;
            float _15794 = _15710.y + _15743;
            float _15796 = mad(_15690, (_15788 || (_15782 == 0.0f)) ? 0.0f : _15787, -0.5f);
            float _15799 = _15740 * _15708;
            float _15802 = (_15772 || (_15708 == 0.0f)) ? 0.0f : _15799;
            float _15803 = _15702 * _15794;
            bool _15804 = _15702 == 0.0f;
            uint _15808 = uint(_15796);
            float _15811 = mad(_15694, (_15804 || (_15794 == 0.0f)) ? 0.0f : _15803, -0.5f);
            float _15812 = _15680 * _15792;
            bool _15813 = _15680 == 0.0f;
            float _15816 = (_15813 || (_15792 == 0.0f)) ? 0.0f : _15812;
            float _15819 = frac(mad(0.61803400516510009765625f, _15770, heap_tex2darray(min(asuint(asfloat(_54.Load<uint>((_364 >> 2u) * 4 + 0))), 999999u)).Load(int4(uint3(_15659, _15660, 0u), 0u)).x));
            float _15821 = (_15819 >= 1.0f) ? 0.999999940395355224609375f : _15819;
            float _15825 = (-0.0f) - _15816;
            float _15826 = ((1u == (3u & _15736)) || ((2u == (7u & _15736)) || (1u == (1u & (_15736 >> 6u))))) ? _15825 : _15816;
            uint _15827 = uint(_15811);
            uint _16368;
            uint _16369;
            uint _16370;
            uint _16371;
            uint _16372;
            if ((_15762 > _15808) || (_15767 < _15808))
            {
                _16368 = _15396;
                _16369 = _15399;
                _16370 = 1065353216u;
                _16371 = _15394;
                _16372 = 0u;
            }
            else
            {
                uint _15829 = _142 + 1u;
                float _15834 = frac(_15796);
                float _15836 = (_15834 >= 1.0f) ? 0.999999940395355224609375f : _15834;
                uint _15837 = (_141 << 2u) & 4u;
                float _15838 = frac(_15811);
                float _15840 = (_15838 >= 1.0f) ? 0.999999940395355224609375f : _15838;
                float _15841 = 1.0f / float(_15829 & 255u);
                float _15843 = 1.0f - _15836;
                float _15845 = 4294966784.0f * _15841;
                uint _15850 = WaveReadLaneFirst(uint((_15841 == 0.0f) ? 0.0f : _15845));
                uint _15862 = uint((uint64_t(_15808) * uint64_t(_15850 + uint((uint64_t(_15850) * uint64_t((~_142) * _15850)) >> 32ull))) >> 32ull);
                uint _15865 = _15808 - (_15862 * _15829);
                bool _15866 = _15829 <= _15865;
                uint _15868 = _15866 ? (1u + _15862) : _15862;
                uint _15874 = _15749 + _15808;
                uint _15879 = _15756 + _15827;
                float _15884 = 1.0f - _15840;
                float _15885 = mad(_15843, _15840, _15884);
                float _15886 = mad(_15840, _15836, _15885);
                bool _15890 = (0.0f < _15886) || (0.0f > _15886);
                float _15891 = _15884 * _15843;
                uint _15897 = _15890 ? asuint(((_15884 == 0.0f) || (_15843 == 0.0f)) ? 0.0f : _15891) : asuint(_15843);
                float _15898 = _15886 * _15821;
                uint _15905 = _15890 ? 0u : 4294967295u;
                float _15906 = asfloat(_15890 ? asuint(((_15886 == 0.0f) || (_15821 == 0.0f)) ? 0.0f : _15898) : asuint(_15821));
                bool _15908 = _15906 > asfloat(_15897);
                bool _15910 = _15890 && _15908;
                uint _15919 = _15910 ? ((_15890 && (_15908 && (_15906 > _15884))) ? (_15910 ? ((_15890 && (_15908 && (_15906 > _15885))) ? 3u : 2u) : _15905) : 1u) : _15905;
                uint _15920 = 1u & _15919;
                uint _15921 = _15920 + ((_15837 ^ 7u) & ((_15829 <= (_15866 ? (_15865 - _15829) : _15865)) ? (1u + _15868) : _15868));
                uint _15922 = _15919 >> 1u;
                uint _15925 = _15922 + (7u & _15827);
                bool _15928 = int(7u) < int(_15925);
                uint _15934 = _15928 ? (_15925 + (_15928 ? ((_15928 ? uint(int(_15925) >> int(31u)) : _15921) >> 29u) : _15921)) : _15921;
                uint _15937 = _15928 ? (4294967288u & _15934) : _15897;
                uint _15941 = _15928 ? (_15925 - _15937) : _15925;
                uint _15961;
                uint _15962;
                if (_15928)
                {
                    _15961 = _15928 ? uint(int(_15934) >> int(3u)) : _15399;
                    _15962 = _15941;
                }
                else
                {
                    bool _15942 = int(0u) > int(_15941);
                    uint _15944 = _15942 ? (1u + _15941) : _15941;
                    uint _15950 = _15942 ? (_15944 + (_15942 ? ((_15942 ? uint(int(_15944) >> int(31u)) : _15934) >> 29u) : _15934)) : _15934;
                    _15961 = _15942 ? (4294967295u + (_15942 ? uint(int(_15950) >> int(3u)) : _15934)) : 0u;
                    _15962 = _15942 ? (7u + (_15942 ? (_15944 - (_15942 ? (4294967288u & _15950) : _15937)) : _15941)) : _15941;
                }
                uint _15975 = ((7u < _15921) ? (_15921 >> 3u) : 0u) + uint(int(_15874 + (uint(int(_15874) >> int(31u)) >> 29u)) >> int(3u));
                uint _15976 = _15961 + uint(int(_15879 + (uint(int(_15879) >> int(31u)) >> 29u)) >> int(3u));
                uint _15980 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 320u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_15975, _15976), 0u)).x);
                uint _16096;
                uint _16097;
                uint _16098;
                if (4294967295u != _15980)
                {
                    float _15995 = float(_15980);
                    float _16000 = 1.0f / asfloat((_142 != 0u) ? 1097859072u : 1132396544u);
                    float _16001 = _15995 * _16000;
                    uint _20960;
                    uint _20961;
                    uint _20962;
                    if (255u < _15980)
                    {
                        uint4 _16023 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_126 >> 2u) * 4 + 0))), 5u));
                        uint _16024 = _16023.x;
                        uint _16025 = 4294967040u + _15980;
                        float _16030 = 1.0f / float(_16024);
                        float _16031 = 4294966784.0f * _16030;
                        uint _16035 = WaveReadLaneFirst(uint((_16030 == 0.0f) ? 0.0f : _16031));
                        uint _16047 = uint((uint64_t(_16025) * uint64_t(_16035 + uint((uint64_t(_16035) * uint64_t((-_16024) * _16035)) >> 32ull))) >> 32ull);
                        uint _16050 = _16025 - (_16047 * _16024);
                        bool _16051 = _16024 <= _16050;
                        uint _16053 = _16051 ? (1u + _16047) : _16047;
                        uint _16057 = (_16024 <= (_16051 ? (_16050 - _16024) : _16050)) ? (1u + _16053) : _16053;
                        uint _16079 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 224u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2((((_15837 ^ 4u) + 4u) * (_16025 - (_16057 * _16024))) + (7u & _15921), (_16057 << 3u) + _15962), 0u)).x);
                        float _16084 = float((_16079 >> 2u) & 255u);
                        float _16085 = 0.01587301678955554962158203125f * _16084;
                        float _16088 = (_16084 == 0.0f) ? 0.0f : _16085;
                        float _16092 = _16088 * _16088;
                        _20960 = asuint((_16088 == 0.0f) ? 0.0f : _16092);
                        _20961 = _16047;
                        _20962 = asuint(float((_16079 & 3u) & 255u));
                    }
                    else
                    {
                        _20960 = asuint(((_15995 == 0.0f) || (_16000 == 0.0f)) ? 0.0f : _16001);
                        _20961 = _15961;
                        _20962 = asuint(float(asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 352u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_15975, _15976), 0u)).x)));
                    }
                    _16096 = _20960;
                    _16097 = _20961;
                    _16098 = _20962;
                }
                else
                {
                    _16096 = _15394;
                    _16097 = _15961;
                    _16098 = 0u;
                }
                bool _16101 = 0u != _495;
                float _16106 = 0.5f + float(int(uint(int(_15796)) + _15920));
                float _16107 = 0.5f + float(int(uint(int(_15811)) + _15922));
                float _16108 = _15698 * _16106;
                float _16111 = (_15788 || (_16106 == 0.0f)) ? 0.0f : _16108;
                float _16112 = _15702 * _16107;
                float _16115 = (_15804 || (_16107 == 0.0f)) ? 0.0f : _16112;
                float _16116 = mad(_16111, 2.0f, -1.0f);
                uint _16119 = _16101 ? 4294967295u : 0u;
                bool _16121 = abs(_16116) < 1.0f;
                bool _16123 = abs(mad(_16115, 2.0f, -1.0f)) < 1.0f;
                uint _16359;
                uint _16360;
                uint _16361;
                uint _16362;
                uint _16363;
                if (_16121 ? (!_16123) : true)
                {
                    _16359 = _16119;
                    _16360 = _16096;
                    _16361 = 1065353216u;
                    _16362 = 0u;
                    _16363 = _15394;
                }
                else
                {
                    float _16138 = _15676 + _15676;
                    float _16139 = 1.0f / _15694;
                    float _16140 = 1.0f - mad(_15702, _16107, _16115);
                    float _16142 = asfloat(_16098);
                    float _16144 = abs(_15826);
                    float _16145 = _16144 * _16138;
                    float _16149 = ((_16144 == 0.0f) || (_16138 == 0.0f)) ? 0.0f : _16145;
                    float _16150 = _16149 * _16139;
                    float _16154 = ((_16149 == 0.0f) || (_16139 == 0.0f)) ? 0.0f : _16150;
                    float _16155 = _15741 + _15741;
                    uint _16166 = min(asuint(asfloat(_54.Load<uint>((_194 >> 2u) * 4 + 0))), 999999u);
                    float _16204 = _15743 + _15743;
                    float _16205 = mad(_16155, _15698, -1.0f);
                    float _16206 = (-0.0f) - _16204;
                    float _16207 = mad(_16206, _15702, 1.0f);
                    uint _16223 = asuint(asfloat(_54.Load<uint>((min((((_119 + 5824u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                    uint4 _16227 = asuint(table_cbv(_16223, 0u));
                    uint4 _16233 = asuint(table_cbv(_16223, 1u));
                    uint4 _16239 = asuint(table_cbv(_16223, 2u));
                    uint4 _16245 = asuint(table_cbv(_16223, 3u));
                    float _16259 = mad(asfloat(_16233.x), _16116, mad(asfloat(_16233.y), _16140, asfloat(_16233.z)));
                    float _16261 = mad(asfloat(_16227.x), _16116, mad(asfloat(_16227.y), _16140, asfloat(_16227.z)));
                    float _16263 = mad(asfloat(_16239.x), _16116, mad(asfloat(_16239.y), _16140, asfloat(_16239.z)));
                    float _16264 = abs(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 256u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).SampleLevel(_75, float2(_16111, _16115), 0.0f).x);
                    float _16265 = _16259 * _16264;
                    bool _16267 = _16264 == 0.0f;
                    float _16270 = _16261 * _16264;
                    float _16274 = _16263 * _16264;
                    float _16278 = (-0.0f) - (((_16259 == 0.0f) || _16267) ? 0.0f : _16265);
                    float _16280 = (-0.0f) - (((_16261 == 0.0f) || _16267) ? 0.0f : _16270);
                    float _16282 = (-0.0f) - (((_16263 == 0.0f) || _16267) ? 0.0f : _16274);
                    float _16285 = asfloat(_16245.y) + mad(mad(asfloat(heap_srv_raw(_16166).Load<uint>(shifted(_16166, (_646 >> 2u) * 4 + 0))), _16205, mad(_16207, asfloat(heap_srv_raw(_16166).Load<uint>(shifted(_16166, (_652 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_16166).Load<uint>(shifted(_16166, (_658 >> 2u) * 4 + 0))))), _16144, _16278);
                    float _16287 = asfloat(_16245.x) + mad(mad(asfloat(heap_srv_raw(_16166).Load<uint>(shifted(_16166, (_629 >> 2u) * 4 + 0))), _16205, mad(_16207, asfloat(heap_srv_raw(_16166).Load<uint>(shifted(_16166, (_634 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_16166).Load<uint>(shifted(_16166, (_640 >> 2u) * 4 + 0))))), _16144, _16280);
                    float _16289 = asfloat(_16245.z) + mad(mad(asfloat(heap_srv_raw(_16166).Load<uint>(shifted(_16166, (_592 >> 2u) * 4 + 0))), _16205, mad(_16207, asfloat(heap_srv_raw(_16166).Load<uint>(shifted(_16166, (_598 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_16166).Load<uint>(shifted(_16166, (_604 >> 2u) * 4 + 0))))), _16144, _16282);
                    float _16290 = _16285 * _15778;
                    bool _16291 = _16285 == 0.0f;
                    float _16295 = _16285 * _16285;
                    float _16299 = mad(_16289, _15802, mad(_16287, _15775, (_16291 || (_15778 == 0.0f)) ? 0.0f : _16290));
                    float _16301 = (-0.0f) - _16299;
                    float _16309 = asfloat((_16121 && (_16123 && (0.0f > _15826))) ? 1086324736u : 1108344832u);
                    float _16310 = _16154 * _16309;
                    bool _16315 = sqrt(mad(_16301, _16299, mad(_16289, _16289, mad(_16287, _16287, _16291 ? 0.0f : _16295)))) < (((_16154 == 0.0f) || (_16309 == 0.0f)) ? 0.0f : _16310);
                    uint _16318 = uint(_16121 && (_16123 && _16315));
                    uint _16322 = (_16121 && (_16123 && ((0.0f == _16142) && _16315))) ? 0u : _16318;
                    bool _16323 = 0u == _16322;
                    bool _16325 = _16121 && (_16123 && _16323);
                    bool _16329 = _16101 ? false : (!_16323);
                    float _16330 = 1.0f + _16142;
                    uint _16332 = _16329 ? asuint(_16330) : _16119;
                    float _16334 = asfloat(_16096);
                    float _16335 = asfloat(_15394) - _16334;
                    uint _16340 = 1077936128u | _16332;
                    uint _16347 = _16329 ? asuint(((_16340 & 2147483647u) == 0u) ? asfloat(_16340) : min(3.0f, asfloat(_16332))) : (_16325 ? 1065353216u : _16098);
                    float _16349 = 1.0f / asfloat(_16347);
                    uint _16355 = asuint(mad(asfloat(_16329 ? asuint(_16349) : _16119), asfloat(_16329 ? asuint(_16335) : _16318), _16334));
                    _16359 = _16329 ? 0u : _16119;
                    _16360 = _16329 ? _16355 : _16096;
                    _16361 = _16347;
                    _16362 = _16322;
                    _16363 = _16329 ? _16355 : (_16325 ? _15394 : _16096);
                }
                _16368 = _16360;
                _16369 = _16097;
                _16370 = _16361;
                _16371 = _16363;
                _16372 = uint((0u == _16362) && (4294967295u == _16359));
            }
            bool _16375 = 0u != _16372;
            float _16376 = abs(_15826);
            float _16377 = 1.0f / _16376;
            float _16380 = abs(_944);
            float _16381 = (-0.0f) - _16380;
            uint _16489;
            uint _16490;
            uint _16491;
            uint _16492;
            if (0u != (_16375 ? ((_16375 && (0.0199999995529651641845703125f <= abs(asfloat(_16375 ? asuint(mad(_16381, asfloat(_16375 ? asuint(_16377) : 0u), 1.0f)) : 0u)))) ? _16372 : 0u) : 0u))
            {
                float _16395 = 1.0f / abs(asfloat(_15607));
                float _16396 = asfloat(_15594);
                float _16397 = 0.25f * _16396;
                bool _16398 = _16396 == 0.0f;
                float _16400 = 1.0f / _16380;
                float _16401 = asfloat(_15394);
                float _16405 = 1.0f / abs(asfloat(_15609));
                float _16406 = (-0.0f) - _16376;
                float _16408 = asfloat(_15606);
                float _16412 = 1.0f / abs(asfloat(_15608));
                bool _16415 = 0.02500000037252902984619140625f > abs(mad(_16406, _16395, 1.0f));
                float _16417 = asfloat(_15605);
                bool _16422 = 0.02500000037252902984619140625f > abs(mad(_16406, _16400, 1.0f));
                bool _16425 = 0.02500000037252902984619140625f > abs(mad(_16406, _16405, 1.0f));
                bool _16429 = 0.02500000037252902984619140625f > abs(mad(_16406, _16412, 1.0f));
                uint _16483;
                uint _16484;
                uint _16485;
                uint _16486;
                if (_16415 ? false : (_16422 ? false : (_16425 ? false : (!_16429))))
                {
                    _16483 = 0u;
                    _16484 = _16368;
                    _16485 = _16369;
                    _16486 = asuint(mad(0.25f, _16417, mad(0.25f, _16408, mad(0.25f, _16401, _16398 ? 0.0f : _16397))));
                }
                else
                {
                    float _16436 = asfloat(_16422 ? 1065353216u : 0u);
                    float _16437 = asfloat(_16415 ? 1065353216u : 0u);
                    float _16438 = _16436 + _16437;
                    float _16439 = asfloat(_16429 ? 1065353216u : 0u);
                    float _16440 = asfloat(_16425 ? 1065353216u : 0u);
                    float _16441 = _16439 + _16440;
                    float _16442 = _16438 + _16441;
                    float _16443 = 1.0f / _16442;
                    float _16444 = _16443 * _16437;
                    bool _16445 = _16443 == 0.0f;
                    float _16448 = (_16445 || (_16437 == 0.0f)) ? 0.0f : _16444;
                    float _16449 = _16443 * _16436;
                    float _16452 = (_16445 || (_16436 == 0.0f)) ? 0.0f : _16449;
                    float _16454 = _16443 * _16440;
                    float _16457 = (_16445 || (_16440 == 0.0f)) ? 0.0f : _16454;
                    float _16459 = _16443 * _16439;
                    float _16462 = (_16445 || (_16439 == 0.0f)) ? 0.0f : _16459;
                    float _16463 = _16396 * _16448;
                    bool _16464 = _16448 == 0.0f;
                    float _16467 = asfloat(_15596);
                    float _16468 = _16467 * _16448;
                    _16483 = asuint(mad(asfloat(_15600), _16462, mad(asfloat(_15604), _16457, mad(asfloat(_15585), _16452, ((_16467 == 0.0f) || _16464) ? 0.0f : _16468))));
                    _16484 = asuint(_16452);
                    _16485 = asuint(_16457);
                    _16486 = asuint(mad(_16417, _16462, mad(_16408, _16457, mad(_16401, _16452, (_16398 || _16464) ? 0.0f : _16463))));
                }
                _16489 = uint(asfloat(_16483));
                _16490 = _16484;
                _16491 = _16485;
                _16492 = _16486;
            }
            else
            {
                _16489 = uint(asfloat(_16370));
                _16490 = _16368;
                _16491 = _16369;
                _16492 = _16371;
            }
            uint _16501 = 1u + _473;
            uint _16513 = _16501 + _393;
            uint _16514 = 63u & _16501;
            float _16517 = asfloat((6.103515625e-05f <= asfloat(_16492)) ? _16492 : 0u);
            float _16519 = _16517 * _16517;
            float _16522 = 0.5f + float(_16513);
            uint _16523 = asuint(_16522);
            float4 _16525 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15617 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_16513, _15626), 0u));
            uint _16551 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_335 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_16513, _15626), 0u)).y);
            float _16555 = _16525.x + _16522;
            float _16556 = _15757 - heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15537 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_16513, _15626), 0u)).x;
            float _16560 = _15698 * _16555;
            float _16564 = _16525.y + _15743;
            float _16565 = 1.0f / _16556;
            float _16568 = mad(_15690, (_15788 || (_16555 == 0.0f)) ? 0.0f : _16560, -0.5f);
            float _16570 = _15702 * _16564;
            uint _16574 = uint(_16568);
            float _16576 = _15781 + heap_tex2darray(min(asuint(asfloat(_54.Load<uint>((_364 >> 2u) * 4 + 0))), 999999u)).Load(int4(uint3(_16514, _15660, 0u), 0u)).x;
            float _16577 = mad(_15694, (_15804 || (_16564 == 0.0f)) ? 0.0f : _16570, -0.5f);
            float _16578 = _15680 * _16565;
            float _16581 = (_15813 || (_16565 == 0.0f)) ? 0.0f : _16578;
            float _16584 = frac(_16576);
            float _16586 = (_16584 >= 1.0f) ? 0.999999940395355224609375f : _16584;
            float _16589 = (-0.0f) - _16581;
            float _16590 = ((1u == (3u & _16551)) || ((2u == (7u & _16551)) || (1u == (1u & (_16551 >> 6u))))) ? _16589 : _16581;
            uint _16591 = uint(_16577);
            uint _17118;
            uint _17119;
            uint _17120;
            if ((_15762 > _16574) || (_15767 < _16574))
            {
                _17118 = _15394;
                _17119 = 1065353216u;
                _17120 = 0u;
            }
            else
            {
                uint _16593 = _142 + 1u;
                float _16598 = frac(_16568);
                float _16600 = (_16598 >= 1.0f) ? 0.999999940395355224609375f : _16598;
                uint _16601 = (_141 << 2u) & 4u;
                float _16602 = frac(_16577);
                float _16604 = (_16602 >= 1.0f) ? 0.999999940395355224609375f : _16602;
                float _16605 = 1.0f / float(_16593 & 255u);
                float _16607 = 1.0f - _16600;
                float _16609 = 1.0f - _16604;
                float _16610 = mad(_16607, _16604, _16609);
                float _16611 = 4294966784.0f * _16605;
                float _16614 = mad(_16604, _16600, _16610);
                uint _16616 = WaveReadLaneFirst(uint((_16605 == 0.0f) ? 0.0f : _16611));
                uint _16628 = uint((uint64_t(_16574) * uint64_t(_16616 + uint((uint64_t(_16616) * uint64_t((~_142) * _16616)) >> 32ull))) >> 32ull);
                uint _16630 = _16574 - (_16628 * _16593);
                bool _16632 = _16593 <= _16630;
                uint _16635 = _16632 ? (1u + _16628) : _16628;
                uint _16640 = _15749 + _16574;
                uint _16645 = _15756 + _16591;
                bool _16653 = (0.0f < _16614) || (0.0f > _16614);
                float _16654 = _16609 * _16607;
                uint _16660 = _16653 ? asuint(((_16609 == 0.0f) || (_16607 == 0.0f)) ? 0.0f : _16654) : asuint(_16607);
                float _16661 = _16614 * _16586;
                uint _16668 = _16653 ? 0u : 4294967295u;
                float _16669 = asfloat(_16653 ? asuint(((_16614 == 0.0f) || (_16586 == 0.0f)) ? 0.0f : _16661) : _16490);
                bool _16671 = _16669 > asfloat(_16660);
                bool _16673 = _16653 && _16671;
                uint _16682 = _16673 ? ((_16653 && (_16671 && (_16669 > _16609))) ? (_16673 ? ((_16653 && (_16671 && (_16669 > _16610))) ? 3u : 2u) : _16668) : 1u) : _16668;
                uint _16683 = 1u & _16682;
                uint _16684 = _16682 >> 1u;
                uint _16685 = _16683 + ((_16601 ^ 7u) & ((_16593 <= (_16632 ? (_16630 - _16593) : _16630)) ? (1u + _16635) : _16635));
                uint _16686 = _16684 + (7u & _16591);
                bool _16691 = int(7u) < int(_16686);
                uint _16697 = _16691 ? (_16686 + (_16691 ? ((_16691 ? uint(int(_16686) >> int(31u)) : _16685) >> 29u) : _16685)) : _16685;
                uint _16699 = _16691 ? (4294967288u & _16697) : _16660;
                uint _16703 = _16691 ? (_16686 - _16699) : _16686;
                uint _16723;
                uint _16724;
                if (_16691)
                {
                    _16723 = _16691 ? uint(int(_16697) >> int(3u)) : _16491;
                    _16724 = _16703;
                }
                else
                {
                    bool _16704 = int(0u) > int(_16703);
                    uint _16706 = _16704 ? (1u + _16703) : _16703;
                    uint _16712 = _16704 ? (_16706 + (_16704 ? ((_16704 ? uint(int(_16706) >> int(31u)) : _16697) >> 29u) : _16697)) : _16697;
                    _16723 = _16704 ? (4294967295u + (_16704 ? uint(int(_16712) >> int(3u)) : _16697)) : 0u;
                    _16724 = _16704 ? (7u + (_16704 ? (_16706 - (_16704 ? (4294967288u & _16712) : _16699)) : _16703)) : _16703;
                }
                uint _16737 = ((7u < _16685) ? (_16685 >> 3u) : 0u) + uint(int(_16640 + (uint(int(_16640) >> int(31u)) >> 29u)) >> int(3u));
                uint _16738 = _16723 + uint(int(_16645 + (uint(int(_16645) >> int(31u)) >> 29u)) >> int(3u));
                uint _16742 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 320u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_16737, _16738), 0u)).x);
                uint _16852;
                uint _16853;
                if (4294967295u != _16742)
                {
                    float _16756 = 1.0f / 255.0f;
                    float _16757 = float(_16742);
                    float _16758 = _16757 * _16756;
                    uint _20958;
                    uint _20959;
                    if (255u < _16742)
                    {
                        uint4 _16780 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_126 >> 2u) * 4 + 0))), 5u));
                        uint _16781 = _16780.x;
                        uint _16782 = 4294967040u + _16742;
                        float _16787 = 1.0f / float(_16781);
                        float _16788 = 4294966784.0f * _16787;
                        uint _16792 = WaveReadLaneFirst(uint((_16787 == 0.0f) ? 0.0f : _16788));
                        uint _16804 = uint((uint64_t(_16782) * uint64_t(_16792 + uint((uint64_t(_16792) * uint64_t((-_16781) * _16792)) >> 32ull))) >> 32ull);
                        uint _16807 = _16782 - (_16804 * _16781);
                        bool _16808 = _16781 <= _16807;
                        uint _16810 = _16808 ? (1u + _16804) : _16804;
                        uint _16814 = (_16781 <= (_16808 ? (_16807 - _16781) : _16807)) ? (1u + _16810) : _16810;
                        uint _16836 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 224u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2((((_16601 ^ 4u) + 4u) * (_16782 - (_16814 * _16781))) + (7u & _16685), (_16814 << 3u) + _16724), 0u)).x);
                        float _16841 = float((_16836 >> 2u) & 255u);
                        float _16842 = 0.01587301678955554962158203125f * _16841;
                        float _16844 = (_16841 == 0.0f) ? 0.0f : _16842;
                        float _16848 = _16844 * _16844;
                        _20958 = asuint((_16844 == 0.0f) ? 0.0f : _16848);
                        _20959 = asuint(float((_16836 & 3u) & 255u));
                    }
                    else
                    {
                        _20958 = asuint(((_16757 == 0.0f) || (_16756 == 0.0f)) ? 0.0f : _16758);
                        _20959 = asuint(float(asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 352u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_16737, _16738), 0u)).x)));
                    }
                    _16852 = _20958;
                    _16853 = _20959;
                }
                else
                {
                    _16852 = _15394;
                    _16853 = 0u;
                }
                bool _16856 = 1u != _495;
                float _16861 = 0.5f + float(int(uint(int(_16568)) + _16683));
                float _16862 = 0.5f + float(int(uint(int(_16577)) + _16684));
                float _16863 = _15698 * _16861;
                float _16866 = (_15788 || (_16861 == 0.0f)) ? 0.0f : _16863;
                float _16867 = _15702 * _16862;
                float _16870 = (_15804 || (_16862 == 0.0f)) ? 0.0f : _16867;
                float _16871 = mad(_16866, 2.0f, -1.0f);
                bool _16875 = abs(_16871) < 1.0f;
                bool _16877 = abs(mad(_16870, 2.0f, -1.0f)) < 1.0f;
                uint _16878 = _16856 ? 4294967295u : 0u;
                uint _17110;
                uint _17111;
                uint _17112;
                uint _17113;
                if (_16875 ? (!_16877) : true)
                {
                    _17110 = _16878;
                    _17111 = _15394;
                    _17112 = 1065353216u;
                    _17113 = 0u;
                }
                else
                {
                    float _16893 = _15743 + _15743;
                    float _16894 = _16522 + _16522;
                    float _16895 = 1.0f - mad(_15702, _16862, _16870);
                    float _16896 = _15676 + _15676;
                    float _16897 = 1.0f / _15694;
                    float _16898 = (-0.0f) - _16893;
                    float _16899 = mad(_16898, _15702, 1.0f);
                    float _16900 = mad(_16894, _15698, -1.0f);
                    float _16902 = abs(_16590);
                    float _16903 = _16902 * _16896;
                    float _16907 = ((_16902 == 0.0f) || (_16896 == 0.0f)) ? 0.0f : _16903;
                    float _16908 = asfloat(_16853);
                    float _16910 = _16907 * _16897;
                    float _16914 = ((_16907 == 0.0f) || (_16897 == 0.0f)) ? 0.0f : _16910;
                    uint _16925 = min(asuint(asfloat(_54.Load<uint>((_194 >> 2u) * 4 + 0))), 999999u);
                    uint _16978 = asuint(asfloat(_54.Load<uint>((min((((_119 + 5824u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                    uint4 _16982 = asuint(table_cbv(_16978, 0u));
                    uint4 _16988 = asuint(table_cbv(_16978, 1u));
                    uint4 _16994 = asuint(table_cbv(_16978, 2u));
                    uint4 _17000 = asuint(table_cbv(_16978, 3u));
                    float _17014 = mad(asfloat(_16982.x), _16871, mad(asfloat(_16982.y), _16895, asfloat(_16982.z)));
                    float _17016 = mad(asfloat(_16988.x), _16871, mad(asfloat(_16988.y), _16895, asfloat(_16988.z)));
                    float _17018 = mad(asfloat(_16994.x), _16871, mad(asfloat(_16994.y), _16895, asfloat(_16994.z)));
                    float _17019 = abs(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 256u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).SampleLevel(_75, float2(_16866, _16870), 0.0f).x);
                    float _17020 = _17014 * _17019;
                    bool _17022 = _17019 == 0.0f;
                    float _17025 = _17016 * _17019;
                    float _17029 = _17018 * _17019;
                    float _17033 = (-0.0f) - (((_17014 == 0.0f) || _17022) ? 0.0f : _17020);
                    float _17035 = (-0.0f) - (((_17016 == 0.0f) || _17022) ? 0.0f : _17025);
                    float _17037 = (-0.0f) - (((_17018 == 0.0f) || _17022) ? 0.0f : _17029);
                    float _17040 = asfloat(_17000.x) + mad(mad(asfloat(heap_srv_raw(_16925).Load<uint>(shifted(_16925, (_629 >> 2u) * 4 + 0))), _16900, mad(_16899, asfloat(heap_srv_raw(_16925).Load<uint>(shifted(_16925, (_634 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_16925).Load<uint>(shifted(_16925, (_640 >> 2u) * 4 + 0))))), _16902, _17033);
                    float _17042 = asfloat(_17000.y) + mad(mad(asfloat(heap_srv_raw(_16925).Load<uint>(shifted(_16925, (_646 >> 2u) * 4 + 0))), _16900, mad(_16899, asfloat(heap_srv_raw(_16925).Load<uint>(shifted(_16925, (_652 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_16925).Load<uint>(shifted(_16925, (_658 >> 2u) * 4 + 0))))), _16902, _17035);
                    float _17044 = asfloat(_17000.z) + mad(mad(asfloat(heap_srv_raw(_16925).Load<uint>(shifted(_16925, (_592 >> 2u) * 4 + 0))), _16900, mad(_16899, asfloat(heap_srv_raw(_16925).Load<uint>(shifted(_16925, (_598 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_16925).Load<uint>(shifted(_16925, (_604 >> 2u) * 4 + 0))))), _16902, _17037);
                    float _17045 = _17042 * _15778;
                    bool _17046 = _17042 == 0.0f;
                    float _17050 = _17042 * _17042;
                    float _17054 = mad(_17044, _15802, mad(_17040, _15775, (_17046 || (_15778 == 0.0f)) ? 0.0f : _17045));
                    float _17059 = (-0.0f) - _17054;
                    float _17061 = asfloat((_16875 && (_16877 && (0.0f > _16590))) ? 1086324736u : 1108344832u);
                    float _17062 = _16914 * _17061;
                    bool _17068 = sqrt(mad(_17059, _17054, mad(_17044, _17044, mad(_17040, _17040, _17046 ? 0.0f : _17050)))) < (((_16914 == 0.0f) || (_17061 == 0.0f)) ? 0.0f : _17062);
                    uint _17071 = uint(_16875 && (_16877 && _17068));
                    uint _17075 = (_16875 && (_16877 && ((0.0f == _16908) && _17068))) ? 0u : _17071;
                    bool _17076 = 0u == _17075;
                    bool _17078 = _16875 && (_16877 && _17076);
                    bool _17082 = _16856 ? false : (!_17076);
                    float _17083 = 1.0f + _16908;
                    uint _17085 = _17082 ? asuint(_17083) : _17071;
                    float _17087 = asfloat(_16852);
                    float _17088 = asfloat(_15394) - _17087;
                    uint _17093 = 1077936128u | _17085;
                    uint _17099 = _17082 ? asuint(((_17093 & 2147483647u) == 0u) ? asfloat(_17093) : min(3.0f, asfloat(_17085))) : (_17078 ? 1065353216u : _16853);
                    float _17101 = 1.0f / asfloat(_17099);
                    _17110 = _17082 ? 0u : _16878;
                    _17111 = _17082 ? asuint(mad(asfloat(_17082 ? asuint(_17101) : _17071), asfloat(_17082 ? asuint(_17088) : _16878), _17087)) : (_17078 ? _15394 : _16852);
                    _17112 = _17099;
                    _17113 = _17075;
                }
                _17118 = _17111;
                _17119 = _17112;
                _17120 = uint((0u == _17113) && (4294967295u == _17110));
            }
            bool _17123 = 0u != _17120;
            float _17124 = abs(_16590);
            float _17125 = 1.0f / _17124;
            uint _17230;
            uint _17231;
            if (0u != (_17123 ? ((_17123 && (0.0199999995529651641845703125f <= abs(asfloat(_17123 ? asuint(mad(_16381, asfloat(_17123 ? asuint(_17125) : 0u), 1.0f)) : 0u)))) ? _17120 : 0u) : 0u))
            {
                float _17139 = 1.0f / _16380;
                float _17140 = asfloat(_15594);
                float _17141 = 0.25f * _17140;
                bool _17142 = _17140 == 0.0f;
                float _17146 = 1.0f / abs(asfloat(_15607));
                float _17147 = asfloat(_15394);
                float _17151 = 1.0f / abs(asfloat(_15609));
                float _17152 = (-0.0f) - _17124;
                float _17154 = asfloat(_15606);
                float _17158 = 1.0f / abs(asfloat(_15608));
                bool _17161 = 0.02500000037252902984619140625f > abs(mad(_17152, _17139, 1.0f));
                float _17162 = asfloat(_15605);
                bool _17167 = 0.02500000037252902984619140625f > abs(mad(_17152, _17146, 1.0f));
                bool _17170 = 0.02500000037252902984619140625f > abs(mad(_17152, _17151, 1.0f));
                bool _17174 = 0.02500000037252902984619140625f > abs(mad(_17152, _17158, 1.0f));
                uint _17226;
                uint _17227;
                if (_17161 ? false : (_17167 ? false : (_17170 ? false : (!_17174))))
                {
                    _17226 = 0u;
                    _17227 = asuint(mad(0.25f, _17162, mad(0.25f, _17154, mad(0.25f, _17147, _17142 ? 0.0f : _17141))));
                }
                else
                {
                    float _17181 = asfloat(_17161 ? 1065353216u : 0u);
                    float _17182 = asfloat(_17167 ? 1065353216u : 0u);
                    float _17183 = _17181 + _17182;
                    float _17184 = asfloat(_17174 ? 1065353216u : 0u);
                    float _17185 = asfloat(_17170 ? 1065353216u : 0u);
                    float _17186 = _17184 + _17185;
                    float _17187 = _17183 + _17186;
                    float _17188 = 1.0f / _17187;
                    float _17189 = _17188 * _17182;
                    bool _17190 = _17188 == 0.0f;
                    float _17193 = (_17190 || (_17182 == 0.0f)) ? 0.0f : _17189;
                    float _17194 = _17188 * _17181;
                    float _17197 = (_17190 || (_17181 == 0.0f)) ? 0.0f : _17194;
                    float _17198 = _17188 * _17185;
                    float _17201 = (_17190 || (_17185 == 0.0f)) ? 0.0f : _17198;
                    float _17202 = _17188 * _17184;
                    float _17205 = (_17190 || (_17184 == 0.0f)) ? 0.0f : _17202;
                    float _17206 = _17140 * _17193;
                    bool _17207 = _17193 == 0.0f;
                    float _17210 = asfloat(_15596);
                    float _17211 = _17210 * _17193;
                    _17226 = asuint(mad(asfloat(_15600), _17205, mad(asfloat(_15604), _17201, mad(asfloat(_15585), _17197, ((_17210 == 0.0f) || _17207) ? 0.0f : _17211))));
                    _17227 = asuint(mad(_17162, _17205, mad(_17154, _17201, mad(_17147, _17197, (_17142 || _17207) ? 0.0f : _17206))));
                }
                _17230 = uint(asfloat(_17226));
                _17231 = _17227;
            }
            else
            {
                _17230 = uint(asfloat(_17119));
                _17231 = _17118;
            }
            uint _17240 = 1u + _479;
            uint _17251 = _17240 + _394;
            uint _17252 = 63u & _17240;
            float _17255 = asfloat((6.103515625e-05f <= asfloat(_17231)) ? _17231 : 0u);
            float _17256 = _17255 + _16517;
            float _17259 = 0.5f + float(_17251);
            float4 _17260 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15617 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_15627, _17251), 0u));
            uint _17286 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_335 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_15627, _17251), 0u)).y);
            float _17291 = _17260.x + _15741;
            float _17292 = _15757 - heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15537 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_15627, _17251), 0u)).x;
            float _17296 = _15698 * _17291;
            float _17300 = 1.0f / _17292;
            float _17302 = _17260.y + _17259;
            float _17304 = mad(_15690, (_15788 || (_17291 == 0.0f)) ? 0.0f : _17296, -0.5f);
            float _17306 = _15781 + heap_tex2darray(min(asuint(asfloat(_54.Load<uint>((_364 >> 2u) * 4 + 0))), 999999u)).Load(int4(uint3(_15659, _17252, 0u), 0u)).x;
            float _17307 = _15702 * _17302;
            uint _17311 = uint(_17304);
            float _17313 = _15680 * _17300;
            float _17316 = (_15813 || (_17300 == 0.0f)) ? 0.0f : _17313;
            float _17317 = mad(_15694, (_15804 || (_17302 == 0.0f)) ? 0.0f : _17307, -0.5f);
            float _17318 = frac(_17306);
            float _17320 = (_17318 >= 1.0f) ? 0.999999940395355224609375f : _17318;
            float _17325 = (-0.0f) - _17316;
            float _17326 = ((1u == (3u & _17286)) || ((2u == (7u & _17286)) || (1u == (1u & (_17286 >> 6u))))) ? _17325 : _17316;
            uint _17327 = uint(_17317);
            uint _17854;
            uint _17855;
            uint _17856;
            if ((_15762 > _17311) || (_15767 < _17311))
            {
                _17854 = _15394;
                _17855 = 1065353216u;
                _17856 = 0u;
            }
            else
            {
                uint _17329 = _142 + 1u;
                float _17334 = frac(_17304);
                float _17336 = (_17334 >= 1.0f) ? 0.999999940395355224609375f : _17334;
                uint _17337 = (_141 << 2u) & 4u;
                float _17338 = frac(_17317);
                float _17340 = (_17338 >= 1.0f) ? 0.999999940395355224609375f : _17338;
                float _17341 = 1.0f / float(_17329 & 255u);
                float _17343 = 1.0f - _17336;
                float _17346 = 1.0f - _17340;
                float _17347 = mad(_17343, _17340, _17346);
                float _17348 = 4294966784.0f * _17341;
                float _17351 = mad(_17340, _17336, _17347);
                uint _17353 = WaveReadLaneFirst(uint((_17341 == 0.0f) ? 0.0f : _17348));
                uint _17365 = uint((uint64_t(_17311) * uint64_t(_17353 + uint((uint64_t(_17353) * uint64_t((~_142) * _17353)) >> 32ull))) >> 32ull);
                uint _17367 = _17311 - (_17365 * _17329);
                bool _17369 = _17329 <= _17367;
                uint _17372 = _17369 ? (1u + _17365) : _17365;
                uint _17377 = _15749 + _17311;
                uint _17382 = _15756 + _17327;
                bool _17389 = (0.0f < _17351) || (0.0f > _17351);
                float _17390 = _17346 * _17343;
                uint _17396 = _17389 ? asuint(((_17346 == 0.0f) || (_17343 == 0.0f)) ? 0.0f : _17390) : asuint(_17343);
                float _17397 = _17351 * _17320;
                uint _17404 = _17389 ? 0u : 4294967295u;
                float _17405 = asfloat(_17389 ? asuint(((_17351 == 0.0f) || (_17320 == 0.0f)) ? 0.0f : _17397) : _15394);
                bool _17407 = _17405 > asfloat(_17396);
                bool _17409 = _17389 && _17407;
                uint _17418 = _17409 ? ((_17389 && (_17407 && (_17405 > _17346))) ? (_17409 ? ((_17389 && (_17407 && (_17405 > _17347))) ? 3u : 2u) : _17404) : 1u) : _17404;
                uint _17419 = 1u & _17418;
                uint _17420 = _17419 + ((_17337 ^ 7u) & ((_17329 <= (_17369 ? (_17367 - _17329) : _17367)) ? (1u + _17372) : _17372));
                uint _17421 = _17418 >> 1u;
                uint _17424 = _17421 + (7u & _17327);
                bool _17427 = int(7u) < int(_17424);
                uint _17433 = _17427 ? (_17424 + (_17427 ? ((_17427 ? uint(int(_17424) >> int(31u)) : _17420) >> 29u) : _17420)) : _17420;
                uint _17435 = _17427 ? (4294967288u & _17433) : _17396;
                uint _17439 = _17427 ? (_17424 - _17435) : _17424;
                uint _17459;
                uint _17460;
                if (_17427)
                {
                    _17459 = _17439;
                    _17460 = _17427 ? uint(int(_17433) >> int(3u)) : _15401;
                }
                else
                {
                    bool _17440 = int(0u) > int(_17439);
                    uint _17442 = _17440 ? (1u + _17439) : _17439;
                    uint _17448 = _17440 ? (_17442 + (_17440 ? ((_17440 ? uint(int(_17442) >> int(31u)) : _17433) >> 29u) : _17433)) : _17433;
                    _17459 = _17440 ? (7u + (_17440 ? (_17442 - (_17440 ? (4294967288u & _17448) : _17435)) : _17439)) : _17439;
                    _17460 = _17440 ? (4294967295u + (_17440 ? uint(int(_17448) >> int(3u)) : _17433)) : 0u;
                }
                uint _17473 = _17460 + uint(int(_17382 + (uint(int(_17382) >> int(31u)) >> 29u)) >> int(3u));
                uint _17474 = ((7u < _17420) ? (_17420 >> 3u) : 0u) + uint(int(_17377 + (uint(int(_17377) >> int(31u)) >> 29u)) >> int(3u));
                uint _17478 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 320u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_17474, _17473), 0u)).x);
                uint _17588;
                uint _17589;
                if (4294967295u != _17478)
                {
                    float _17492 = 1.0f / 255.0f;
                    float _17493 = float(_17478);
                    float _17494 = _17493 * _17492;
                    uint _20956;
                    uint _20957;
                    if (255u < _17478)
                    {
                        uint4 _17516 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_126 >> 2u) * 4 + 0))), 5u));
                        uint _17517 = _17516.x;
                        uint _17518 = 4294967040u + _17478;
                        float _17523 = 1.0f / float(_17517);
                        float _17524 = 4294966784.0f * _17523;
                        uint _17528 = WaveReadLaneFirst(uint((_17523 == 0.0f) ? 0.0f : _17524));
                        uint _17540 = uint((uint64_t(_17518) * uint64_t(_17528 + uint((uint64_t(_17528) * uint64_t((-_17517) * _17528)) >> 32ull))) >> 32ull);
                        uint _17543 = _17518 - (_17540 * _17517);
                        bool _17544 = _17517 <= _17543;
                        uint _17546 = _17544 ? (1u + _17540) : _17540;
                        uint _17550 = (_17517 <= (_17544 ? (_17543 - _17517) : _17543)) ? (1u + _17546) : _17546;
                        uint _17572 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 224u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2((((_17337 ^ 4u) + 4u) * (_17518 - (_17550 * _17517))) + (7u & _17420), (_17550 << 3u) + _17459), 0u)).x);
                        float _17577 = float((_17572 >> 2u) & 255u);
                        float _17578 = 0.01587301678955554962158203125f * _17577;
                        float _17580 = (_17577 == 0.0f) ? 0.0f : _17578;
                        float _17584 = _17580 * _17580;
                        _20956 = asuint(float((_17572 & 3u) & 255u));
                        _20957 = asuint((_17580 == 0.0f) ? 0.0f : _17584);
                    }
                    else
                    {
                        _20956 = asuint(float(asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 352u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_17474, _17473), 0u)).x)));
                        _20957 = asuint(((_17493 == 0.0f) || (_17492 == 0.0f)) ? 0.0f : _17494);
                    }
                    _17588 = _20956;
                    _17589 = _20957;
                }
                else
                {
                    _17588 = 0u;
                    _17589 = _15394;
                }
                bool _17592 = 2u != _495;
                float _17597 = 0.5f + float(int(uint(int(_17304)) + _17419));
                float _17598 = 0.5f + float(int(uint(int(_17317)) + _17421));
                float _17599 = _15698 * _17597;
                float _17602 = (_15788 || (_17597 == 0.0f)) ? 0.0f : _17599;
                float _17603 = _15702 * _17598;
                float _17606 = (_15804 || (_17598 == 0.0f)) ? 0.0f : _17603;
                float _17607 = mad(_17602, 2.0f, -1.0f);
                bool _17611 = abs(_17607) < 1.0f;
                bool _17613 = abs(mad(_17606, 2.0f, -1.0f)) < 1.0f;
                uint _17614 = _17592 ? 4294967295u : 0u;
                uint _17846;
                uint _17847;
                uint _17848;
                uint _17849;
                if (_17611 ? (!_17613) : true)
                {
                    _17846 = _15394;
                    _17847 = _17614;
                    _17848 = 1065353216u;
                    _17849 = 0u;
                }
                else
                {
                    float _17629 = _17259 + _17259;
                    float _17630 = _15741 + _15741;
                    float _17631 = _15676 + _15676;
                    float _17632 = 1.0f / _15694;
                    float _17634 = (-0.0f) - _17629;
                    float _17635 = mad(_17634, _15702, 1.0f);
                    float _17636 = mad(_17630, _15698, -1.0f);
                    float _17637 = abs(_17326);
                    float _17638 = _17637 * _17631;
                    float _17642 = ((_17637 == 0.0f) || (_17631 == 0.0f)) ? 0.0f : _17638;
                    float _17643 = asfloat(_17588);
                    float _17645 = _17642 * _17632;
                    float _17649 = ((_17642 == 0.0f) || (_17632 == 0.0f)) ? 0.0f : _17645;
                    uint _17660 = min(asuint(asfloat(_54.Load<uint>((_194 >> 2u) * 4 + 0))), 999999u);
                    uint _17713 = asuint(asfloat(_54.Load<uint>((min((((_119 + 5824u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                    uint4 _17717 = asuint(table_cbv(_17713, 0u));
                    uint4 _17723 = asuint(table_cbv(_17713, 1u));
                    uint4 _17729 = asuint(table_cbv(_17713, 2u));
                    uint4 _17735 = asuint(table_cbv(_17713, 3u));
                    float _17739 = 1.0f - mad(_15702, _17598, _17606);
                    float _17750 = mad(asfloat(_17717.x), _17607, mad(asfloat(_17717.y), _17739, asfloat(_17717.z)));
                    float _17752 = mad(asfloat(_17723.x), _17607, mad(asfloat(_17723.y), _17739, asfloat(_17723.z)));
                    float _17754 = mad(asfloat(_17729.x), _17607, mad(asfloat(_17729.y), _17739, asfloat(_17729.z)));
                    float _17755 = abs(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 256u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).SampleLevel(_75, float2(_17602, _17606), 0.0f).x);
                    float _17756 = _17750 * _17755;
                    bool _17758 = _17755 == 0.0f;
                    float _17761 = _17752 * _17755;
                    float _17765 = _17754 * _17755;
                    float _17769 = (-0.0f) - (((_17750 == 0.0f) || _17758) ? 0.0f : _17756);
                    float _17771 = (-0.0f) - (((_17752 == 0.0f) || _17758) ? 0.0f : _17761);
                    float _17773 = (-0.0f) - (((_17754 == 0.0f) || _17758) ? 0.0f : _17765);
                    float _17776 = asfloat(_17735.x) + mad(mad(asfloat(heap_srv_raw(_17660).Load<uint>(shifted(_17660, (_629 >> 2u) * 4 + 0))), _17636, mad(_17635, asfloat(heap_srv_raw(_17660).Load<uint>(shifted(_17660, (_634 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_17660).Load<uint>(shifted(_17660, (_640 >> 2u) * 4 + 0))))), _17637, _17769);
                    float _17778 = asfloat(_17735.y) + mad(mad(asfloat(heap_srv_raw(_17660).Load<uint>(shifted(_17660, (_646 >> 2u) * 4 + 0))), _17636, mad(_17635, asfloat(heap_srv_raw(_17660).Load<uint>(shifted(_17660, (_652 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_17660).Load<uint>(shifted(_17660, (_658 >> 2u) * 4 + 0))))), _17637, _17771);
                    float _17780 = asfloat(_17735.z) + mad(mad(asfloat(heap_srv_raw(_17660).Load<uint>(shifted(_17660, (_592 >> 2u) * 4 + 0))), _17636, mad(_17635, asfloat(heap_srv_raw(_17660).Load<uint>(shifted(_17660, (_598 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_17660).Load<uint>(shifted(_17660, (_604 >> 2u) * 4 + 0))))), _17637, _17773);
                    float _17781 = _17778 * _15778;
                    bool _17782 = _17778 == 0.0f;
                    float _17786 = _17778 * _17778;
                    float _17790 = mad(_17780, _15802, mad(_17776, _15775, (_17782 || (_15778 == 0.0f)) ? 0.0f : _17781));
                    float _17795 = (-0.0f) - _17790;
                    float _17797 = asfloat((_17611 && (_17613 && (0.0f > _17326))) ? 1086324736u : 1108344832u);
                    float _17798 = _17649 * _17797;
                    bool _17804 = sqrt(mad(_17795, _17790, mad(_17780, _17780, mad(_17776, _17776, _17782 ? 0.0f : _17786)))) < (((_17649 == 0.0f) || (_17797 == 0.0f)) ? 0.0f : _17798);
                    uint _17807 = uint(_17611 && (_17613 && _17804));
                    uint _17811 = (_17611 && (_17613 && ((0.0f == _17643) && _17804))) ? 0u : _17807;
                    bool _17812 = 0u == _17811;
                    bool _17814 = _17611 && (_17613 && _17812);
                    bool _17818 = _17592 ? false : (!_17812);
                    float _17819 = 1.0f + _17643;
                    uint _17821 = _17818 ? asuint(_17819) : _17807;
                    float _17823 = asfloat(_17589);
                    float _17824 = asfloat(_15394) - _17823;
                    uint _17829 = 1077936128u | _17821;
                    uint _17835 = _17818 ? asuint(((_17829 & 2147483647u) == 0u) ? asfloat(_17829) : min(3.0f, asfloat(_17821))) : (_17814 ? 1065353216u : _17588);
                    float _17837 = 1.0f / asfloat(_17835);
                    _17846 = _17818 ? asuint(mad(asfloat(_17818 ? asuint(_17837) : _17807), asfloat(_17818 ? asuint(_17824) : _17614), _17823)) : (_17814 ? _15394 : _17589);
                    _17847 = _17818 ? 0u : _17614;
                    _17848 = _17835;
                    _17849 = _17811;
                }
                _17854 = _17846;
                _17855 = _17848;
                _17856 = uint((0u == _17849) && (4294967295u == _17847));
            }
            bool _17859 = 0u != _17856;
            float _17860 = abs(_17326);
            float _17861 = 1.0f / _17860;
            uint _17966;
            uint _17967;
            if (0u != (_17859 ? ((_17859 && (0.0199999995529651641845703125f <= abs(asfloat(_17859 ? asuint(mad(_16381, asfloat(_17859 ? asuint(_17861) : 0u), 1.0f)) : 0u)))) ? _17856 : 0u) : 0u))
            {
                float _17875 = 1.0f / _16380;
                float _17876 = asfloat(_15594);
                float _17877 = 0.25f * _17876;
                bool _17878 = _17876 == 0.0f;
                float _17882 = 1.0f / abs(asfloat(_15607));
                float _17883 = asfloat(_15394);
                float _17887 = 1.0f / abs(asfloat(_15609));
                float _17888 = (-0.0f) - _17860;
                float _17890 = asfloat(_15606);
                float _17894 = 1.0f / abs(asfloat(_15608));
                bool _17897 = 0.02500000037252902984619140625f > abs(mad(_17888, _17875, 1.0f));
                float _17898 = asfloat(_15605);
                bool _17903 = 0.02500000037252902984619140625f > abs(mad(_17888, _17882, 1.0f));
                bool _17907 = 0.02500000037252902984619140625f > abs(mad(_17888, _17887, 1.0f));
                bool _17910 = 0.02500000037252902984619140625f > abs(mad(_17888, _17894, 1.0f));
                uint _17962;
                uint _17963;
                if (_17897 ? false : (_17903 ? false : (_17907 ? false : (!_17910))))
                {
                    _17962 = 0u;
                    _17963 = asuint(mad(0.25f, _17898, mad(0.25f, _17890, mad(0.25f, _17883, _17878 ? 0.0f : _17877))));
                }
                else
                {
                    float _17917 = asfloat(_17897 ? 1065353216u : 0u);
                    float _17918 = asfloat(_17903 ? 1065353216u : 0u);
                    float _17919 = _17917 + _17918;
                    float _17920 = asfloat(_17910 ? 1065353216u : 0u);
                    float _17921 = asfloat(_17907 ? 1065353216u : 0u);
                    float _17922 = _17920 + _17921;
                    float _17923 = _17919 + _17922;
                    float _17924 = 1.0f / _17923;
                    float _17925 = _17924 * _17918;
                    bool _17926 = _17924 == 0.0f;
                    float _17929 = (_17926 || (_17918 == 0.0f)) ? 0.0f : _17925;
                    float _17930 = _17924 * _17917;
                    float _17933 = (_17926 || (_17917 == 0.0f)) ? 0.0f : _17930;
                    float _17934 = _17924 * _17921;
                    float _17937 = (_17926 || (_17921 == 0.0f)) ? 0.0f : _17934;
                    float _17938 = _17924 * _17920;
                    float _17941 = (_17926 || (_17920 == 0.0f)) ? 0.0f : _17938;
                    float _17942 = _17876 * _17929;
                    bool _17943 = _17929 == 0.0f;
                    float _17946 = asfloat(_15596);
                    float _17947 = _17946 * _17929;
                    _17962 = asuint(mad(asfloat(_15600), _17941, mad(asfloat(_15604), _17937, mad(asfloat(_15585), _17933, ((_17946 == 0.0f) || _17943) ? 0.0f : _17947))));
                    _17963 = asuint(mad(_17898, _17941, mad(_17890, _17937, mad(_17883, _17933, (_17878 || _17943) ? 0.0f : _17942))));
                }
                _17966 = _17963;
                _17967 = uint(asfloat(_17962));
            }
            else
            {
                _17966 = _17854;
                _17967 = uint(asfloat(_17855));
            }
            float _17987 = asfloat((6.103515625e-05f <= asfloat(_17966)) ? _17966 : 0u);
            float _17988 = _17256 + _17987;
            float4 _17991 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15617 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_16513, _17251), 0u));
            uint _18017 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_335 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_16513, _17251), 0u)).y);
            float _18021 = _17991.x + _16522;
            float _18022 = _15757 - heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15537 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_16513, _17251), 0u)).x;
            float _18026 = _15698 * _18021;
            float _18030 = 1.0f / _18022;
            float _18032 = _17991.y + _17259;
            float _18034 = mad(_15690, (_15788 || (_18021 == 0.0f)) ? 0.0f : _18026, -0.5f);
            float _18037 = _15702 * _18032;
            uint _18041 = uint(_18034);
            float _18043 = _15781 + heap_tex2darray(min(asuint(asfloat(_54.Load<uint>((_364 >> 2u) * 4 + 0))), 999999u)).Load(int4(uint3(_16514, _17252, 0u), 0u)).x;
            float _18044 = _15680 * _18030;
            float _18047 = (_15813 || (_18030 == 0.0f)) ? 0.0f : _18044;
            float _18048 = mad(_15694, (_15804 || (_18032 == 0.0f)) ? 0.0f : _18037, -0.5f);
            float _18053 = (-0.0f) - _18047;
            float _18054 = ((1u == (3u & _18017)) || ((2u == (7u & _18017)) || (1u == (1u & (_18017 >> 6u))))) ? _18053 : _18047;
            float _18055 = frac(_18043);
            float _18057 = (_18055 >= 1.0f) ? 0.999999940395355224609375f : _18055;
            uint _18058 = uint(_18048);
            uint _18588;
            uint _18589;
            uint _18590;
            uint _18591;
            if ((_15762 > _18041) || (_15767 < _18041))
            {
                _18588 = _16523;
                _18589 = 0u;
                _18590 = 1065353216u;
                _18591 = _15394;
            }
            else
            {
                uint _18061 = _142 + 1u;
                uint _18065 = (_141 << 2u) & 4u;
                float _18066 = frac(_18034);
                float _18068 = (_18066 >= 1.0f) ? 0.999999940395355224609375f : _18066;
                float _18070 = frac(_18048);
                float _18072 = (_18070 >= 1.0f) ? 0.999999940395355224609375f : _18070;
                float _18073 = 1.0f / float(_18061 & 255u);
                float _18074 = 1.0f - _18068;
                float _18076 = 1.0f - _18072;
                float _18077 = mad(_18074, _18072, _18076);
                float _18078 = 4294966784.0f * _18073;
                float _18081 = mad(_18072, _18068, _18077);
                uint _18084 = WaveReadLaneFirst(uint((_18073 == 0.0f) ? 0.0f : _18078));
                uint _18096 = uint((uint64_t(_18041) * uint64_t(_18084 + uint((uint64_t(_18084) * uint64_t((~_142) * _18084)) >> 32ull))) >> 32ull);
                uint _18098 = _18041 - (_18096 * _18061);
                bool _18100 = _18061 <= _18098;
                uint _18103 = _18100 ? (1u + _18096) : _18096;
                uint _18108 = _15749 + _18041;
                uint _18113 = _15756 + _18058;
                bool _18121 = (0.0f < _18081) || (0.0f > _18081);
                float _18122 = _18076 * _18074;
                uint _18128 = _18121 ? asuint(((_18076 == 0.0f) || (_18074 == 0.0f)) ? 0.0f : _18122) : asuint(_18074);
                float _18129 = _18081 * _18057;
                uint _18135 = _18121 ? asuint(((_18081 == 0.0f) || (_18057 == 0.0f)) ? 0.0f : _18129) : asuint(_18081);
                uint _18136 = _18121 ? 0u : 4294967295u;
                float _18137 = asfloat(_18135);
                bool _18139 = _18137 > asfloat(_18128);
                bool _18141 = _18121 && _18139;
                uint _18150 = _18141 ? ((_18121 && (_18139 && (_18137 > _18076))) ? (_18141 ? ((_18121 && (_18139 && (_18137 > _18077))) ? 3u : 2u) : _18136) : 1u) : _18136;
                uint _18151 = 1u & _18150;
                uint _18152 = _18150 >> 1u;
                uint _18153 = _18151 + ((_18065 ^ 7u) & ((_18061 <= (_18100 ? (_18098 - _18061) : _18098)) ? (1u + _18103) : _18103));
                uint _18154 = _18152 + (7u & _18058);
                bool _18159 = int(7u) < int(_18154);
                uint _18165 = _18159 ? (_18154 + (_18159 ? ((_18159 ? uint(int(_18154) >> int(31u)) : _18153) >> 29u) : _18153)) : _18153;
                uint _18167 = _18159 ? (4294967288u & _18165) : _18128;
                uint _18171 = _18159 ? (_18154 - _18167) : _18154;
                uint _18191;
                uint _18192;
                if (_18159)
                {
                    _18191 = _18171;
                    _18192 = _18159 ? uint(int(_18165) >> int(3u)) : _18135;
                }
                else
                {
                    bool _18172 = int(0u) > int(_18171);
                    uint _18174 = _18172 ? (1u + _18171) : _18171;
                    uint _18180 = _18172 ? (_18174 + (_18172 ? ((_18172 ? uint(int(_18174) >> int(31u)) : _18165) >> 29u) : _18165)) : _18165;
                    _18191 = _18172 ? (7u + (_18172 ? (_18174 - (_18172 ? (4294967288u & _18180) : _18167)) : _18171)) : _18171;
                    _18192 = _18172 ? (4294967295u + (_18172 ? uint(int(_18180) >> int(3u)) : _18165)) : 0u;
                }
                uint _18205 = _18192 + uint(int(_18113 + (uint(int(_18113) >> int(31u)) >> 29u)) >> int(3u));
                uint _18206 = ((7u < _18153) ? (_18153 >> 3u) : 0u) + uint(int(_18108 + (uint(int(_18108) >> int(31u)) >> 29u)) >> int(3u));
                uint _18210 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 320u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_18206, _18205), 0u)).x);
                uint _18320;
                uint _18321;
                if (4294967295u != _18210)
                {
                    float _18224 = 1.0f / 255.0f;
                    float _18225 = float(_18210);
                    float _18226 = _18225 * _18224;
                    uint _20954;
                    uint _20955;
                    if (255u < _18210)
                    {
                        uint4 _18248 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_126 >> 2u) * 4 + 0))), 5u));
                        uint _18249 = _18248.x;
                        uint _18250 = 4294967040u + _18210;
                        float _18255 = 1.0f / float(_18249);
                        float _18256 = 4294966784.0f * _18255;
                        uint _18260 = WaveReadLaneFirst(uint((_18255 == 0.0f) ? 0.0f : _18256));
                        uint _18272 = uint((uint64_t(_18250) * uint64_t(_18260 + uint((uint64_t(_18260) * uint64_t((-_18249) * _18260)) >> 32ull))) >> 32ull);
                        uint _18275 = _18250 - (_18272 * _18249);
                        bool _18276 = _18249 <= _18275;
                        uint _18278 = _18276 ? (1u + _18272) : _18272;
                        uint _18282 = (_18249 <= (_18276 ? (_18275 - _18249) : _18275)) ? (1u + _18278) : _18278;
                        uint _18304 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 224u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2((((_18065 ^ 4u) + 4u) * (_18250 - (_18282 * _18249))) + (7u & _18153), (_18282 << 3u) + _18191), 0u)).x);
                        float _18309 = float((_18304 >> 2u) & 255u);
                        float _18310 = 0.01587301678955554962158203125f * _18309;
                        float _18312 = (_18309 == 0.0f) ? 0.0f : _18310;
                        float _18316 = _18312 * _18312;
                        _20954 = asuint(float((_18304 & 3u) & 255u));
                        _20955 = asuint((_18312 == 0.0f) ? 0.0f : _18316);
                    }
                    else
                    {
                        _20954 = asuint(float(asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 352u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_18206, _18205), 0u)).x)));
                        _20955 = asuint(((_18225 == 0.0f) || (_18224 == 0.0f)) ? 0.0f : _18226);
                    }
                    _18320 = _20954;
                    _18321 = _20955;
                }
                else
                {
                    _18320 = 0u;
                    _18321 = _15394;
                }
                bool _18324 = 3u != _495;
                uint _18327 = _18324 ? 4294967295u : 0u;
                float _18330 = 0.5f + float(int(uint(int(_18034)) + _18151));
                float _18331 = 0.5f + float(int(uint(int(_18048)) + _18152));
                float _18332 = _15698 * _18330;
                float _18335 = (_15788 || (_18330 == 0.0f)) ? 0.0f : _18332;
                float _18336 = _15702 * _18331;
                float _18339 = (_15804 || (_18331 == 0.0f)) ? 0.0f : _18336;
                float _18340 = mad(_18335, 2.0f, -1.0f);
                bool _18344 = abs(_18340) < 1.0f;
                bool _18346 = abs(mad(_18339, 2.0f, -1.0f)) < 1.0f;
                uint _18579;
                uint _18580;
                uint _18581;
                uint _18582;
                uint _18583;
                if (_18344 ? (!_18346) : true)
                {
                    _18579 = _18327;
                    _18580 = _16523;
                    _18581 = 1065353216u;
                    _18582 = 0u;
                    _18583 = _15394;
                }
                else
                {
                    float _18361 = _15676 + _15676;
                    float _18362 = _17259 + _17259;
                    float _18363 = 1.0f / _15694;
                    float _18364 = _16522 + _16522;
                    float _18366 = abs(_18054);
                    float _18367 = _18366 * _18361;
                    float _18371 = ((_18366 == 0.0f) || (_18361 == 0.0f)) ? 0.0f : _18367;
                    float _18372 = (-0.0f) - _18362;
                    float _18373 = mad(_18372, _15702, 1.0f);
                    float _18374 = asfloat(_18320);
                    float _18376 = mad(_18364, _15698, -1.0f);
                    float _18377 = _18371 * _18363;
                    float _18381 = ((_18371 == 0.0f) || (_18363 == 0.0f)) ? 0.0f : _18377;
                    uint _18392 = min(asuint(asfloat(_54.Load<uint>((_194 >> 2u) * 4 + 0))), 999999u);
                    uint _18445 = asuint(asfloat(_54.Load<uint>((min((((_119 + 5824u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                    uint4 _18449 = asuint(table_cbv(_18445, 0u));
                    uint4 _18455 = asuint(table_cbv(_18445, 1u));
                    uint4 _18461 = asuint(table_cbv(_18445, 2u));
                    uint4 _18467 = asuint(table_cbv(_18445, 3u));
                    float _18471 = 1.0f - mad(_15702, _18331, _18339);
                    float _18482 = mad(asfloat(_18449.x), _18340, mad(asfloat(_18449.y), _18471, asfloat(_18449.z)));
                    float _18484 = mad(asfloat(_18455.x), _18340, mad(asfloat(_18455.y), _18471, asfloat(_18455.z)));
                    float _18486 = mad(asfloat(_18461.x), _18340, mad(asfloat(_18461.y), _18471, asfloat(_18461.z)));
                    float _18487 = abs(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 256u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).SampleLevel(_75, float2(_18335, _18339), 0.0f).x);
                    float _18488 = _18482 * _18487;
                    bool _18490 = _18487 == 0.0f;
                    float _18493 = _18484 * _18487;
                    float _18497 = _18486 * _18487;
                    float _18501 = (-0.0f) - (((_18482 == 0.0f) || _18490) ? 0.0f : _18488);
                    float _18503 = (-0.0f) - (((_18484 == 0.0f) || _18490) ? 0.0f : _18493);
                    float _18505 = (-0.0f) - (((_18486 == 0.0f) || _18490) ? 0.0f : _18497);
                    float _18508 = asfloat(_18467.x) + mad(mad(asfloat(heap_srv_raw(_18392).Load<uint>(shifted(_18392, (_629 >> 2u) * 4 + 0))), _18376, mad(_18373, asfloat(heap_srv_raw(_18392).Load<uint>(shifted(_18392, (_634 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_18392).Load<uint>(shifted(_18392, (_640 >> 2u) * 4 + 0))))), _18366, _18501);
                    float _18510 = asfloat(_18467.y) + mad(mad(asfloat(heap_srv_raw(_18392).Load<uint>(shifted(_18392, (_646 >> 2u) * 4 + 0))), _18376, mad(_18373, asfloat(heap_srv_raw(_18392).Load<uint>(shifted(_18392, (_652 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_18392).Load<uint>(shifted(_18392, (_658 >> 2u) * 4 + 0))))), _18366, _18503);
                    float _18512 = asfloat(_18467.z) + mad(mad(asfloat(heap_srv_raw(_18392).Load<uint>(shifted(_18392, (_592 >> 2u) * 4 + 0))), _18376, mad(_18373, asfloat(heap_srv_raw(_18392).Load<uint>(shifted(_18392, (_598 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_18392).Load<uint>(shifted(_18392, (_604 >> 2u) * 4 + 0))))), _18366, _18505);
                    float _18513 = _18510 * _15778;
                    bool _18514 = _18510 == 0.0f;
                    float _18519 = _18510 * _18510;
                    float _18521 = mad(_18512, _15802, mad(_18508, _15775, (_18514 || (_15778 == 0.0f)) ? 0.0f : _18513));
                    float _18527 = (-0.0f) - _18521;
                    float _18529 = asfloat((_18344 && (_18346 && (0.0f > _18054))) ? 1086324736u : 1108344832u);
                    float _18530 = _18381 * _18529;
                    float _18534 = ((_18381 == 0.0f) || (_18529 == 0.0f)) ? 0.0f : _18530;
                    bool _18537 = sqrt(mad(_18527, _18521, mad(_18512, _18512, mad(_18508, _18508, _18514 ? 0.0f : _18519)))) < _18534;
                    uint _18540 = uint(_18344 && (_18346 && _18537));
                    uint _18544 = (_18344 && (_18346 && ((0.0f == _18374) && _18537))) ? 0u : _18540;
                    bool _18545 = 0u == _18544;
                    bool _18547 = _18344 && (_18346 && _18545);
                    bool _18551 = _18324 ? false : (!_18545);
                    float _18552 = 1.0f + _18374;
                    uint _18554 = _18551 ? asuint(_18552) : _18327;
                    float _18556 = asfloat(_18321);
                    float _18557 = asfloat(_15394) - _18556;
                    uint _18562 = 1077936128u | _18554;
                    uint _18568 = _18551 ? asuint(((_18562 & 2147483647u) == 0u) ? asfloat(_18562) : min(3.0f, asfloat(_18554))) : (_18547 ? 1065353216u : _18320);
                    float _18570 = 1.0f / asfloat(_18568);
                    _18579 = _18551 ? 0u : _18327;
                    _18580 = asuint(_18534);
                    _18581 = _18568;
                    _18582 = _18544;
                    _18583 = _18551 ? asuint(mad(asfloat(_18551 ? asuint(_18570) : _18327), asfloat(_18551 ? asuint(_18557) : _18540), _18556)) : (_18547 ? _15394 : _18321);
                }
                _18588 = _18580;
                _18589 = ((0u == _18582) && (4294967295u == _18579)) ? 4294967295u : 0u;
                _18590 = _18581;
                _18591 = _18583;
            }
            bool _18592 = 4294967295u == _18589;
            float _18596 = abs(_18054);
            float _18597 = 1.0f / _18596;
            uint _18698;
            uint _18699;
            if (0u != (_18592 ? ((_18592 && (0.0199999995529651641845703125f <= abs(asfloat(_18592 ? asuint(mad(_16381, asfloat(_18592 ? asuint(_18597) : _18588), 1.0f)) : _18588)))) ? uint(_18592) : 0u) : 0u))
            {
                float _18613 = 1.0f / abs(asfloat(_15607));
                float _18614 = asfloat(_15594);
                float _18615 = 0.25f * _18614;
                bool _18616 = _18614 == 0.0f;
                float _18618 = 1.0f / _16380;
                float _18619 = asfloat(_15394);
                float _18623 = 1.0f / abs(asfloat(_15609));
                float _18624 = (-0.0f) - _18596;
                float _18626 = asfloat(_15606);
                float _18630 = 1.0f / abs(asfloat(_15608));
                bool _18633 = 0.02500000037252902984619140625f > abs(mad(_18624, _18613, 1.0f));
                float _18634 = asfloat(_15605);
                bool _18639 = 0.02500000037252902984619140625f > abs(mad(_18624, _18618, 1.0f));
                bool _18643 = 0.02500000037252902984619140625f > abs(mad(_18624, _18623, 1.0f));
                bool _18646 = 0.02500000037252902984619140625f > abs(mad(_18624, _18630, 1.0f));
                uint _20952;
                uint _20953;
                if (_18633 ? false : (_18639 ? false : (_18643 ? false : (!_18646))))
                {
                    _20952 = 0u;
                    _20953 = asuint(mad(0.25f, _18634, mad(0.25f, _18626, mad(0.25f, _18619, _18616 ? 0.0f : _18615))));
                }
                else
                {
                    float _18653 = asfloat(_18639 ? 1065353216u : 0u);
                    float _18654 = asfloat(_18633 ? 1065353216u : 0u);
                    float _18655 = _18653 + _18654;
                    float _18656 = asfloat(_18646 ? 1065353216u : 0u);
                    float _18657 = asfloat(_18643 ? 1065353216u : 0u);
                    float _18658 = _18656 + _18657;
                    float _18659 = _18655 + _18658;
                    float _18660 = 1.0f / _18659;
                    float _18661 = _18660 * _18654;
                    bool _18662 = _18660 == 0.0f;
                    float _18665 = (_18662 || (_18654 == 0.0f)) ? 0.0f : _18661;
                    float _18666 = _18660 * _18653;
                    float _18669 = (_18662 || (_18653 == 0.0f)) ? 0.0f : _18666;
                    float _18670 = _18660 * _18657;
                    float _18673 = (_18662 || (_18657 == 0.0f)) ? 0.0f : _18670;
                    float _18674 = _18660 * _18656;
                    float _18677 = (_18662 || (_18656 == 0.0f)) ? 0.0f : _18674;
                    float _18678 = asfloat(_15596);
                    float _18679 = _18678 * _18665;
                    bool _18681 = _18665 == 0.0f;
                    float _18684 = _18614 * _18665;
                    _20952 = uint(mad(asfloat(_15600), _18677, mad(asfloat(_15604), _18673, mad(asfloat(_15585), _18669, ((_18678 == 0.0f) || _18681) ? 0.0f : _18679))));
                    _20953 = asuint(mad(_18634, _18677, mad(_18626, _18673, mad(_18619, _18669, (_18616 || _18681) ? 0.0f : _18684))));
                }
                _18698 = _20952;
                _18699 = _20953;
            }
            else
            {
                _18698 = uint(asfloat(_18590));
                _18699 = _18591;
            }
            float _18703 = asfloat((6.103515625e-05f <= asfloat(_18699)) ? _18699 : 0u);
            float _18705 = _17988 + _18703;
            _19164 = _18698;
            _19165 = _16489;
            _19166 = uint(mad(_16517, 255.0f, 0.5f));
            _19167 = uint(mad(_18703, 255.0f, 0.5f));
            _19168 = asuint(_18705);
            _19169 = asuint(mad(_18703, _18703, mad(_17987, _17987, mad(_17255, _17255, (_16517 == 0.0f) ? 0.0f : _16519))));
            _19170 = _17230;
            _19171 = uint(mad(_17987, 255.0f, 0.5f));
            _19172 = uint(mad(_17255, 255.0f, 0.5f));
            _19173 = _17967;
        }
        uint _19174 = _261 << 2u;
        uint _19176 = (_19166 < _19172) ? _19166 : _19172;
        uint _19178 = (_19176 < _19171) ? _19176 : _19171;
        uint _19180 = (_19166 > _19172) ? _19166 : _19172;
        uint _19182 = (_19180 > _19171) ? _19180 : _19171;
        uint _19183 = 2048u + _19174;
        uint _19185 = 2064u + _19174;
        float _19187 = asfloat(_19169);
        float _19188 = 8388608.0f * _19187;
        float _19194 = asfloat(_19168);
        float _19195 = 8388608.0f * _19194;
        uint _19201 = (_19165 < _19170) ? _19165 : _19170;
        uint _19203 = (_19201 < _19173) ? _19201 : _19173;
        uint _19205 = (_19165 > _19170) ? _19165 : _19170;
        uint _19207 = (_19205 > _19173) ? _19205 : _19173;
        uint _19208 = _19185 >> 2u;
        _91[_19208] = 4294967295u;
        uint _19211 = (_19185 + 8u) >> 2u;
        _91[_19211] = 0u;
        uint _19213 = _19183 >> 2u;
        _91[_19213] = 0u;
        uint _19216 = (_19183 + 8u) >> 2u;
        _91[_19216] = 0u;
        uint _19218;
        InterlockedMin(_91[_19208], (_19178 < _19167) ? _19178 : _19167, _19218);
        uint _19222 = (_19174 + 2072u) >> 2u;
        uint _19224;
        InterlockedMax(_91[_19222], (_19182 > _19167) ? _19182 : _19167, _19224);
        uint _19228 = _91[_19208];
        uint _19229 = _91[_19211];
        _91[_19208] = 4294967295u;
        _91[_19211] = 0u;
        uint _19232;
        InterlockedAdd(_91[_19213], uint((_19187 == 0.0f) ? 0.0f : _19188), _19232);
        uint _19237;
        InterlockedAdd(_91[(_19174 + 2056u) >> 2u], uint((_19194 == 0.0f) ? 0.0f : _19195), _19237);
        uint _19238;
        InterlockedMin(_91[_19208], (_19203 < _19164) ? _19203 : _19164, _19238);
        uint _19239;
        InterlockedMax(_91[_19222], (_19207 > _19164) ? _19207 : _19164, _19239);
        uint _19240 = _91[_19213];
        uint _19242 = _91[_19208];
        uint _19243 = _91[_19211];
        float _19244 = 1.0f / _15487;
        float _19254 = _15491 * _19244;
        bool _19262 = _19228 == _19229;
        bool _19264 = _19242 == _19243;
        float _19265 = float(_91[_19216]);
        float _19267 = WaveActiveMin(asfloat((((-1000.0f) < _15482) || ((-1000.0f) > _15482)) ? asuint(((_15491 == 0.0f) || (_19244 == 0.0f)) ? 0.0f : _19254) : 1176256512u));
        uint4 _19273 = WaveActiveBallot(_19228 != _19229);
        bool _19278 = uint(countbits(_19273.x) != 0u) != 0u;
        uint _19279 = ((10000.0f < _19267) || (10000.0f > _19267)) ? asuint(_19267) : 0u;
        float _19294 = 1.0f / float((1u > _19242) ? 1u : _19242);
        float _19295 = asfloat(_15545 ? asuint((((1086324736u | _19279) & 2147483647u) == 0u) ? asfloat(1086324736u & _19279) : max(6.0f, asfloat(_19279))) : _19279);
        float _19296 = _19294 * _19295;
        uint _19302 = _19262 ? 0u : asuint(((_19294 == 0.0f) || (_19295 == 0.0f)) ? 0.0f : _19296);
        float _19303 = asfloat(_19302);
        float _19304 = min(_19303, 0.0f);
        uint _19313 = uint(((_19302 & 2147483647u) > 2139095040u) ? min(_19304, 64.0f) : max(_19304, min(max(_19303, 0.0f), 64.0f)));
        heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 512u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u))[uint2(_302, _303)] = asfloat(_19313).xxxx;
        uint tile_entry = 0u;
        if (0u == _345)
        {
            uint _19330 = min((((_118 + 384u) >> 5u) << 2u), 2147483584u);
            float _19331 = 1.86264514923095703125e-09f * _19265;
            float _19334 = (_19265 == 0.0f) ? 0.0f : _19331;
            float _19335 = _19334 * _19334;
            float _19338 = (-0.0f) - ((_19334 == 0.0f) ? 0.0f : _19335);
            uint _19353;
            if (_19264)
            {
                _19353 = asuint(heap_rwbuf_float(min(asuint(asfloat(_54.Load<uint>((_19330 >> 2u) * 4 + 0))), 999999u))[min(3u, 134217727u)].xxxx.x);
            }
            else
            {
                _19353 = 0u;
            }
            uint _19361;
            uint _19362;
            uint _19363;
            uint _19364;
            if (_19278)
            {
                _19361 = _19313 << 24u;
                _19362 = (_290 << 16u) | _291;
                _19363 = 16760832u & (_303 << 14u);
                _19364 = 16383u & _302;
            }
            else
            {
                _19361 = 0u;
                _19362 = 0u;
                _19363 = 0u;
                _19364 = 0u;
            }
            bool _19366 = mad(1.86264514923095703125e-09f, float(_19240), _19338) > asfloat(_19353);
            bool _19367 = !_19366;
            uint _19515;
            if (_19262 ? (_19264 || _19367) : _19367)
            {
                _19515 = 4294967295u;
            }
            else
            {
                bool _19378 = _19262 ? (_19264 ? false : _19366) : _19366;
                uint4 _19379 = WaveActiveBallot(_19378);
                uint _19380 = _19379.x;
                bool _19383 = !(firstbitlow(_19380) == countbits((WaveGetLaneIndex() >= 32u) ? 4294967295u : ((1u << (WaveGetLaneIndex() & 31u)) - 1u)));
                uint _19399;
                if (_19262 ? (_19264 || _19383) : _19383)
                {
                    _19399 = 0u;
                }
                else
                {
                    uint _20951;
                    if (_19262 && _19264)
                    {
                        _20951 = 0u;
                    }
                    else
                    {
                        uint _19398;
                        heap_uav_raw(min(asuint(asfloat(_54.Load<uint>((_19330 >> 2u) * 4 + 0))), 999999u)).InterlockedAdd(shifted(min(asuint(asfloat(_54.Load<uint>((_19330 >> 2u) * 4 + 0))), 999999u), (min(0u, 2147483584u) >> 2u) * 4 + 0), countbits(_19380), _19398);
                        _20951 = _19398;
                    }
                    _19399 = _20951;
                }
                uint4 _19400 = _19379; // larp#3958: reuse pre-branch ballot
                uint _19401 = _19400.x;
                uint _19403 = WaveReadLaneAt(_19399, firstbitlow(_19401));
                uint _19412 = _19403 + countbits(_19401 & ((WaveGetLaneIndex() >= 32u) ? 4294967295u : ((1u << (WaveGetLaneIndex() & 31u)) - 1u)));
                bool _19413 = _984 > _19412;
                bool _19414 = !_19413;
                uint _20949;
                if (_19262 ? (_19264 || _19414) : _19414)
                {
                    _20949 = 4294967295u;
                }
                else
                {
                    bool _19417 = _19262 && _19264;
                    if (!_19417)
                    {
                        uint _19428;
                        heap_uav_raw(min(asuint(asfloat(_54.Load<uint>((_19330 >> 2u) * 4 + 0))), 999999u)).InterlockedMax(shifted(min(asuint(asfloat(_54.Load<uint>((_19330 >> 2u) * 4 + 0))), 999999u), (min(4u, 2147483584u) >> 2u) * 4 + 0), _19412, _19428);
                    }
                    bool _19429 = !_19278;
                    if (!(_346 ? (_15558 ? (_19262 ? (_19264 || _19429) : _19429) : true) : true))
                    {
                        bool _19442 = _19278 && (_19366 && _19413);
                        bool _19446 = _346 && (_15558 && (_19262 ? (_19264 ? false : _19442) : _19442));
                        uint4 _19447 = WaveActiveBallot(_19446);
                        uint _19448 = _19447.x;
                        bool _19451 = !(firstbitlow(_19448) == countbits((WaveGetLaneIndex() >= 32u) ? 4294967295u : ((1u << (WaveGetLaneIndex() & 31u)) - 1u)));
                        uint _19465;
                        if (_19262 ? (_19264 || _19451) : _19451)
                        {
                            _19465 = 0u;
                        }
                        else
                        {
                            uint _20950;
                            if (_19417)
                            {
                                _20950 = 0u;
                            }
                            else
                            {
                                uint _19464;
                                heap_uav_raw(min(asuint(asfloat(_54.Load<uint>((_19330 >> 2u) * 4 + 0))), 999999u)).InterlockedAdd(shifted(min(asuint(asfloat(_54.Load<uint>((_19330 >> 2u) * 4 + 0))), 999999u), (_629 >> 2u) * 4 + 0), countbits(_19448), _19464);
                                _20950 = _19464;
                            }
                            _19465 = _20950;
                        }
                        uint4 _19466 = _19447; // larp#3958: reuse pre-branch ballot
                        if (!_19417)
                        {
                            uint _19477 = min(asuint(asfloat(_54.Load<uint>((min((((_118 + 448u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
                            uint _19483 = min(asuint(asfloat(_54.Load<uint>((_167 >> 2u) * 4 + 0))), 999999u);
                            uint _19501 = min(((WaveReadLaneFirst(_19465) + countbits(_19466.x & ((WaveGetLaneIndex() >= 32u) ? 4294967295u : ((1u << (WaveGetLaneIndex() & 31u)) - 1u)))) * 12u), 2147483584u) >> 2u;
                            heap_uav_raw(_19477).Store<uint>(shifted(_19477, _19501 * 4 + 0), (_19363 | _19364) | _19361);
                            heap_uav_raw(_19477).Store<uint>(shifted(_19477, (_19501 + 1u) * 4 + 0), _19362);
                            heap_uav_raw(_19477).Store<uint>(shifted(_19477, (_19501 + 2u) * 4 + 0), 0u);
                            heap_rwtex2d_float(_19483)[uint2(_302, _303)] = asfloat(1u | asuint(heap_rwtex2d_float(_19483)[uint2(_302, _303)].xxxx.x)).x;
                        }
                    }
                    _20949 = _19412;
                }
                _19515 = _20949;
            }
            bool _19541 = 4294967295u != _19515;
            uint _19542 = 256u + _19515;
            uint _19544 = _19541 ? _19542 : _19166;
            heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 640u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u))[uint2(_302, _303)] = asfloat(_19544).xxxx;
            heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 544u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u))[uint2(_302, _303)] = asfloat(_19541 ? _19542 : _19165).xxxx;
            tile_entry = _19544;
            heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 480u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u))[uint2(_302, _303)] = asfloat(_263).xxxx;
        }
        float _19571 = float(_19166);
        uint _19576 = min((((_118 + 576u) >> 5u) << 2u), 2147483584u);
        uint atlas_entry = shadow_rays_tile_entry(tile_entry, _261 << 3u);
        float _19581 = 0.0039215688593685626983642578125f * _19571;
        uint _19588 = min((((_118 + 608u) >> 5u) << 2u), 2147483584u);
        float _19589 = 0.5f + float(_19165);
        uint _19591 = uint(_19589);
        bool _19595 = 255u < atlas_entry;
        uint _19596 = 4294967040u + atlas_entry;
        bool _19598 = _984 > _19596;
        bool _19602 = _19595 ? (!_19598) : true;
        if (!_19602)
        {
            uint4 _19612 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_126 >> 2u) * 4 + 0))), 5u));
            uint _19613 = _19612.x;
            float _19620 = 1.0f / float(_19613);
            float _19621 = 4294966784.0f * _19620;
            uint _19625 = WaveReadLaneFirst(uint((_19620 == 0.0f) ? 0.0f : _19621));
            uint _19637 = uint((uint64_t(_19596) * uint64_t(_19625 + uint((uint64_t(_19625) * uint64_t((-_19613) * _19625)) >> 32ull))) >> 32ull);
            uint _19640 = _19596 - (_19637 * _19613);
            bool _19643 = _19595 && (_19598 && (_19613 <= _19640));
            uint _19644 = _19643 ? (1u + _19637) : _19637;
            uint _19651 = (_19595 && (_19598 && (_19613 <= (_19643 ? (_19640 - _19613) : _19640)))) ? (1u + _19644) : _19644;
            uint _19654 = (_19651 << 3u) + _479;
            uint _19657 = (((4u & (~(_141 << 2u))) + 4u) * (_19596 - (_19651 * _19613))) + _473;
            float _19658 = asfloat((uint(mad(63.0f, sqrt((_19571 == 0.0f) ? 0.0f : _19581), 0.5f)) << 2u) | ((3u < _19591) ? 3u : _19591));
            heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((_19576 >> 2u) * 4 + 0))), 999999u))[uint2(_19657, _19654)] = _19658.xxxx;
            heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((_19588 >> 2u) * 4 + 0))), 999999u))[uint2(_19657, _19654)] = _19658.xxxx;
        }
        float _19679 = float(_19172);
        float _19681 = 0.0039215688593685626983642578125f * _19679;
        float _19684 = 0.5f + float(_19170);
        uint _19686 = uint(_19684);
        if (!_19602)
        {
            uint4 _19702 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_126 >> 2u) * 4 + 0))), 5u));
            uint _19703 = _19702.x;
            float _19710 = 1.0f / float(_19703);
            float _19711 = 4294966784.0f * _19710;
            uint _19715 = WaveReadLaneFirst(uint((_19710 == 0.0f) ? 0.0f : _19711));
            uint _19727 = uint((uint64_t(_19596) * uint64_t(_19715 + uint((uint64_t(_19715) * uint64_t((-_19703) * _19715)) >> 32ull))) >> 32ull);
            uint _19730 = _19596 - (_19727 * _19703);
            bool _19733 = _19595 && (_19598 && (_19703 <= _19730));
            uint _19734 = _19733 ? (1u + _19727) : _19727;
            uint _19741 = (_19595 && (_19598 && (_19703 <= (_19733 ? (_19730 - _19703) : _19730)))) ? (1u + _19734) : _19734;
            uint _19744 = (_19741 << 3u) + _479;
            uint _19748 = ((((4u & (~(_141 << 2u))) + 4u) * (_19596 - (_19741 * _19703))) + _473) + 1u;
            float _19749 = asfloat((uint(mad(63.0f, sqrt((_19679 == 0.0f) ? 0.0f : _19681), 0.5f)) << 2u) | ((3u < _19686) ? 3u : _19686));
            heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((_19576 >> 2u) * 4 + 0))), 999999u))[uint2(_19748, _19744)] = _19749.xxxx;
            heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((_19588 >> 2u) * 4 + 0))), 999999u))[uint2(_19748, _19744)] = _19749.xxxx;
        }
        float _19770 = float(_19171);
        float _19772 = 0.0039215688593685626983642578125f * _19770;
        float _19775 = 0.5f + float(_19173);
        uint _19777 = uint(_19775);
        if (!_19602)
        {
            uint4 _19793 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_126 >> 2u) * 4 + 0))), 5u));
            uint _19794 = _19793.x;
            float _19801 = 1.0f / float(_19794);
            float _19802 = 4294966784.0f * _19801;
            uint _19806 = WaveReadLaneFirst(uint((_19801 == 0.0f) ? 0.0f : _19802));
            uint _19818 = uint((uint64_t(_19596) * uint64_t(_19806 + uint((uint64_t(_19806) * uint64_t((-_19794) * _19806)) >> 32ull))) >> 32ull);
            uint _19821 = _19596 - (_19818 * _19794);
            bool _19824 = _19595 && (_19598 && (_19794 <= _19821));
            uint _19825 = _19824 ? (1u + _19818) : _19818;
            uint _19832 = (_19595 && (_19598 && (_19794 <= (_19824 ? (_19821 - _19794) : _19821)))) ? (1u + _19825) : _19825;
            uint _19836 = ((_19832 << 3u) + _479) + 1u;
            uint _19839 = (((4u & (~(_141 << 2u))) + 4u) * (_19596 - (_19832 * _19794))) + _473;
            float _19840 = asfloat((uint(mad(63.0f, sqrt((_19770 == 0.0f) ? 0.0f : _19772), 0.5f)) << 2u) | ((3u < _19777) ? 3u : _19777));
            heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((_19576 >> 2u) * 4 + 0))), 999999u))[uint2(_19839, _19836)] = _19840.xxxx;
            heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((_19588 >> 2u) * 4 + 0))), 999999u))[uint2(_19839, _19836)] = _19840.xxxx;
        }
        float _19861 = float(_19167);
        float _19863 = 0.0039215688593685626983642578125f * _19861;
        float _19866 = 0.5f + float(_19164);
        uint _19868 = uint(_19866);
        if (!_19602)
        {
            uint4 _19884 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_126 >> 2u) * 4 + 0))), 5u));
            uint _19885 = _19884.x;
            float _19892 = 1.0f / float(_19885);
            float _19893 = 4294966784.0f * _19892;
            uint _19897 = WaveReadLaneFirst(uint((_19892 == 0.0f) ? 0.0f : _19893));
            uint _19909 = uint((uint64_t(_19596) * uint64_t(_19897 + uint((uint64_t(_19897) * uint64_t((-_19885) * _19897)) >> 32ull))) >> 32ull);
            uint _19912 = _19596 - (_19909 * _19885);
            bool _19915 = _19595 && (_19598 && (_19885 <= _19912));
            uint _19916 = _19915 ? (1u + _19909) : _19909;
            uint _19923 = (_19595 && (_19598 && (_19885 <= (_19915 ? (_19912 - _19885) : _19912)))) ? (1u + _19916) : _19916;
            uint _19927 = ((_19923 << 3u) + _479) + 1u;
            uint _19931 = ((((4u & (~(_141 << 2u))) + 4u) * (_19596 - (_19923 * _19885))) + _473) + 1u;
            float _19932 = asfloat((uint(mad(63.0f, sqrt((_19861 == 0.0f) ? 0.0f : _19863), 0.5f)) << 2u) | ((3u < _19868) ? 3u : _19868));
            heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((_19576 >> 2u) * 4 + 0))), 999999u))[uint2(_19931, _19927)] = _19932.xxxx;
            heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((_19588 >> 2u) * 4 + 0))), 999999u))[uint2(_19931, _19927)] = _19932.xxxx;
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
