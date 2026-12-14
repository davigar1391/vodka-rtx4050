// 96ccb14ef981fd85 (CS_TraceShadowRays_Eighth): the program with its two walks of the light's structure replaced by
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
static uint _4259;
static bool _24107;

static const uint _86[84] = { 0u, 1u, 2u, 3u, 0u, 1u, 2u, 3u, 0u, 0u, 0u, 0u, 1u, 1u, 1u, 1u, 0u, 4u, 0u, 4u, 0u, 4u, 0u, 4u, 0u, 0u, 2u, 2u, 4u, 4u, 6u, 6u, 1065353216u, 1065353216u, 1065353216u, 1065353216u, 1065353216u, 1065353216u, 1065353216u, 1065353216u, 3212902400u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u };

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

groupshared uint _92[640];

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
        uint _162 = min(asuint(asfloat(_54.Load<uint>((min((((_118 + 64u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
        uint _175 = min(asuint(asfloat(_54.Load<uint>((min((((_118 + 448u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
        uint _180 = min((((_119 + 864u) >> 5u) << 2u), 2147483584u);
        uint _186 = min(asuint(asfloat(_54.Load<uint>((_180 >> 2u) * 4 + 0))), 999999u);
        uint _197 = heap_uav_raw(_175).Load<uint>(shifted(_175, (min(((gl_WorkGroupID.x + _103.w) * 4u), 2147483584u) >> 2u) * 4 + 0));
        uint _200 = WaveReadLaneFirst(asuint(asfloat(_197)));
        uint _201 = _114 >> 1u;
        uint _202 = _201 & 1u;
        uint _205 = (_200 >> 22u) & 511u;
        uint _209 = _205 << 9u;
        uint _211 = _200 & 2047u;
        uint _226 = (((_117 << 2u) & 4u) | (1u & _114)) + (2147483646u & _201);
        uint _231 = (_200 >> 11u) & 2047u;
        uint _237 = (_226 >> 2u) + (4294967294u & _117);
        bool _238 = 2u == _237;
        uint _239 = asuint(asfloat(heap_srv_raw(_186).Load<uint>(shifted(_186, (min((_209 | 84u), 2147483584u) >> 2u) * 4 + 0)))) & 511u;
        uint _240 = _239 << 3u;
        uint _246 = asuint(asfloat(heap_srv_raw(_162).Load<uint>(shifted(_162, (min(_240, 2147483584u) >> 2u) * 4 + 0))));
        uint _253 = asuint(asfloat(heap_srv_raw(_162).Load<uint>(shifted(_162, (min((_240 + 4u), 2147483584u) >> 2u) * 4 + 0))));
        uint _254 = _211 + 1u;
        uint _260 = min((((_118 + 672u) >> 5u) << 2u), 2147483584u);
        bool _271 = 3u == _237;
        uint _274 = (_238 || _271) ? (_231 + 1u) : _231;
        uint _275 = _271 ? _254 : (_238 ? _211 : ((1u == _237) ? _254 : _211));
        uint _286 = uint(int(_253 + (uint(int(_253) >> int(31u)) >> 29u)) >> int(3u)) + _274;
        uint _287 = uint(int(_246 + (uint(int(_246) >> int(31u)) >> 29u)) >> int(3u)) + _275;
        float4 _300 = heap_rwtex2d_float(min(asuint(asfloat(_54.Load<uint>((_260 >> 2u) * 4 + 0))), 999999u))[uint2(_287, _286)].xxxx;
        uint _304 = asuint(_300.x);
        uint _309 = (0u == (2u & _304)) ? uint(asfloat(asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_126 >> 2u) * 4 + 0))), 12u)).y)) : 0u;
        heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((_260 >> 2u) * 4 + 0))), 999999u))[uint2(_287, _286)] = 0.0f.xxxx;
        uint _326 = min((((_119 + 4384u) >> 5u) << 2u), 2147483584u);
        uint _344 = min((((_118 + 192u) >> 5u) << 2u), 2147483584u);
        uint _350 = min(asuint(asfloat(_54.Load<uint>((_344 >> 2u) * 4 + 0))), 999999u);
        uint _356 = min((((_119 + 768u) >> 5u) << 2u), 2147483584u);
        uint _362 = min(asuint(asfloat(_54.Load<uint>((_356 >> 2u) * 4 + 0))), 999999u);
        uint _368 = min((((_119 + 1728u) >> 5u) << 2u), 2147483584u);
        uint _382 = (_226 & 3u) | (_202 << 2u);
        uint _387 = min((((_119 + 3968u) >> 5u) << 2u), 2147483584u);
        float _399 = 0.61803400516510009765625f * float((63u & _309) & 255u);
        float _401 = _399 + heap_tex2darray(min(asuint(asfloat(_54.Load<uint>((_326 >> 2u) * 4 + 0))), 999999u)).Load(int4(uint3(63u & _226, (_117 & 62u) | _202, 0u), 0u)).x;
        uint _402 = _382 << 2u;
        float _403 = frac(_401);
        float _410 = 8.0f * ((_403 >= 1.0f) ? 0.999999940395355224609375f : _403);
        uint _412 = uint(_410);
        uint _417 = ((_402 + 54576u) - 54512u) >> 2u;
        uint _420 = (_417 > 83u) ? 83u : _417;
        uint _423 = _86[_420];
        uint _425 = ((_402 + 54608u) - 54512u) >> 2u;
        uint _427 = (_425 > 83u) ? 83u : _425;
        uint _429 = _86[_427];
        uint _439 = uint((uint64_t(_412) | (uint64_t(uint(int(_412) >> int(31u))) << 32ull)) << 2ull);
        uint _443 = min(8u, 2147483584u);
        float _447 = asfloat(heap_srv_raw(_350).Load<uint>(shifted(_350, (_443 >> 2u) * 4 + 0)));
        uint _448 = min(12u, 2147483584u);
        uint _453 = min(16u, 2147483584u);
        float _458 = asfloat(heap_srv_raw(_350).Load<uint>(shifted(_350, (_453 >> 2u) * 4 + 0)));
        uint _459 = min(20u, 2147483584u);
        float _464 = asfloat(heap_srv_raw(_350).Load<uint>(shifted(_350, (_459 >> 2u) * 4 + 0)));
        uint _465 = min(24u, 2147483584u);
        float _470 = asfloat(heap_srv_raw(_350).Load<uint>(shifted(_350, (_465 >> 2u) * 4 + 0)));
        uint _471 = min(28u, 2147483584u);
        float _476 = asfloat(heap_srv_raw(_350).Load<uint>(shifted(_350, (_471 >> 2u) * 4 + 0)));
        uint _477 = min(32u, 2147483584u);
        float _482 = asfloat(heap_srv_raw(_350).Load<uint>(shifted(_350, (_477 >> 2u) * 4 + 0)));
        uint _483 = min(36u, 2147483584u);
        float _488 = asfloat(heap_srv_raw(_350).Load<uint>(shifted(_350, (_483 >> 2u) * 4 + 0)));
        uint _490 = ((_439 + 54512u) - 54512u) >> 2u;
        uint _495 = min(40u, 2147483584u);
        float _500 = asfloat(heap_srv_raw(_350).Load<uint>(shifted(_350, (_495 >> 2u) * 4 + 0)));
        uint _501 = min(44u, 2147483584u);
        float _506 = asfloat(heap_srv_raw(_350).Load<uint>(shifted(_350, (_501 >> 2u) * 4 + 0)));
        uint _507 = min(48u, 2147483584u);
        float _512 = asfloat(heap_srv_raw(_350).Load<uint>(shifted(_350, (_507 >> 2u) * 4 + 0)));
        uint _513 = min(68u, 2147483584u);
        float _518 = asfloat(heap_srv_raw(_350).Load<uint>(shifted(_350, (_513 >> 2u) * 4 + 0)));
        uint _519 = min(72u, 2147483584u);
        float _524 = asfloat(heap_srv_raw(_350).Load<uint>(shifted(_350, (_519 >> 2u) * 4 + 0)));
        uint _525 = min(76u, 2147483584u);
        float _530 = asfloat(heap_srv_raw(_350).Load<uint>(shifted(_350, (_525 >> 2u) * 4 + 0)));
        uint _531 = min(80u, 2147483584u);
        float _536 = asfloat(heap_srv_raw(_350).Load<uint>(shifted(_350, (_531 >> 2u) * 4 + 0)));
        uint _538 = ((_439 + 54544u) - 54512u) >> 2u;
        uint _543 = _274 << 3u;
        uint _544 = _275 << 3u;
        uint _545 = _423 + _544;
        uint _546 = _429 + _543;
        uint _547 = _545 + _86[(_490 > 83u) ? 83u : _490];
        uint _548 = _546 + _86[(_538 > 83u) ? 83u : _538];
        float _549 = float(_547);
        float _551 = float(_548);
        float _553 = 0.5f + _549;
        uint _558 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_368 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_547, _548), 0u)).y);
        float _559 = 0.5f + _551;
        float _560 = _530 * _553;
        float _561 = _536 * _559;
        float _562 = _560 * 2.0f;
        float _564 = _562 + (-1.0f);
        float _566 = _561 * (-2.0f);
        float _568 = _566 + 1.0f;
        float _569 = _464 * _568;
        float _570 = _458 * _564;
        float _571 = _570 + _569;
        float _572 = _470 + _571;
        float _573 = _482 * _568;
        float _574 = _506 * _568;
        float _575 = _476 * _564;
        float _576 = _575 + _573;
        float _577 = _500 * _564;
        float _578 = _577 + _574;
        float _596 = _488 + _576;
        float _597 = _512 + _578;
        float4 _614 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_119 + 4672u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_547, _548), 0u));
        float4 _632 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_119 + 3008u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_547, _548), 0u));
        uint _635 = asuint(_632.y);
        uint _637 = asuint(_632.z);
        float _638 = _632.w;
        uint _639 = asuint(_638);
        float4 _648 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_119 + 4000u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_547, _548), 0u));
        float _650 = _648.x;
        uint _651 = asuint(_650);
        float4 _667 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_119 + 5056u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_547, _548), 0u));
        float _669 = _667.x;
        uint _670 = asuint(_669);
        float _671 = _667.y;
        uint _672 = asuint(_671);
        float _673 = _667.z;
        uint _674 = asuint(_673);
        float _675 = _667.w;
        uint _676 = asuint(_675);
        float _679 = 255.0f * heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_119 + 2336u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_547, _548), 0u)).w;
        uint _681 = uint(_679);
        uint _682 = 31u & _681;
        float _686 = 255.0f * _614.z;
        float _688 = 255.0f * _614.y;
        float _689 = 255.0f * _614.w;
        uint _693 = (uint(_686) << 8u) | uint(_688);
        float _702 = 0.00024420025874860584735870361328125f * float(4095u & _693);
        float _705 = _702 * 2.0f;
        float _706 = _705 + (-1.0f);
        float _707 = 0.00024420025874860584735870361328125f * float((((uint(_689) << 16u) | _693) >> 12u) & 4095u);
        float _709 = 1.0f - abs(_706);
        float _710 = _707 * 2.0f;
        float _711 = _710 + (-1.0f);
        float _714 = _709 - abs(_711);
        float _716 = (-0.0f) - _714;
        float _723 = clamp(((asuint(_716) & 2147483647u) == 0u) ? _716 : max(_716, _716), 0.0f, 1.0f);
        float _724 = (-0.0f) - _723;
        float _733 = _706 + ((0.0f <= _706) ? _724 : _723);
        float _734 = _711 + ((0.0f <= _711) ? _724 : _723);
        float _735 = _734 * _734;
        float _736 = _733 * _733;
        float _737 = _736 + _735;
        float _738 = _714 * _714;
        float _739 = _738 + _737;
        float _740 = rsqrt(_739);
        float _741 = _733 * _740;
        uint _742 = asuint(_741);
        float _743 = _650 * 2.0f;
        float _744 = _743 + (-1.0f);
        float _745 = _734 * _740;
        uint _746 = asuint(_745);
        float _747 = asfloat(heap_srv_raw(_362).Load<uint>(shifted(_362, (min(308u, 2147483584u) >> 2u) * 4 + 0))) * 0.5f;
        float _749 = _714 * _740;
        uint _750 = asuint(_749);
        float _751 = 255.0f * _648.w;
        float _753 = _744 * abs(_744);
        float _754 = 5.75904178619384765625f * _747;
        float _757 = _753 * _754;
        uint _758 = asuint(_757);
        float _759 = 255.0f * _648.z;
        uint _760 = uint(_759);
        uint _762 = (uint(_751) << 8u) | _760;
        uint _819;
        if (0u != _682)
        {
            uint _25204;
            if (1u != _682)
            {
                uint _25203;
                if (2u != _682)
                {
                    uint _25202;
                    if (3u != _682)
                    {
                        uint _25201;
                        if (4u != _682)
                        {
                            uint _25200;
                            if (5u != _682)
                            {
                                uint _25199;
                                if (6u != _682)
                                {
                                    uint _25198;
                                    if (7u != _682)
                                    {
                                        uint _25197;
                                        if (8u != _682)
                                        {
                                            uint _25196;
                                            if (9u != _682)
                                            {
                                                uint _25195;
                                                if (10u != _682)
                                                {
                                                    uint _25194;
                                                    if (11u != _682)
                                                    {
                                                        uint _25193;
                                                        if (12u != _682)
                                                        {
                                                            uint _25192;
                                                            if (28u != _682)
                                                            {
                                                                uint _25191;
                                                                if (29u != _682)
                                                                {
                                                                    uint _25190;
                                                                    if (13u != _682)
                                                                    {
                                                                        uint _25189;
                                                                        if (14u != _682)
                                                                        {
                                                                            uint _25188;
                                                                            if (15u != _682)
                                                                            {
                                                                                uint _25187;
                                                                                if (16u != _682)
                                                                                {
                                                                                    uint _25186;
                                                                                    if (17u != _682)
                                                                                    {
                                                                                        uint _25185;
                                                                                        if (18u != _682)
                                                                                        {
                                                                                            uint _25184;
                                                                                            if (19u != _682)
                                                                                            {
                                                                                                uint _25183;
                                                                                                if (20u != _682)
                                                                                                {
                                                                                                    uint _25182;
                                                                                                    if (21u != _682)
                                                                                                    {
                                                                                                        uint _25181;
                                                                                                        if (22u != _682)
                                                                                                        {
                                                                                                            uint _25180;
                                                                                                            if (23u != _682)
                                                                                                            {
                                                                                                                bool _798 = 24u != _682;
                                                                                                                bool _802 = 25u != _682;
                                                                                                                bool _806 = _798 && _802;
                                                                                                                _25180 = _806 ? ((_798 && (_802 && (26u != _682))) ? (_806 ? ((_798 && (_802 && (27u == _682))) ? 135184u : 0u) : _760) : 135168u) : (_798 ? 33280u : 32832u);
                                                                                                            }
                                                                                                            else
                                                                                                            {
                                                                                                                _25180 = 576u;
                                                                                                            }
                                                                                                            _25181 = _25180;
                                                                                                        }
                                                                                                        else
                                                                                                        {
                                                                                                            _25181 = 1570u;
                                                                                                        }
                                                                                                        _25182 = _25181;
                                                                                                    }
                                                                                                    else
                                                                                                    {
                                                                                                        _25182 = 1058u;
                                                                                                    }
                                                                                                    _25183 = _25182;
                                                                                                }
                                                                                                else
                                                                                                {
                                                                                                    _25183 = 10u;
                                                                                                }
                                                                                                _25184 = _25183;
                                                                                            }
                                                                                            else
                                                                                            {
                                                                                                _25184 = 44u;
                                                                                            }
                                                                                            _25185 = _25184;
                                                                                        }
                                                                                        else
                                                                                        {
                                                                                            _25185 = 12u;
                                                                                        }
                                                                                        _25186 = _25185;
                                                                                    }
                                                                                    else
                                                                                    {
                                                                                        _25186 = 4097u;
                                                                                    }
                                                                                    _25187 = _25186;
                                                                                }
                                                                                else
                                                                                {
                                                                                    _25187 = 3u;
                                                                                }
                                                                                _25188 = _25187;
                                                                            }
                                                                            else
                                                                            {
                                                                                _25188 = 98305u;
                                                                            }
                                                                            _25189 = _25188;
                                                                        }
                                                                        else
                                                                        {
                                                                            _25189 = 32769u;
                                                                        }
                                                                        _25190 = _25189;
                                                                    }
                                                                    else
                                                                    {
                                                                        _25190 = 5u;
                                                                    }
                                                                    _25191 = _25190;
                                                                }
                                                                else
                                                                {
                                                                    _25191 = 8224u;
                                                                }
                                                                _25192 = _25191;
                                                            }
                                                            else
                                                            {
                                                                _25192 = 262144u;
                                                            }
                                                            _25193 = _25192;
                                                        }
                                                        else
                                                        {
                                                            _25193 = 98304u;
                                                        }
                                                        _25194 = _25193;
                                                    }
                                                    else
                                                    {
                                                        _25194 = 32768u;
                                                    }
                                                    _25195 = _25194;
                                                }
                                                else
                                                {
                                                    _25195 = 16384u;
                                                }
                                                _25196 = _25195;
                                            }
                                            else
                                            {
                                                _25196 = 512u;
                                            }
                                            _25197 = _25196;
                                        }
                                        else
                                        {
                                            _25197 = 4096u;
                                        }
                                        _25198 = _25197;
                                    }
                                    else
                                    {
                                        _25198 = 8u;
                                    }
                                    _25199 = _25198;
                                }
                                else
                                {
                                    _25199 = 128u;
                                }
                                _25200 = _25199;
                            }
                            else
                            {
                                _25200 = 16u;
                            }
                            _25201 = _25200;
                        }
                        else
                        {
                            _25201 = 64u;
                        }
                        _25202 = _25201;
                    }
                    else
                    {
                        _25202 = 2u;
                    }
                    _25203 = _25202;
                }
                else
                {
                    _25203 = 4u;
                }
                _25204 = _25203;
            }
            else
            {
                _25204 = 1u;
            }
            _819 = _25204;
        }
        else
        {
            _819 = 0u;
        }
        float _833 = float(int(_547));
        float _834 = _518 + (-1.0f);
        float _835 = _524 + (-1.0f);
        float _836 = float(int(_548));
        uint _842 = min(asuint(asfloat(_54.Load<uint>((_387 >> 2u) * 4 + 0))), 999999u);
        uint _859 = uint(int(_835));
        uint _860 = uint(int(_834));
        float _861 = asfloat(heap_srv_raw(_350).Load<uint>(shifted(_350, (_448 >> 2u) * 4 + 0))) + 1.0f;
        float _862 = 0.5f + _833;
        uint _863 = (_833 == _834) ? 4294967295u : 1u;
        uint _867 = (int(_548) < int(0u)) ? _548 : 0u;
        uint _869 = (int(_548) > int(0u)) ? _548 : 0u;
        uint _871 = (int(_869) < int(_859)) ? _869 : _859;
        float _875 = _861 - asfloat(2147483647u & asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_387 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_547, _548), 0u)).x));
        float _876 = 0.5f + _836;
        uint _877 = _863 + _547;
        uint _878 = (_836 == _835) ? 4294967295u : 1u;
        float _879 = _530 * _862;
        float _880 = float(int(_863));
        float _881 = _536 * _876;
        uint _883 = (int(_877) < int(0u)) ? _877 : 0u;
        uint _885 = (int(_877) > int(0u)) ? _877 : 0u;
        uint _887 = (int(_885) < int(_860)) ? _885 : _860;
        uint _890 = _878 + _548;
        uint _892 = (int(_547) < int(0u)) ? _547 : 0u;
        uint _894 = (int(_547) > int(0u)) ? _547 : 0u;
        uint _896 = (int(_894) < int(_860)) ? _894 : _860;
        float _899 = float(int(_878));
        float _900 = _881 * (-2.0f);
        float _901 = _900 + 1.0f;
        float _902 = 1.0f / _875;
        uint _904 = (int(_890) < int(0u)) ? _890 : 0u;
        uint _906 = (int(_890) > int(0u)) ? _890 : 0u;
        uint _908 = (int(_906) < int(_859)) ? _906 : _859;
        float _914 = _899 + _899;
        float _915 = _879 * 2.0f;
        float _916 = _915 + (-1.0f);
        float _917 = _880 + _880;
        float4 _921 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_119 + 3488u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_547, _548), 0u));
        float _926 = _921.w;
        float _928 = 0.0f * _536;
        float _929 = _928 + _901;
        float _930 = (-0.0f) - _914;
        float _931 = _930 * _536;
        float _932 = _931 + _901;
        float _933 = _530 * _917;
        float _934 = _933 + _916;
        float _935 = (-0.0f) - _530;
        float _936 = _935 * 0.0f;
        float _937 = _936 + _916;
        float _938 = _447 * _902;
        uint _939 = asuint(_938);
        float _940 = _464 * _929;
        float _941 = _482 * _929;
        float _942 = _506 * _929;
        float _943 = _464 * _932;
        float _944 = _482 * _932;
        float _945 = _506 * _932;
        float _946 = _572 * _938;
        float _947 = _946 + 0.0f;
        float _948 = _500 * _934;
        float _949 = _948 + _942;
        float _950 = _458 * _937;
        float _951 = _950 + _943;
        float _952 = _597 * _938;
        float _953 = _952 + 0.0f;
        float _954 = _500 * _937;
        float _955 = _954 + _945;
        float _956 = _458 * _934;
        float _957 = _956 + _940;
        float _958 = _476 * _934;
        float _959 = _958 + _941;
        float _961 = _476 * _937;
        float _962 = _961 + _944;
        float _963 = _512 + _949;
        float _964 = _596 * _938;
        float _965 = _964 + 0.0f;
        float _966 = _512 + _955;
        float _967 = _488 + _959;
        float _969 = _861 - abs(heap_tex2d(_842).Load(int3(uint2((int(_883) > int(_887)) ? _883 : _887, (int(_867) > int(_871)) ? _867 : _871), 0u)).x);
        float _971 = _861 - abs(heap_tex2d(_842).Load(int3(uint2((int(_892) > int(_896)) ? _892 : _896, (int(_904) > int(_908)) ? _904 : _908), 0u)).x);
        float _972 = 255.0f * _921.x;
        float _973 = 255.0f * _921.y;
        float _974 = 1.0f / _969;
        float _975 = 255.0f * _921.z;
        float _976 = _470 + _951;
        float _979 = 1.0f / _971;
        float _981 = _470 + _957;
        uint _983 = (uint(_973) << 8u) | uint(_972);
        float _984 = _447 * _974;
        float _985 = _488 + _962;
        float _988 = _447 * _979;
        float _990 = (-0.0f) - _953;
        float _991 = _984 * _963;
        float _992 = _991 + _990;
        float _993 = (-0.0f) - _947;
        float _994 = _984 * _981;
        float _995 = _994 + _993;
        float _999 = _988 * _976;
        float _1000 = _999 + _993;
        float _1002 = (-0.0f) - _965;
        float _1003 = _984 * _967;
        float _1004 = _1003 + _1002;
        float _1005 = _988 * _966;
        float _1006 = _1005 + _990;
        float _1007 = _988 * _985;
        float _1008 = _1007 + _1002;
        float _1009 = _992 * _1000;
        float _1011 = 0.00024420025874860584735870361328125f * float(4095u & _983);
        float _1012 = _1004 * _1006;
        float _1013 = _995 * _1008;
        float _1014 = (-0.0f) - _1009;
        float _1015 = _995 * _1006;
        float _1016 = _1015 + _1014;
        float _1017 = 0.00024420025874860584735870361328125f * float((((uint(_975) << 16u) | _983) >> 12u) & 4095u);
        float _1018 = _1011 * 2.0f;
        float _1019 = _1018 + (-1.0f);
        float _1020 = (-0.0f) - _1012;
        float _1021 = _992 * _1008;
        float _1022 = _1021 + _1020;
        float _1023 = (-0.0f) - _1013;
        float _1024 = _1004 * _1000;
        float _1025 = _1024 + _1023;
        float _1026 = _1016 * _1016;
        float _1027 = _1017 * 2.0f;
        float _1028 = _1027 + (-1.0f);
        float _1030 = 1.0f - abs(_1019);
        uint _1031 = 128u & _819;
        float _1032 = _1022 * _1022;
        float _1033 = _1032 + _1026;
        float _1036 = _1030 - abs(_1028);
        float _1038 = _1025 * _1025;
        float _1039 = _1038 + _1033;
        float _1040 = (-0.0f) - _1036;
        float _1046 = clamp(((asuint(_1040) & 2147483647u) == 0u) ? _1040 : max(_1040, _1040), 0.0f, 1.0f);
        float _1047 = rsqrt(_1039);
        float _1048 = (-0.0f) - _1046;
        float _1054 = _1047 * _1016;
        float _1055 = _1047 * _1022;
        float _1056 = _1047 * _1025;
        float _1057 = 1.0f - _926;
        uint _1058 = asuint(_1057);
        float _1060 = _1028 + ((0.0f <= _1028) ? _1048 : _1046);
        uint _1061 = asuint(_1060);
        float _1062 = asfloat((_863 != _878) ? 3212836864u : 1065353216u);
        float _1063 = _1062 * _1054;
        float _1064 = _1062 * _1055;
        float _1065 = _1062 * _1056;
        float _1066 = _1019 + ((0.0f <= _1019) ? _1048 : _1046);
        float _1067 = _1060 * _1060;
        float _1068 = _1063 * _1063;
        uint _1069 = 7u & _558;
        uint _1070 = asuint(_964);
        float _1071 = _1066 * _1066;
        float _1072 = _1071 + _1067;
        float _1073 = _1064 * _1064;
        float _1074 = _1073 + _1068;
        bool _1075 = 4u == _1069;
        float _1076 = _1036 * _1036;
        float _1077 = _1076 + _1072;
        float _1078 = _1065 * _1065;
        float _1079 = _1078 + _1074;
        float _1080 = rsqrt(_1077);
        uint _1081 = asuint(_946);
        float _1082 = rsqrt(_1079);
        float _1084 = _1066 * _1080;
        uint _1085 = asuint(_1084);
        float _1086 = _1060 * _1080;
        uint _1087 = asuint(_1086);
        float _1088 = _1036 * _1080;
        uint _1089 = asuint(_1088);
        float _1090 = _1082 * _1064;
        uint _1091 = asuint(_1090);
        float _1092 = _1082 * _1063;
        uint _1093 = asuint(_1092);
        float _1094 = _1082 * _1065;
        uint _1095 = asuint(_1094);
        bool _1096 = 0u == _1031;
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
        uint _1841;
        uint _1842;
        if (_1096)
        {
            uint _1097 = 9216u & _819;
            bool _1099 = 0u == _1097;
            uint _1267;
            uint _1268;
            uint _1269;
            uint _1270;
            uint _1271;
            if (_1099)
            {
                uint _1100 = 5u & _819;
                bool _1101 = 5u == _1100;
                uint _1102 = _1101 ? _819 : _1061;
                uint _1103 = _1101 ? 0u : _1097;
                uint _1104 = _1101 ? 0u : _1100;
                uint _25145;
                uint _25149;
                uint _25153;
                uint _25157;
                uint _25161;
                if (_1101)
                {
                    _25145 = _1104;
                    _25149 = _637;
                    _25153 = _1104;
                    _25157 = _1103;
                    _25161 = _1102;
                }
                else
                {
                    uint _1105 = 32769u & _819;
                    bool _1106 = 32769u == _1105;
                    uint _1107 = _1106 ? _819 : _1102;
                    uint _1108 = _1106 ? 0u : _1103;
                    uint _1109 = _1106 ? 0u : _1105;
                    uint _25144;
                    uint _25148;
                    uint _25152;
                    uint _25156;
                    uint _25160;
                    if (_1106)
                    {
                        _25144 = _1109;
                        _25148 = _637;
                        _25152 = _1109;
                        _25156 = _1108;
                        _25160 = _1107;
                    }
                    else
                    {
                        uint _1110 = 3u & _819;
                        bool _1111 = 3u == _1110;
                        uint _1112 = _1111 ? _819 : _1107;
                        uint _1113 = _1111 ? 0u : _1108;
                        uint _1114 = _1111 ? 0u : _1110;
                        uint _25143;
                        uint _25147;
                        uint _25151;
                        uint _25155;
                        uint _25159;
                        if (_1111)
                        {
                            _25143 = _1114;
                            _25147 = _637;
                            _25151 = _1114;
                            _25155 = _1113;
                            _25159 = _1112;
                        }
                        else
                        {
                            uint _1115 = 4097u & _819;
                            bool _1116 = 4097u == _1115;
                            uint _1117 = _1116 ? _819 : _1112;
                            uint _1118 = _1116 ? 0u : _1113;
                            uint _1119 = _1116 ? 0u : _1115;
                            uint _25142;
                            uint _25146;
                            uint _25150;
                            uint _25154;
                            uint _25158;
                            if (_1116)
                            {
                                _25142 = _1119;
                                _25146 = _637;
                                _25150 = _1119;
                                _25154 = _1118;
                                _25158 = _1117;
                            }
                            else
                            {
                                bool _1121 = 12u == (12u & _819);
                                uint _1167;
                                uint _1168;
                                uint _1169;
                                if (_1121)
                                {
                                    bool _1123 = 0u == (32u & _819);
                                    uint _1124 = _1123 ? 0u : _1118;
                                    uint _1162;
                                    uint _1163;
                                    if (_1123)
                                    {
                                        _1162 = _637;
                                        _1163 = _1124;
                                    }
                                    else
                                    {
                                        float _1125 = 255.0f * _673;
                                        float _1126 = 255.0f * _675;
                                        uint _1128 = uint(_1126);
                                        bool _1131 = 32767u < ((_1128 << 8u) + uint(_1125));
                                        uint _1147;
                                        if (_1131)
                                        {
                                            uint _1138 = min(asuint(asfloat(_54.Load<uint>((_356 >> 2u) * 4 + 0))), 999999u);
                                            _1147 = asuint(asfloat(heap_srv_raw(_1138).Load<uint>(shifted(_1138, (min(1504u, 2147483584u) >> 2u) * 4 + 0))));
                                        }
                                        else
                                        {
                                            _1147 = _1124;
                                        }
                                        uint _25178;
                                        uint _25179;
                                        if (_1131)
                                        {
                                            _25178 = _1128;
                                            _25179 = _1147;
                                        }
                                        else
                                        {
                                            uint _1153 = min(asuint(asfloat(_54.Load<uint>((_356 >> 2u) * 4 + 0))), 999999u);
                                            _25178 = _1128;
                                            _25179 = asuint(asfloat(heap_srv_raw(_1153).Load<uint>(shifted(_1153, (min(1508u, 2147483584u) >> 2u) * 4 + 0))));
                                        }
                                        _1162 = _25178;
                                        _1163 = _25179;
                                    }
                                    _1167 = _1162;
                                    _1168 = _1163;
                                    _1169 = (0.0f < _638) ? (16u | _819) : _819;
                                }
                                else
                                {
                                    _1167 = _637;
                                    _1168 = _1118;
                                    _1169 = _1117;
                                }
                                uint _1259;
                                uint _1260;
                                uint _1261;
                                uint _1262;
                                if (_1121)
                                {
                                    _1259 = _1167;
                                    _1260 = _639;
                                    _1261 = _1168;
                                    _1262 = _1169;
                                }
                                else
                                {
                                    uint _1170 = 10u & _819;
                                    bool _1171 = 10u == _1170;
                                    uint _1172 = 16u | _819;
                                    bool _1174 = 0.0f < _638;
                                    uint _25162;
                                    uint _25163;
                                    uint _25165;
                                    if (_1171)
                                    {
                                        _25162 = _1167;
                                        _25163 = _639;
                                        _25165 = _1171 ? ((_1171 && _1174) ? (_1171 ? _1172 : _1170) : _819) : _1169;
                                    }
                                    else
                                    {
                                        uint _1178 = 32832u & _819;
                                        uint _1253;
                                        uint _1254;
                                        uint _1255;
                                        if (32832u != _1178)
                                        {
                                            uint _1180 = 4096u & _819;
                                            bool _1181 = 0u == _1180;
                                            uint _1227;
                                            uint _1228;
                                            uint _1229;
                                            if (_1181)
                                            {
                                                uint _1182 = 16u & _819;
                                                bool _1183 = 0u == _1182;
                                                uint _1203;
                                                uint _1204;
                                                uint _1205;
                                                if (_1183)
                                                {
                                                    uint _1184 = 16896u & _819;
                                                    uint _25175;
                                                    uint _25176;
                                                    uint _25177;
                                                    if (0u == _1184)
                                                    {
                                                        uint _1187 = 1u & _819;
                                                        bool _1188 = 0u == _1187;
                                                        uint _1190 = _1188 ? _1172 : _1184;
                                                        bool _1192 = _1188 && ((0u != _819) && _1174);
                                                        bool _1197 = !_1188;
                                                        _25175 = _1197 ? 0u : (_1188 ? (_1192 ? _639 : 0u) : _1187);
                                                        _25176 = _1190;
                                                        _25177 = _1197 ? _819 : (_1188 ? (_1192 ? _1190 : _819) : _819);
                                                    }
                                                    else
                                                    {
                                                        _25175 = 0u;
                                                        _25176 = _1184;
                                                        _25177 = _819;
                                                    }
                                                    _1203 = _25175;
                                                    _1204 = _25176;
                                                    _1205 = _25177;
                                                }
                                                else
                                                {
                                                    _1203 = _1182;
                                                    _1204 = _1178;
                                                    _1205 = _819;
                                                }
                                                uint _25172;
                                                uint _25173;
                                                uint _25174;
                                                if (_1183)
                                                {
                                                    _25172 = _1203;
                                                    _25173 = _1204;
                                                    _25174 = _1205;
                                                }
                                                else
                                                {
                                                    bool _1206 = 27u == _682;
                                                    float _1207 = 255.0f * _638;
                                                    float _1221 = 0.066666670143604278564453125f * asfloat(_1206 ? asuint(float((_1206 ? (((_1206 ? uint(asfloat(_1206 ? asuint(_1207) : _1203)) : _1203) >> 4u) & 15u) : _1203) & 255u)) : _1203);
                                                    _25172 = _1206 ? asuint(_1221) : _639;
                                                    _25173 = _1204;
                                                    _25174 = _819;
                                                }
                                                _1227 = _25172;
                                                _1228 = _25173;
                                                _1229 = _25174;
                                            }
                                            else
                                            {
                                                _1227 = _1180;
                                                _1228 = _1178;
                                                _1229 = _819;
                                            }
                                            uint _25167;
                                            uint _25169;
                                            uint _25171;
                                            if (_1181)
                                            {
                                                _25167 = _1227;
                                                _25169 = _1228;
                                                _25171 = _1229;
                                            }
                                            else
                                            {
                                                uint _1231 = 1u & (_819 >> 17u);
                                                uint _25166;
                                                uint _25168;
                                                uint _25170;
                                                if (1u == _1231)
                                                {
                                                    float _1233 = 255.0f * _638;
                                                    uint _1237 = uint((_638 == 0.0f) ? 0.0f : _1233);
                                                    bool _1239 = 1u == (1u & (_819 >> 4u));
                                                    float _1248 = 0.066666670143604278564453125f * asfloat(_1239 ? asuint(float((_1239 ? ((_1237 >> 4u) & 15u) : 0u) & 255u)) : 0u);
                                                    _25166 = _1239 ? asuint(_1248) : 0u;
                                                    _25168 = _1237;
                                                    _25170 = _819;
                                                }
                                                else
                                                {
                                                    _25166 = 0u;
                                                    _25168 = _1231;
                                                    _25170 = _819;
                                                }
                                                _25167 = _25166;
                                                _25169 = _25168;
                                                _25171 = _25170;
                                            }
                                            _1253 = _25167;
                                            _1254 = _25169;
                                            _1255 = _25171;
                                        }
                                        else
                                        {
                                            _1253 = 0u;
                                            _1254 = _1178;
                                            _1255 = _819;
                                        }
                                        _25162 = _1254;
                                        _25163 = _1253;
                                        _25165 = _1255;
                                    }
                                    _1259 = _25162;
                                    _1260 = _25163;
                                    _1261 = 0u;
                                    _1262 = _25165;
                                }
                                _25142 = _1260;
                                _25146 = _1259;
                                _25150 = _1260;
                                _25154 = _1261;
                                _25158 = _1262;
                            }
                            _25143 = _25142;
                            _25147 = _25146;
                            _25151 = _25150;
                            _25155 = _25154;
                            _25159 = _25158;
                        }
                        _25144 = _25143;
                        _25148 = _25147;
                        _25152 = _25151;
                        _25156 = _25155;
                        _25160 = _25159;
                    }
                    _25145 = _25144;
                    _25149 = _25148;
                    _25153 = _25152;
                    _25157 = _25156;
                    _25161 = _25160;
                }
                _1267 = _25145;
                _1268 = _25149;
                _1269 = _25153;
                _1270 = _25157;
                _1271 = _25161;
            }
            else
            {
                _1267 = _635;
                _1268 = _637;
                _1269 = _639;
                _1270 = _1097;
                _1271 = _1061;
            }
            uint _25090;
            uint _25091;
            uint _25092;
            uint _25093;
            uint _25094;
            uint _25095;
            uint _25096;
            uint _25097;
            uint _25098;
            uint _25099;
            if (_1099)
            {
                _25090 = _758;
                _25091 = _1271;
                _25092 = _750;
                _25093 = _746;
                _25094 = _742;
                _25095 = _1269;
                _25096 = _672;
                _25097 = _674;
                _25098 = _676;
                _25099 = _1270;
            }
            else
            {
                float _1286 = _518 * _551;
                float _1287 = _1286 + _549;
                uint _1288 = uint(_1287);
                uint _1297 = (1u << (_1288 & 31u)) & asuint(heap_buf(min(asuint(asfloat(_54.Load<uint>((min((((_119 + 416u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(min((_1288 >> 5u), 134217727u)).x);
                uint _1298 = 8192u & _819;
                bool _1300 = 0u != _1297;
                bool _1301 = 0u == _1298;
                uint _1703;
                uint _1704;
                uint _1705;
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
                if (_1301)
                {
                    uint _25113;
                    uint _25115;
                    uint _25116;
                    uint _25117;
                    uint _25118;
                    uint _25119;
                    uint _25120;
                    uint _25121;
                    uint _25122;
                    uint _25123;
                    uint _25124;
                    uint _25125;
                    uint _25126;
                    uint _25127;
                    uint _25128;
                    uint _25129;
                    if (1u == (1u & (_819 >> 10u)))
                    {
                        float _1305 = 255.0f * _650;
                        uint _1311 = min(asuint(asfloat(_54.Load<uint>((_356 >> 2u) * 4 + 0))), 999999u);
                        float _1321 = 255.0f * _669;
                        float _1322 = 255.0f * _671;
                        uint _1324 = uint(_1322);
                        uint _1330 = ((_1324 << 8u) & 1792u) | uint(_1321);
                        bool _1334 = 2047u != _1330;
                        uint _1512;
                        uint _1513;
                        uint _1514;
                        uint _1515;
                        uint _1516;
                        uint _1517;
                        uint _1518;
                        uint _1519;
                        uint _1520;
                        uint _1521;
                        uint _1522;
                        uint _1523;
                        if (_1334)
                        {
                            uint _1345 = min(asuint(asfloat(_54.Load<uint>((min((((_119 + 992u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
                            uint _1346 = _1330 * 32u;
                            uint _1349 = min(_1346, 2147483584u) >> 2u;
                            float3 _1360 = asfloat(uint3(heap_srv_raw(_1345).Load<uint>(shifted(_1345, _1349 * 4 + 0)), heap_srv_raw(_1345).Load<uint>(shifted(_1345, (_1349 + 1u) * 4 + 0)), heap_srv_raw(_1345).Load<uint>(shifted(_1345, (_1349 + 2u) * 4 + 0))));
                            float _1361 = _1360.x;
                            float _1362 = _1360.y;
                            float _1363 = _1360.z;
                            uint _1366 = min((_1346 + 12u), 2147483584u) >> 2u;
                            float3 _1376 = asfloat(uint3(heap_srv_raw(_1345).Load<uint>(shifted(_1345, _1366 * 4 + 0)), heap_srv_raw(_1345).Load<uint>(shifted(_1345, (_1366 + 1u) * 4 + 0)), heap_srv_raw(_1345).Load<uint>(shifted(_1345, (_1366 + 2u) * 4 + 0))));
                            float _1377 = _1376.x;
                            uint _1378 = asuint(_1377);
                            float _1379 = _1376.y;
                            uint _1380 = asuint(_1379);
                            float _1381 = _1376.z;
                            uint _1382 = asuint(_1381);
                            float _1383 = _1362 * _1379;
                            float _1384 = _1361 * _1377;
                            float _1385 = _1384 + _1383;
                            float _1386 = _1363 * _1381;
                            float _1387 = _1386 + _1385;
                            float _1388 = (-0.0f) - _1379;
                            float _1389 = _1388 * _1387;
                            float _1390 = _1389 + _1362;
                            float _1391 = (-0.0f) - _1377;
                            float _1392 = _1391 * _1387;
                            float _1393 = _1392 + _1361;
                            float _1394 = (-0.0f) - _1381;
                            float _1395 = _1394 * _1387;
                            float _1396 = _1395 + _1363;
                            float _1397 = _1390 * _1390;
                            float _1398 = _1393 * _1393;
                            float _1399 = _1398 + _1397;
                            float _1400 = _1396 * _1396;
                            float _1401 = _1400 + _1399;
                            float _1402 = rsqrt(_1401);
                            float _1403 = _1393 * _1402;
                            uint _1404 = asuint(_1403);
                            float _1405 = _1390 * _1402;
                            uint _1406 = asuint(_1405);
                            float _1407 = _1396 * _1402;
                            uint _1408 = asuint(_1407);
                            float _1409 = _1361 * _1381;
                            float _1410 = _1363 * _1379;
                            float _1411 = (-0.0f) - _1409;
                            float _1412 = _1363 * _1377;
                            float _1413 = _1412 + _1411;
                            float _1414 = (-0.0f) - _1410;
                            float _1415 = _1362 * _1381;
                            float _1416 = _1415 + _1414;
                            float _1417 = _1362 * _1377;
                            float _1418 = _1413 * _1413;
                            float _1419 = (-0.0f) - _1417;
                            float _1420 = _1361 * _1379;
                            float _1421 = _1420 + _1419;
                            float _1422 = _1416 * _1416;
                            float _1423 = _1422 + _1418;
                            float _1424 = _1421 * _1421;
                            float _1425 = _1424 + _1423;
                            float _1426 = rsqrt(_1425);
                            float _1427 = _1426 * _1416;
                            uint _1428 = asuint(_1427);
                            float _1429 = _1426 * _1413;
                            uint _1430 = asuint(_1429);
                            float _1431 = _1426 * _1421;
                            uint _1432 = asuint(_1431);
                            uint _25130;
                            uint _25131;
                            uint _25132;
                            uint _25133;
                            uint _25134;
                            uint _25135;
                            uint _25136;
                            uint _25137;
                            uint _25138;
                            uint _25139;
                            uint _25140;
                            uint _25141;
                            if (1.0f > _673)
                            {
                                uint4 _1448 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((min((((_119 + 5568u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 3u));
                                float _1464 = 1.0f - _673;
                                float _1465 = asfloat(_1448.w);
                                float _1467 = _1465 * asfloat(_1267);
                                float _1469 = _1465 * asfloat(_1268);
                                float4 _1473 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_119 + 1472u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).SampleLevel(_74, float2(_1467, _1469), 0.0f);
                                float _1478 = _1473.y * 2.0f;
                                float _1479 = _1478 + (-1.0f);
                                float _1480 = _1473.x * 2.0f;
                                float _1481 = _1480 + (-1.0f);
                                float _1482 = asfloat(_1448.z);
                                float _1483 = _1482 * _1479;
                                float _1484 = _1482 * _1481;
                                float _1485 = _1429 * _1483;
                                float _1486 = _1427 * _1483;
                                float _1487 = _1431 * _1483;
                                float _1488 = _1405 * _1484;
                                float _1489 = _1488 + _1485;
                                float _1490 = _1403 * _1484;
                                float _1491 = _1490 + _1486;
                                float _1492 = _1407 * _1484;
                                float _1493 = _1492 + _1487;
                                float _1494 = _1464 * _1489;
                                float _1495 = _1494 + _745;
                                float _1496 = _1464 * _1491;
                                float _1497 = _1496 + _741;
                                float _1498 = _1464 * _1493;
                                float _1499 = _1498 + _749;
                                float _1500 = _1495 * _1495;
                                float _1501 = _1497 * _1497;
                                float _1502 = _1501 + _1500;
                                float _1503 = _1499 * _1499;
                                float _1504 = _1503 + _1502;
                                float _1505 = rsqrt(_1504);
                                float _1506 = _1505 * _1497;
                                float _1508 = _1505 * _1495;
                                float _1510 = _1505 * _1499;
                                _25130 = _1378;
                                _25131 = _1380;
                                _25132 = _1382;
                                _25133 = _1408;
                                _25134 = _1404;
                                _25135 = asuint(_1510);
                                _25136 = _1406;
                                _25137 = _1432;
                                _25138 = _1428;
                                _25139 = _1430;
                                _25140 = asuint(_1508);
                                _25141 = asuint(_1506);
                            }
                            else
                            {
                                _25130 = _1378;
                                _25131 = _1380;
                                _25132 = _1382;
                                _25133 = _1408;
                                _25134 = _1404;
                                _25135 = _750;
                                _25136 = _1406;
                                _25137 = _1432;
                                _25138 = _1428;
                                _25139 = _1430;
                                _25140 = _746;
                                _25141 = _742;
                            }
                            _1512 = _25130;
                            _1513 = _25131;
                            _1514 = _25132;
                            _1515 = _25133;
                            _1516 = _25134;
                            _1517 = _25135;
                            _1518 = _25136;
                            _1519 = _25137;
                            _1520 = _25138;
                            _1521 = _25139;
                            _1522 = _25140;
                            _1523 = _25141;
                        }
                        else
                        {
                            _1512 = 0u;
                            _1513 = 0u;
                            _1514 = 1065353216u;
                            _1515 = 0u;
                            _1516 = 1065353216u;
                            _1517 = _750;
                            _1518 = 0u;
                            _1519 = 0u;
                            _1520 = 0u;
                            _1521 = 1065353216u;
                            _1522 = _746;
                            _1523 = _742;
                        }
                        float _1524 = asfloat(_1523);
                        float _1525 = _1084 - _1524;
                        float _1526 = asfloat(_1522);
                        float _1527 = _1086 - _1526;
                        float _1528 = asfloat(_1517);
                        float _1529 = _1088 - _1528;
                        float _1530 = asfloat((0u == (8u & _1324)) ? _674 : 0u);
                        float _1533 = _1057 * _1525;
                        float _1534 = _1533 + _1524;
                        float _1535 = _1057 * _1527;
                        float _1536 = _1535 + _1526;
                        float _1537 = _1057 * _1529;
                        float _1538 = _1537 + _1528;
                        float _1539 = _1536 * _1536;
                        float _1540 = _1534 * _1534;
                        float _1541 = _1540 + _1539;
                        float _1542 = _1538 * _1538;
                        float _1543 = _1542 + _1541;
                        float _1545 = rsqrt(_1543);
                        float _1546 = _1534 * _1545;
                        float _1548 = _1536 * _1545;
                        float _1550 = _1538 * _1545;
                        uint _1679;
                        uint _1680;
                        uint _1681;
                        uint _1682;
                        uint _1683;
                        uint _1684;
                        uint _1685;
                        uint _1686;
                        if ((0.01960784383118152618408203125f < _1530) ? (!_1334) : true)
                        {
                            _1679 = _1513;
                            _1680 = asuint(_1543);
                            _1681 = _1330;
                            _1682 = _1516;
                            _1683 = 1u | _819;
                            _1684 = _742;
                            _1685 = _746;
                            _1686 = _750;
                        }
                        else
                        {
                            float _1557 = asfloat(_1268) * 2.0f;
                            float _1558 = _1557 + (-1.0f);
                            float _1560 = asfloat(_1267) * 2.0f;
                            float _1561 = _1560 + (-1.0f);
                            uint4 _1575 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((min((((_119 + 5568u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 5u));
                            float _1580 = _1558 * asfloat(_1521);
                            float _1581 = _1558 * _1558;
                            float _1583 = _1558 * asfloat(_1520);
                            float _1585 = _1558 * asfloat(_1519);
                            float _1587 = _1561 * asfloat(_1518);
                            float _1588 = _1587 + _1580;
                            float _1589 = _1561 * _1561;
                            float _1590 = _1589 + _1581;
                            float _1592 = _1561 * asfloat(_1516);
                            float _1593 = _1592 + _1583;
                            float _1595 = _1561 * asfloat(_1515);
                            float _1596 = _1595 + _1585;
                            float _1597 = _1588 * _1588;
                            float _1599 = _1593 * _1593;
                            float _1600 = _1599 + _1597;
                            float _1601 = _1596 * _1596;
                            float _1602 = _1601 + _1600;
                            float _1605 = sqrt(_1590) * asfloat(_1575.x);
                            float _1609 = (-0.0f) - rsqrt(_1602);
                            float _1610 = asfloat(_1513);
                            float _1611 = (-0.0f) - _1610;
                            float _1612 = _1588 * _1609;
                            float _1613 = _1612 + _1611;
                            float _1614 = asfloat(_1512);
                            float _1615 = (-0.0f) - _1614;
                            float _1616 = _1593 * _1609;
                            float _1617 = _1616 + _1615;
                            float _1618 = asfloat(_1514);
                            float _1619 = (-0.0f) - _1618;
                            float _1620 = _1596 * _1609;
                            float _1621 = _1620 + _1619;
                            float _1625 = asfloat(_1575.z) * log2(clamp(_1605, 0.0f, 1.0f));
                            float _1626 = asfloat(_1575.y);
                            float _1627 = _1626 * _1613;
                            float _1628 = _1627 + _1610;
                            float _1629 = _1626 * _1617;
                            float _1630 = _1629 + _1614;
                            float _1631 = _1626 * _1621;
                            float _1632 = _1631 + _1618;
                            float _1633 = exp2(_1625);
                            float _1634 = _1610 - _1628;
                            float _1635 = _1614 - _1630;
                            float _1636 = _1618 - _1632;
                            float _1637 = _1634 * _1633;
                            float _1638 = _1637 + _1628;
                            float _1639 = _1635 * _1633;
                            float _1640 = _1639 + _1630;
                            float _1641 = _1636 * _1633;
                            float _1642 = _1641 + _1632;
                            float _1643 = _1638 * _1638;
                            float _1644 = _1640 * _1640;
                            float _1645 = _1644 + _1643;
                            float _1646 = _1642 * _1642;
                            float _1647 = _1646 + _1645;
                            float _1648 = rsqrt(_1647);
                            float _1649 = (-0.0f) - _745;
                            float _1650 = _1638 * _1648;
                            float _1651 = _1650 + _1649;
                            float _1652 = (-0.0f) - _741;
                            float _1653 = _1640 * _1648;
                            float _1654 = _1653 + _1652;
                            float _1655 = (-0.0f) - _749;
                            float _1656 = _1642 * _1648;
                            float _1657 = _1656 + _1655;
                            float _1658 = _1530 * _1651;
                            float _1659 = _1658 + _745;
                            float _1660 = _1530 * _1654;
                            float _1661 = _1660 + _741;
                            float _1662 = _1659 * _1659;
                            float _1663 = _1530 * _1657;
                            float _1664 = _1663 + _749;
                            float _1666 = _1661 * _1661;
                            float _1667 = _1666 + _1662;
                            float _1668 = _1664 * _1664;
                            float _1669 = _1668 + _1667;
                            float _1671 = rsqrt(_1669);
                            float _1673 = _1671 * _1661;
                            float _1675 = _1671 * _1659;
                            float _1677 = _1671 * _1664;
                            _1679 = asuint(_1664);
                            _1680 = asuint(_1671);
                            _1681 = asuint(_1669);
                            _1682 = asuint(_1602);
                            _1683 = 2053u | _819;
                            _1684 = asuint(_1673);
                            _1685 = asuint(_1675);
                            _1686 = asuint(_1677);
                        }
                        _25113 = 0u;
                        _25115 = _1679;
                        _25116 = _1514;
                        _25117 = _1680;
                        _25118 = _1681;
                        _25119 = asuint(asfloat(heap_srv_raw(_1311).Load<uint>(shifted(_1311, (min(1500u, 2147483584u) >> 2u) * 4 + 0))));
                        _25120 = _1682;
                        _25121 = asuint(_1546);
                        _25122 = asuint(_1548);
                        _25123 = asuint(_1550);
                        _25124 = (uint(_1305) >> 6u) & 1u;
                        _25125 = _1683;
                        _25126 = _1058;
                        _25127 = _1684;
                        _25128 = _1685;
                        _25129 = _1686;
                    }
                    else
                    {
                        _25113 = _758;
                        _25115 = _670;
                        _25116 = _672;
                        _25117 = _674;
                        _25118 = _676;
                        _25119 = 0u;
                        _25120 = _651;
                        _25121 = _1085;
                        _25122 = _1087;
                        _25123 = _1089;
                        _25124 = 0u;
                        _25125 = _819;
                        _25126 = 0u;
                        _25127 = _742;
                        _25128 = _746;
                        _25129 = _750;
                    }
                    _1703 = _25113;
                    _1704 = 0u;
                    _1705 = _25115;
                    _1706 = _25116;
                    _1707 = _25117;
                    _1708 = _25118;
                    _1709 = _25119;
                    _1710 = _25120;
                    _1711 = _25121;
                    _1712 = _25122;
                    _1713 = _25123;
                    _1714 = _25124;
                    _1715 = _25125;
                    _1716 = _25126;
                    _1717 = _25127;
                    _1718 = _25128;
                    _1719 = _25129;
                }
                else
                {
                    _1703 = _758;
                    _1704 = _1298;
                    _1705 = _670;
                    _1706 = _672;
                    _1707 = _674;
                    _1708 = _676;
                    _1709 = _1270;
                    _1710 = _651;
                    _1711 = _1085;
                    _1712 = _1087;
                    _1713 = _1089;
                    _1714 = asuint(_1036);
                    _1715 = _1271;
                    _1716 = asuint(_1082);
                    _1717 = _1031;
                    _1718 = asuint(_995);
                    _1719 = asuint(_959);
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
                if (_1301)
                {
                    _1769 = _1703;
                    _1770 = _1704;
                    _1771 = _1709;
                    _1772 = _1711;
                    _1773 = _1712;
                    _1774 = _1713;
                    _1775 = _1714;
                    _1776 = _1715;
                    _1777 = _1716;
                    _1778 = _1717;
                    _1779 = _1718;
                    _1780 = _1719;
                }
                else
                {
                    float _1721 = 255.0f * asfloat(_1705);
                    uint _1722 = 16u | _819;
                    uint _1723 = uint(_1721);
                    uint _1725 = 127u & _1723;
                    uint _1728 = (_1723 & 128u) | _1297;
                    bool _1729 = 0u != _1728;
                    float _1731 = 255.0f * asfloat(_1710);
                    uint _1739 = _1729 ? (((_1729 ? uint(asfloat(_1729 ? asuint(_1731) : _1728)) : _1728) >> 6u) & 1u) : 0u;
                    uint _25102;
                    uint _25103;
                    uint _25104;
                    uint _25105;
                    uint _25106;
                    uint _25107;
                    uint _25108;
                    uint _25109;
                    uint _25110;
                    uint _25111;
                    uint _25112;
                    if (_1300)
                    {
                        float _1741 = asfloat(_1712) - _745;
                        float _1743 = asfloat(_1711) - _741;
                        float _1745 = asfloat(_1713) - _749;
                        float _1746 = asfloat(_1300 ? _1058 : 0u);
                        float _1747 = _1741 * _1746;
                        float _1748 = _1747 + _745;
                        float _1749 = _1743 * _1746;
                        float _1750 = _1749 + _741;
                        float _1751 = _1745 * _1746;
                        float _1752 = _1751 + _749;
                        float _1753 = _1748 * _1748;
                        float _1754 = _1750 * _1750;
                        float _1755 = _1754 + _1753;
                        float _1756 = _1752 * _1752;
                        float _1757 = _1756 + _1755;
                        float _1758 = rsqrt(_1757);
                        float _1759 = _1750 * _1758;
                        float _1761 = _1748 * _1758;
                        float _1763 = _1752 * _1758;
                        _25102 = _1708;
                        _25103 = _1725;
                        _25104 = asuint(_1759);
                        _25105 = asuint(_1761);
                        _25106 = asuint(_1763);
                        _25107 = _1739;
                        _25108 = _1722;
                        _25109 = _1058;
                        _25110 = _742;
                        _25111 = _746;
                        _25112 = _750;
                    }
                    else
                    {
                        _25102 = _1708;
                        _25103 = _1725;
                        _25104 = _1711;
                        _25105 = _1712;
                        _25106 = _1713;
                        _25107 = _1739;
                        _25108 = _1722;
                        _25109 = 0u;
                        _25110 = _742;
                        _25111 = _746;
                        _25112 = _750;
                    }
                    _1769 = 0u;
                    _1770 = _25102;
                    _1771 = _25103;
                    _1772 = _25104;
                    _1773 = _25105;
                    _1774 = _25106;
                    _1775 = _25107;
                    _1776 = _25108;
                    _1777 = _25109;
                    _1778 = _25110;
                    _1779 = _25111;
                    _1780 = _25112;
                }
                uint _1816;
                uint _1817;
                uint _1818;
                uint _1819;
                if ((0u == _1775) || (0u == ((_1776 & 1024u) | _1297)))
                {
                    _1816 = _1708;
                    _1817 = _1778;
                    _1818 = _1779;
                    _1819 = _1780;
                }
                else
                {
                    float _1788 = asfloat(_1779);
                    float _1789 = asfloat(_1773) - _1788;
                    float _1791 = asfloat(_1778);
                    float _1792 = asfloat(_1772) - _1791;
                    float _1794 = asfloat(_1780);
                    float _1795 = asfloat(_1774) - _1794;
                    float _1796 = asfloat(_1777);
                    float _1797 = _1789 * _1796;
                    float _1798 = _1797 + _1788;
                    float _1799 = _1792 * _1796;
                    float _1800 = _1799 + _1791;
                    float _1801 = _1795 * _1796;
                    float _1802 = _1801 + _1794;
                    float _1803 = _1798 * _1798;
                    float _1804 = _1800 * _1800;
                    float _1805 = _1804 + _1803;
                    float _1806 = _1802 * _1802;
                    float _1807 = _1806 + _1805;
                    float _1809 = rsqrt(_1807);
                    float _1810 = _1800 * _1809;
                    float _1812 = _1798 * _1809;
                    float _1814 = _1802 * _1809;
                    _1816 = asuint(_1807);
                    _1817 = asuint(_1810);
                    _1818 = asuint(_1812);
                    _1819 = asuint(_1814);
                }
                _25090 = _1769;
                _25091 = _1776;
                _25092 = _1819;
                _25093 = _1818;
                _25094 = _1817;
                _25095 = _1770;
                _25096 = _1706;
                _25097 = _1707;
                _25098 = _1816;
                _25099 = _1771;
            }
            _1830 = 0u;
            _1831 = 0u;
            _1832 = _25090;
            _1833 = _25091;
            _1834 = _25092;
            _1835 = _25093;
            _1836 = _25094;
            _1837 = _25095;
            _1838 = _25096;
            _1839 = _25097;
            _1840 = _25098;
            _1841 = _25099;
            _1842 = 1065353216u;
        }
        else
        {
            _1830 = _635;
            _1831 = _639;
            _1832 = _758;
            _1833 = _819;
            _1834 = _750;
            _1835 = _746;
            _1836 = _742;
            _1837 = _639;
            _1838 = _672;
            _1839 = _674;
            _1840 = _676;
            _1841 = asuint(_926);
            _1842 = _651;
        }
        uint _1880;
        uint _1881;
        uint _1882;
        uint _1883;
        uint _1884;
        if (_1096)
        {
            _1880 = _1830;
            _1881 = _1831;
            _1882 = _1838;
            _1883 = _1841;
            _1884 = _1842;
        }
        else
        {
            float _1844 = asfloat(_1839) * 2.0f;
            float _1845 = _1844 + (-1.0f);
            float _1847 = asfloat(_1840) * 2.0f;
            float _1848 = _1847 + (-1.0f);
            float _1850 = 1.0f - abs(_1845);
            float _1853 = _1850 - abs(_1848);
            float _1854 = (-0.0f) - _1853;
            float _1860 = clamp(((asuint(_1854) & 2147483647u) == 0u) ? _1854 : max(_1854, _1854), 0.0f, 1.0f);
            float _1861 = (-0.0f) - _1860;
            float _1864 = _1848 + ((0.0f <= _1848) ? _1861 : _1860);
            float _1866 = _1845 + ((0.0f <= _1845) ? _1861 : _1860);
            float _1867 = _1864 * _1864;
            float _1868 = _1866 * _1866;
            float _1869 = _1868 + _1867;
            float _1870 = _1853 * _1853;
            float _1871 = _1870 + _1869;
            float _1872 = rsqrt(_1871);
            float _1874 = _1866 * _1872;
            float _1876 = _1864 * _1872;
            float _1878 = _1853 * _1872;
            _1880 = asuint(_1876);
            _1881 = asuint(_1874);
            _1882 = asuint(_1872);
            _1883 = 0u;
            _1884 = asuint(_1878);
        }
        uint _1890 = min(asuint(asfloat(_54.Load<uint>((_180 >> 2u) * 4 + 0))), 999999u);
        float _1896 = asfloat(heap_srv_raw(_1890).Load<uint>(shifted(_1890, (min(_209, 2147483584u) >> 2u) * 4 + 0)));
        float _1902 = asfloat(heap_srv_raw(_1890).Load<uint>(shifted(_1890, (min((_209 + 4u), 2147483584u) >> 2u) * 4 + 0)));
        float _1908 = asfloat(heap_srv_raw(_1890).Load<uint>(shifted(_1890, (min((_209 + 8u), 2147483584u) >> 2u) * 4 + 0)));
        bool _1910 = 5u == _1069;
        bool _1914 = _1910 || (0u == (128u & _1833));
        uint _1916 = _1914 ? _1835 : _1880;
        uint _15424;
        uint _15425;
        uint _15426;
        uint _15427;
        uint _15428;
        uint _15429;
        uint _15430;
        uint _15431;
        uint _15432;
        uint _15433;
        uint _15434;
        uint _15435;
        uint _15436;
        uint _15437;
        if ((_518 <= _549) || (_524 <= _551))
        {
            _15424 = asuint(_549);
            _15425 = asuint(_551);
            _15426 = _1880;
            _15427 = 3296329728u;
            _15428 = 0u;
            _15429 = _1835;
            _15430 = _1882;
            _15431 = _1916;
            _15432 = 0u;
            _15433 = _1091;
            _15434 = _1095;
            _15435 = _1093;
            _15436 = _1081;
            _15437 = _1070;
        }
        else
        {
            uint _1919 = _209 + 104u;
            uint _1926 = min(asuint(asfloat(_54.Load<uint>((_180 >> 2u) * 4 + 0))), 999999u);
            uint _1940 = asuint(asfloat(heap_srv_raw(_1926).Load<uint>(shifted(_1926, (min((_1919 + 4u), 2147483584u) >> 2u) * 4 + 0))));
            float _1941 = _1908 - _952;
            float _1943 = _1902 - _964;
            float _1945 = _1896 - _946;
            uint _24248;
            uint _24256;
            uint _24264;
            uint _24272;
            uint _24280;
            uint _24288;
            uint _24296;
            uint _24304;
            uint _24312;
            uint _24320;
            uint _24328;
            uint _24336;
            uint _24344;
            uint _24352;
            if (((_1940 >> 21u) & 1u) == 0u)
            {
                _24248 = asuint(_1941);
                _24256 = asuint(_1945);
                _24264 = asuint(_1943);
                _24272 = 3296329728u;
                _24280 = 1065353216u;
                _24288 = _1835;
                _24296 = _1882;
                _24304 = _1916;
                _24312 = 0u;
                _24320 = _1091;
                _24328 = _1095;
                _24336 = _1093;
                _24344 = _1081;
                _24352 = _1070;
            }
            else
            {
                uint _1950 = _209 + 20u;
                uint _1956 = min(asuint(asfloat(_54.Load<uint>((_180 >> 2u) * 4 + 0))), 999999u);
                uint _1963 = asuint(asfloat(heap_srv_raw(_1956).Load<uint>(shifted(_1956, (min(_1950, 2147483584u) >> 2u) * 4 + 0))));
                uint _1970 = asuint(asfloat(heap_srv_raw(_1956).Load<uint>(shifted(_1956, (min((_1950 + 4u), 2147483584u) >> 2u) * 4 + 0))));
                uint _24247;
                uint _24255;
                uint _24263;
                uint _24271;
                uint _24279;
                uint _24287;
                uint _24295;
                uint _24303;
                uint _24311;
                uint _24319;
                uint _24327;
                uint _24335;
                uint _24343;
                uint _24351;
                if ((_1970 & 268435456u) == 0u)
                {
                    _24247 = 0u;
                    _24255 = 0u;
                    _24263 = 0u;
                    _24271 = 3296329728u;
                    _24279 = 1065353216u;
                    _24287 = _1835;
                    _24295 = _1882;
                    _24303 = _1916;
                    _24311 = 0u;
                    _24319 = _1091;
                    _24327 = _1095;
                    _24335 = _1093;
                    _24343 = _1081;
                    _24351 = _1070;
                }
                else
                {
                    uint _1994 = min((((_119 + 1344u) >> 5u) << 2u), 2147483584u);
                    uint _1996 = _209 + 32u;
                    uint _2009 = min(asuint(asfloat(_54.Load<uint>((_180 >> 2u) * 4 + 0))), 999999u);
                    uint _2016 = asuint(asfloat(heap_srv_raw(_2009).Load<uint>(shifted(_2009, (min(_1996, 2147483584u) >> 2u) * 4 + 0))));
                    uint _2023 = asuint(asfloat(heap_srv_raw(_2009).Load<uint>(shifted(_2009, (min((_1996 + 4u), 2147483584u) >> 2u) * 4 + 0))));
                    uint _2044 = min((((_119 + 224u) >> 5u) << 2u), 2147483584u);
                    uint _2055 = min(asuint(asfloat(_54.Load<uint>((min((((_119 + 320u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
                    uint _2066 = asuint(heap_buf(min(asuint(asfloat(_54.Load<uint>((min((((_119 + 1312u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(min((((127u & uint(_553)) | (114688u & (_309 << 11u))) | (16256u & (uint(_559) << 7u))), 134217727u)).x);
                    float _2067 = 0.5f * _938;
                    float2 _2071 = spvUnpackHalf2x16(asuint(asfloat(heap_srv_raw(_1926).Load<uint>(shifted(_1926, (min(_1919, 2147483584u) >> 2u) * 4 + 0)))) & 65535u);
                    float _2072 = _2071.x;
                    float _2073 = 0.004999999888241291046142578125f * _2067;
                    float _2075 = _2073 + 0.0f;
                    uint _2093 = asuint(asfloat(heap_srv_raw(_2009).Load<uint>(shifted(_2009, (min((_209 + 128u), 2147483584u) >> 2u) * 4 + 0))));
                    bool _2099 = 1u == (3u & _558);
                    float _2108 = 0.5f + float(_2066 & 255u);
                    float _2109 = 0.5f + float((_2066 >> 8u) & 255u);
                    float _2110 = 0.5f + float((_2066 >> 16u) & 255u);
                    float _2111 = 0.00390625f * _2108;
                    uint _2113 = asuint(_2111);
                    float _2114 = 0.00390625f * _2109;
                    float _2115 = 0.00390625f * _2110;
                    uint _2116 = _2099 ? 0u : asuint(_2075);
                    uint _2155;
                    if (65535u != _762)
                    {
                        uint _2125 = min(asuint(asfloat(_54.Load<uint>((_1994 >> 2u) * 4 + 0))), 999999u);
                        uint _2141 = min(asuint(asfloat(_54.Load<uint>((_2044 >> 2u) * 4 + 0))), 999999u);
                        float _2152 = 0.0039215688593685626983642578125f * float((asuint(asfloat(heap_srv_raw(_2141).Load<uint>(shifted(_2141, (min((((asuint(asfloat(heap_srv_raw(_2125).Load<uint>((min(((_762 * 48u) + 12u), 2147483584u) >> 2u) * 4 + 0))) >> 16u) * 32u) + 24u), 2147483584u) >> 2u) * 4 + 0)))) >> 24u) & 255u);
                        _2155 = asuint(_2152);
                    }
                    else
                    {
                        _2155 = 0u;
                    }
                    float _2159 = _1092 * asfloat(_1835);
                    float _2160 = asfloat(_1837);
                    float2 _2163 = spvUnpackHalf2x16(_2093 & 65535u);
                    float _2164 = _2163.x;
                    uint _2165 = asuint(_2164);
                    uint _2166 = ((_2023 << 5u) & 4292870144u) | (_1940 & 2097151u);
                    float _2169 = _1090 * asfloat(_1836);
                    float _2170 = _2169 + _2159;
                    float2 _2172 = spvUnpackHalf2x16(_2023 & 65535u);
                    float _2173 = _2172.x;
                    uint _2174 = asuint(_2173);
                    float _2183 = (((1008981770u | _2165) & 2147483647u) == 0u) ? asfloat(1008981770u & _2165) : max(0.00999999977648258209228515625f, _2164);
                    float _2186 = _1094 * asfloat(_1834);
                    float _2187 = _2186 + _2170;
                    uint _2188 = ((((_1940 >> 23u) & 1u) != 0u) ? 2147483648u : 0u) | ((asuint(asfloat(heap_srv_raw(_2009).Load<uint>(shifted(_2009, (min((_209 + 140u), 2147483584u) >> 2u) * 4 + 0)))) >> 3u) & 2097151u);
                    float _2189 = _2187 * _2187;
                    float _2197 = (-0.0f) - _2189;
                    float _2198 = _2197 * _2189;
                    float _2199 = _2198 + 1.0f;
                    float _2201 = asfloat(((0.0f < _2160) && ((0u == (3104u & _1833)) && (5u != _1069))) ? 1000593162u : 981668463u);
                    float _2202 = _2115 * _2201;
                    float _2203 = _2202 + _2201;
                    float _2204 = clamp(_2199, 0.0f, 1.0f) * _2203;
                    uint _2205 = asuint(_2204);
                    float _2213 = (((_2205 | _2116) & 2147483647u) == 0u) ? asfloat(_2205 & _2116) : max(_2204, asfloat(_2116));
                    float2 _2221 = spvUnpackHalf2x16((_2093 >> 16u) & 65535u);
                    float _2222 = _2221.x;
                    uint _2223 = asuint(_2222);
                    uint _2226 = 1028443341u | asuint(_2213);
                    float2 _2234 = spvUnpackHalf2x16((_1963 >> 16u) & 65535u);
                    float _2235 = _2234.x;
                    float _2238 = (((_2226 & 2147483647u) == 0u) ? asfloat(_2226) : min(0.0500000007450580596923828125f, _2213)) + asfloat(((1u == (1u & (_681 >> 7u))) ? _1075 : (_1075 && (75.0f < _938))) ? 1042200658u : 0u);
                    uint _2239 = asuint(_2238);
                    float2 _2241 = spvUnpackHalf2x16(_1970 & 65535u);
                    float _2242 = _2241.x;
                    float2 _2244 = spvUnpackHalf2x16((_2016 >> 16u) & 65535u);
                    float _2245 = _2244.x;
                    float _2252 = (((1008981770u | _2223) & 2147483647u) == 0u) ? asfloat(1008981770u & _2223) : max(0.00999999977648258209228515625f, _2222);
                    uint _2253 = _1970 >> 30u;
                    float _2263 = (((_2239 | _2155) & 2147483647u) == 0u) ? asfloat(_2239 & _2155) : max(_2238, asfloat(_2155));
                    uint _2264 = asuint(_2263);
                    float2 _2266 = spvUnpackHalf2x16(_1963 & 65535u);
                    float _2267 = _2266.x;
                    float _2268 = _2235 * _2235;
                    float _2269 = asfloat(_1914 ? _1836 : _1881);
                    float _2270 = _2269 * _2263;
                    float _2271 = _2270 + _947;
                    uint _2272 = asuint(_2271);
                    float _2273 = asfloat(_1916);
                    float _2274 = _2273 * _2263;
                    float _2275 = _2274 + _965;
                    uint _2276 = asuint(_2275);
                    float _2277 = _2267 * _2267;
                    float _2278 = _2277 + _2268;
                    float _2279 = asfloat(_1914 ? _1834 : _1884);
                    float _2280 = _2279 * _2263;
                    float _2281 = _2280 + _953;
                    uint _2282 = asuint(_2281);
                    float _2283 = _2242 * _2242;
                    float _2284 = _2283 + _2278;
                    float _2285 = rsqrt(_2284);
                    float _2286 = _2245 * _2245;
                    float _2287 = _2267 * _2285;
                    float2 _2289 = spvUnpackHalf2x16(_2016 & 65535u);
                    float _2290 = _2289.x;
                    float _2291 = _2242 * _2285;
                    float _2292 = _2235 * _2285;
                    float _2293 = _2290 * _2290;
                    float _2294 = _2293 + _2286;
                    float _2295 = _2173 * _2173;
                    float _2296 = _2295 + _2294;
                    float _2297 = rsqrt(_2296);
                    float _2298 = _2173 * _2297;
                    float _2299 = _2290 * _2297;
                    uint _2300 = asuint(_2299);
                    float _2301 = _2245 * _2297;
                    float _2302 = _2287 * _2298;
                    float _2303 = _2292 * _2299;
                    float _2304 = _2291 * _2301;
                    float _2305 = (-0.0f) - _2302;
                    float _2306 = _2291 * _2299;
                    float _2307 = _2306 + _2305;
                    float _2308 = (-0.0f) - _2303;
                    float _2309 = _2287 * _2301;
                    float _2310 = _2309 + _2308;
                    float _2311 = (-0.0f) - _2304;
                    float _2312 = _2292 * _2298;
                    float _2313 = _2312 + _2311;
                    uint _2753;
                    uint _2754;
                    uint _2755;
                    uint _2756;
                    uint _2757;
                    uint _2758;
                    uint _2759;
                    if (_2253 != 0u)
                    {
                        uint _25069;
                        uint _25072;
                        uint _25075;
                        uint _25078;
                        uint _25081;
                        uint _25084;
                        uint _25087;
                        if (_2253 != 3u)
                        {
                            uint _25068;
                            uint _25071;
                            uint _25074;
                            uint _25077;
                            uint _25080;
                            uint _25083;
                            uint _25086;
                            if (_2253 != 1u)
                            {
                                uint _25067;
                                uint _25070;
                                uint _25073;
                                uint _25076;
                                uint _25079;
                                uint _25082;
                                uint _25085;
                                if (_2253 != 2u)
                                {
                                    _25067 = 0u;
                                    _25070 = 0u;
                                    _25073 = 0u;
                                    _25076 = _1882;
                                    _25079 = _2300;
                                    _25082 = _1093;
                                    _25085 = _2113;
                                }
                                else
                                {
                                    float _2594 = 0.5f * _2252;
                                    float _2595 = (-0.0f) - _2594;
                                    float _2596 = _2595 * _2292;
                                    float _2597 = _2596 + _1902;
                                    float _2598 = _2595 * _2287;
                                    float _2599 = _2598 + _1896;
                                    float _2600 = _2595 * _2291;
                                    float _2601 = _2600 + _1908;
                                    float _2602 = _2597 - _2275;
                                    float _2603 = _2599 - _2271;
                                    float _2604 = _2601 - _2281;
                                    float _2606 = _2602 * _2602;
                                    float _2607 = _2292 * _2602;
                                    float _2608 = _2603 * _2603;
                                    float _2609 = _2608 + _2606;
                                    float _2610 = _2287 * _2603;
                                    float _2611 = _2610 + _2607;
                                    float _2612 = _2604 * _2604;
                                    float _2613 = _2612 + _2609;
                                    float _2614 = _2291 * _2604;
                                    float _2615 = _2614 + _2611;
                                    float _2617 = (-0.0f) - _2615;
                                    float _2618 = _2617 * _2615;
                                    float _2619 = _2618 + _2613;
                                    float _2620 = _2252 + _2615;
                                    float _2621 = rsqrt(_2619);
                                    float _2622 = _2620 * _2620;
                                    float _2623 = _2622 + _2619;
                                    float _2624 = _2615 * rsqrt(_2613);
                                    float _2626 = (-0.0f) - _2624;
                                    float _2627 = _2620 * rsqrt(_2623);
                                    float _2628 = _2627 + _2626;
                                    float _2629 = (-0.0f) - _2287;
                                    float _2630 = _2629 * _2615;
                                    float _2631 = _2630 + _2603;
                                    float _2632 = _2111 * _2628;
                                    float _2633 = _2632 + _2624;
                                    float _2634 = (-0.0f) - _2292;
                                    float _2635 = _2634 * _2615;
                                    float _2636 = _2635 + _2602;
                                    float _2637 = (-0.0f) - _2291;
                                    float _2638 = _2637 * _2615;
                                    float _2639 = _2638 + _2604;
                                    float _2640 = _2621 * _2631;
                                    float _2641 = (-0.0f) - _2633;
                                    float _2642 = _2641 * _2633;
                                    float _2643 = _2642 + 1.0f;
                                    float _2644 = _2621 * _2636;
                                    float _2645 = _2292 * _2633;
                                    float _2646 = _2287 * _2633;
                                    float _2647 = _2621 * _2639;
                                    float _2648 = sqrt(_2643);
                                    float _2649 = _2291 * _2633;
                                    float _2650 = _2644 * _2648;
                                    float _2651 = _2650 + _2645;
                                    float _2652 = _2640 * _2648;
                                    float _2653 = _2652 + _2646;
                                    float _2655 = _2647 * _2648;
                                    float _2656 = _2655 + _2649;
                                    float _2657 = _2651 * _2292;
                                    float _2658 = (-0.0f) - _2653;
                                    float _2659 = (-0.0f) - _2657;
                                    float _2660 = _2658 * _2287;
                                    float _2661 = _2660 + _2659;
                                    float _2662 = (-0.0f) - _2656;
                                    float _2663 = _2291 * _2662;
                                    float _2664 = _2663 + _2661;
                                    float _2665 = (-0.0f) - _2651;
                                    float _2666 = _2634 * _2664;
                                    float _2667 = _2666 + _2665;
                                    float _2668 = _2629 * _2664;
                                    float _2669 = _2668 + _2658;
                                    float _2670 = _2637 * _2664;
                                    float _2671 = _2670 + _2662;
                                    float _2672 = _2667 * _2667;
                                    float _2673 = _2669 * _2669;
                                    float _2674 = _2673 + _2672;
                                    float _2675 = _2671 * _2671;
                                    float _2676 = _2675 + _2674;
                                    float _2677 = rsqrt(_2676);
                                    float _2678 = _2677 * _2667;
                                    float _2679 = _2677 * _2669;
                                    float _2681 = _2677 * _2671;
                                    float _2682 = _2678 * _2651;
                                    float _2683 = _2679 * _2653;
                                    float _2684 = _2683 + _2682;
                                    float _2685 = _2681 * _2656;
                                    float _2686 = _2685 + _2684;
                                    bool _2688 = 9.9999997473787516355514526367188e-05f < abs(_2686);
                                    uint _2706;
                                    uint _2707;
                                    uint _2708;
                                    if (_2688)
                                    {
                                        float _2689 = _2183 * _2678;
                                        float _2690 = _2689 + _2602;
                                        float _2691 = _2183 * _2679;
                                        float _2692 = _2691 + _2603;
                                        float _2693 = _2183 * _2681;
                                        float _2694 = _2693 + _2604;
                                        float _2696 = 1.0f / _2686;
                                        float _2697 = _2690 * _2678;
                                        float _2698 = _2692 * _2679;
                                        float _2699 = _2698 + _2697;
                                        float _2700 = _2694 * _2681;
                                        float _2701 = _2700 + _2699;
                                        float _2702 = _2701 * _2696;
                                        _2706 = uint(!(0.0f <= _2702));
                                        _2707 = asuint(_2694);
                                        _2708 = asuint(_2702);
                                    }
                                    else
                                    {
                                        _2706 = 0u;
                                        _2707 = asuint(_2604);
                                        _2708 = asuint(_2679);
                                    }
                                    float _2713 = _2291 * _2653;
                                    float _2714 = _2292 * _2656;
                                    float _2715 = _2287 * _2651;
                                    float _2717 = _2114 * 2.0f;
                                    float _2718 = _2717 + (-1.0f);
                                    float _2719 = (-0.0f) - _2713;
                                    float _2720 = _2287 * _2656;
                                    float _2721 = _2720 + _2719;
                                    float _2722 = (-0.0f) - _2714;
                                    float _2723 = _2291 * _2651;
                                    float _2724 = _2723 + _2722;
                                    float _2725 = (-0.0f) - _2715;
                                    float _2726 = _2292 * _2653;
                                    float _2727 = _2726 + _2725;
                                    float _2728 = _2721 * _2721;
                                    float _2729 = _2724 * _2724;
                                    float _2730 = _2729 + _2728;
                                    float _2731 = _2727 * _2727;
                                    float _2732 = _2731 + _2730;
                                    float _2733 = rsqrt(_2732);
                                    float _2734 = _2724 * _2733;
                                    float _2735 = _2721 * _2733;
                                    float _2736 = _2727 * _2733;
                                    float _2737 = _2718 * _2734;
                                    float _2738 = _2718 * _2735;
                                    float _2739 = _2718 * _2736;
                                    float _2740 = _2183 * _2737;
                                    float _2741 = _2183 * _2738;
                                    float _2742 = _2183 * _2739;
                                    float _2743 = asfloat((0u != ((!_2688) ? 1u : _2706)) ? 3212836864u : _2708);
                                    float _2744 = _2653 * _2743;
                                    float _2745 = _2744 + _2740;
                                    float _2747 = _2651 * _2743;
                                    float _2748 = _2747 + _2741;
                                    float _2750 = _2656 * _2743;
                                    float _2751 = _2750 + _2742;
                                    _25067 = asuint(_2751);
                                    _25070 = asuint(_2745);
                                    _25073 = asuint(_2748);
                                    _25076 = _2707;
                                    _25079 = _2300;
                                    _25082 = asuint(_2715);
                                    _25085 = asuint(_2653);
                                }
                                _25068 = _25067;
                                _25071 = _25070;
                                _25074 = _25073;
                                _25077 = _25076;
                                _25080 = _25079;
                                _25083 = _25082;
                                _25086 = _25085;
                            }
                            else
                            {
                                float _2517 = _2111 * 2.0f;
                                float _2518 = _2517 + (-1.0f);
                                uint _2519 = asuint(_2518);
                                float _2520 = _2114 * 2.0f;
                                float _2521 = _2520 + (-1.0f);
                                bool _2525 = abs(_2518) > abs(_2521);
                                float _2526 = 1.0f / _2518;
                                float _2530 = _2521 * asfloat(_2525 ? asuint(_2526) : _2174);
                                uint _2532 = _2525 ? asuint(_2530) : asuint(_2521);
                                float _2533 = asfloat(_2532);
                                float _2534 = 0.785398185253143310546875f * _2533;
                                uint _2536 = _2525 ? asuint(_2534) : _2174;
                                bool _2537 = !_2525;
                                float _2538 = 1.0f / _2533;
                                float _2542 = _2518 * asfloat(_2537 ? asuint(_2538) : _2536);
                                float _2546 = asfloat(_2537 ? asuint(_2542) : _2519) * (-0.785398185253143310546875f);
                                float _2547 = _2546 + 1.57079637050628662109375f;
                                float _2551 = asfloat(_2537 ? asuint(_2547) : _2536);
                                float _2552 = 0.15915493667125701904296875f * _2551;
                                float _2554 = (-0.0f) - trunc(_2552);
                                float _2555 = _2551 * 0.15915493667125701904296875f;
                                float _2556 = _2555 + _2554;
                                float _2558 = _2556 - round(_2556);
                                float _2560 = (_2556 == 0.0f) ? _2556 : _2558;
                                float _2561 = _2560 * 6.283185482025146484375f;
                                float _2563 = abs(_2560);
                                float _2569 = asfloat(_2537 ? _2532 : _2519);
                                float _2570 = _2569 * ((_2563 == 0.5f) ? 0.0f : sin(_2561));
                                float _2571 = _2569 * ((_2563 == 0.25f) ? 0.0f : cos(_2561));
                                float _2572 = _2313 * _2570;
                                float _2573 = _2307 * _2570;
                                float _2574 = _2310 * _2570;
                                float _2575 = _2299 * _2571;
                                float _2576 = _2575 + _2572;
                                float _2577 = _2301 * _2571;
                                float _2578 = _2577 + _2573;
                                float _2579 = _2298 * _2571;
                                float _2580 = _2579 + _2574;
                                float _2581 = _2183 * _2576;
                                float _2582 = _2581 + _1896;
                                float _2583 = _2183 * _2578;
                                float _2584 = _2583 + _1902;
                                float _2585 = _2183 * _2580;
                                float _2586 = _2585 + _1908;
                                float _2587 = _2582 - _2271;
                                float _2589 = _2584 - _2275;
                                float _2591 = _2586 - _2281;
                                _25068 = asuint(_2591);
                                _25071 = asuint(_2587);
                                _25074 = asuint(_2589);
                                _25077 = _1882;
                                _25080 = _2300;
                                _25083 = _1093;
                                _25086 = _2113;
                            }
                            _25069 = _25068;
                            _25072 = _25071;
                            _25075 = _25074;
                            _25078 = _25077;
                            _25081 = _25080;
                            _25084 = _25083;
                            _25087 = _25086;
                        }
                        else
                        {
                            float _2488 = _2111 * 2.0f;
                            float _2489 = _2488 + (-1.0f);
                            float _2490 = _2114 * 2.0f;
                            float _2491 = _2490 + (-1.0f);
                            float _2492 = _2489 * _2301;
                            float _2493 = _2489 * _2299;
                            float _2494 = _2489 * _2298;
                            float _2495 = _2491 * _2313;
                            float _2496 = _2491 * _2307;
                            float _2497 = _2183 * _2492;
                            float _2498 = _2497 + _1902;
                            float _2499 = _2183 * _2493;
                            float _2500 = _2499 + _1896;
                            float _2501 = _2491 * _2310;
                            float _2502 = _2183 * _2494;
                            float _2503 = _2502 + _1908;
                            float _2504 = _2252 * _2496;
                            float _2505 = _2504 + _2498;
                            float _2506 = _2252 * _2495;
                            float _2507 = _2506 + _2500;
                            float _2508 = _2252 * _2501;
                            float _2509 = _2508 + _2503;
                            float _2510 = _2507 - _2271;
                            float _2512 = _2505 - _2275;
                            float _2514 = _2509 - _2281;
                            _25069 = asuint(_2514);
                            _25072 = asuint(_2510);
                            _25075 = asuint(_2512);
                            _25078 = _1882;
                            _25081 = _2300;
                            _25084 = _1093;
                            _25087 = _2113;
                        }
                        _2753 = _25069;
                        _2754 = _25072;
                        _2755 = _25075;
                        _2756 = _25078;
                        _2757 = _25081;
                        _2758 = _25084;
                        _2759 = _25087;
                    }
                    else
                    {
                        float _2314 = _1902 - _2275;
                        float _2315 = _1896 - _2271;
                        float _2316 = _1908 - _2281;
                        float _2317 = _2183 * _2183;
                        float _2318 = _2314 * _2314;
                        float _2319 = _2315 * _2315;
                        float _2320 = _2319 + _2318;
                        float _2321 = _2316 * _2316;
                        float _2322 = _2321 + _2320;
                        uint _2323 = asuint(_2322);
                        float _2324 = sqrt(_2322);
                        float _2334 = 1.0f / ((((953267991u | _2323) & 2147483647u) == 0u) ? asfloat(953267991u & _2323) : max(9.9999997473787516355514526367188e-05f, _2322));
                        float _2335 = 1.0f / _2324;
                        float _2336 = _2316 * _2335;
                        float _2337 = _2315 * _2335;
                        float _2338 = _2314 * _2335;
                        bool _2340 = 0.9900000095367431640625f > abs(_2336);
                        float _2344 = asfloat(_2340 ? 0u : 1065353216u);
                        float _2345 = _2336 * _2344;
                        float _2346 = asfloat(_2340 ? 1065353216u : 0u);
                        float _2347 = _2338 * _2346;
                        float _2348 = (-0.0f) - _2345;
                        float _2349 = _2337 * _2346;
                        float _2350 = _2349 + _2348;
                        float _2351 = (-0.0f) * _2337;
                        float _2352 = (-0.0f) - _2347;
                        float _2353 = _2336 * 0.0f;
                        float _2354 = _2353 + _2352;
                        float _2355 = _2350 * _2350;
                        float _2356 = _2338 * _2344;
                        float _2357 = _2356 + _2351;
                        float _2358 = _2354 * _2354;
                        float _2359 = _2358 + _2355;
                        float _2360 = _2357 * _2357;
                        float _2361 = _2360 + _2359;
                        float _2362 = rsqrt(_2361);
                        float _2363 = _2317 * _2334;
                        float _2364 = sqrt(_2363);
                        float _2365 = _2114 * 2.0f;
                        float _2366 = _2365 + (-1.0f);
                        float _2368 = _2362 * _2354;
                        float _2369 = _2362 * _2357;
                        float _2370 = _2362 * _2350;
                        float _2371 = _2111 * 2.0f;
                        float _2372 = _2371 + (-1.0f);
                        uint _2373 = asuint(_2372);
                        float _2374 = _2338 * _2368;
                        float _2375 = _2337 * _2369;
                        uint _2376 = asuint(_2375);
                        float _2377 = _2336 * _2370;
                        float _2378 = (-0.0f) - _2375;
                        float _2379 = _2336 * _2368;
                        float _2380 = _2379 + _2378;
                        float _2381 = (-0.0f) - _2377;
                        float _2382 = _2338 * _2369;
                        float _2383 = _2382 + _2381;
                        float _2384 = (-0.0f) - _2374;
                        float _2385 = _2337 * _2370;
                        float _2386 = _2385 + _2384;
                        bool _2390 = abs(_2372) > abs(_2366);
                        float _2391 = 1.0f / _2372;
                        float _2395 = _2366 * asfloat(_2390 ? asuint(_2391) : _2376);
                        uint _2397 = _2390 ? asuint(_2395) : asuint(_2366);
                        float _2398 = asfloat(_2397);
                        float _2399 = 0.785398185253143310546875f * _2398;
                        uint _2402 = _2390 ? asuint(_2399) : _2376;
                        bool _2403 = !_2390;
                        float _2404 = 1.0f / _2398;
                        float _2408 = _2372 * asfloat(_2403 ? asuint(_2404) : _2402);
                        float _2412 = asfloat(_2403 ? asuint(_2408) : _2373) * (-0.785398185253143310546875f);
                        float _2414 = _2412 + 1.57079637050628662109375f;
                        float _2419 = asfloat(_2403 ? asuint(_2414) : _2402);
                        float _2420 = 0.15915493667125701904296875f * _2419;
                        float _2423 = (-0.0f) - trunc(_2420);
                        float _2424 = _2419 * 0.15915493667125701904296875f;
                        float _2425 = _2424 + _2423;
                        float _2427 = _2425 - round(_2425);
                        float _2429 = (_2425 == 0.0f) ? _2425 : _2427;
                        float _2430 = _2429 * 6.283185482025146484375f;
                        float _2433 = abs(_2429);
                        float _2440 = asfloat(_2403 ? _2397 : _2373);
                        float _2441 = _2440 * ((_2433 == 0.5f) ? 0.0f : sin(_2430));
                        float _2442 = _2440 * ((_2433 == 0.25f) ? 0.0f : cos(_2430));
                        float _2443 = _2364 * _2441;
                        float _2444 = _2364 * _2442;
                        float _2445 = _2443 * _2443;
                        float _2446 = _2444 * _2444;
                        float _2447 = _2446 + _2445;
                        float _2448 = 1.0f - _2447;
                        float _2449 = sqrt(_2448);
                        float _2450 = _2338 * _2449;
                        float _2451 = _2337 * _2449;
                        float _2452 = _2336 * _2449;
                        float _2453 = _2370 * _2444;
                        float _2454 = _2453 + _2450;
                        float _2455 = _2368 * _2444;
                        float _2456 = _2455 + _2451;
                        float _2457 = _2369 * _2444;
                        float _2458 = _2457 + _2452;
                        float _2459 = _2380 * _2443;
                        float _2460 = _2459 + _2454;
                        float _2461 = _2383 * _2443;
                        float _2462 = _2461 + _2456;
                        float _2463 = _2386 * _2443;
                        float _2464 = _2463 + _2458;
                        float _2466 = _2460 * _2338;
                        float _2467 = _2462 * _2337;
                        float _2468 = _2467 + _2466;
                        float _2469 = _2464 * _2336;
                        float _2470 = _2469 + _2468;
                        uint _2471 = asuint(_2470);
                        float _2479 = 1.0f / ((((953267991u | _2471) & 2147483647u) == 0u) ? asfloat(953267991u & _2471) : max(9.9999997473787516355514526367188e-05f, _2470));
                        float _2480 = _2324 * _2479;
                        float _2481 = _2462 * _2480;
                        float _2483 = _2460 * _2480;
                        float _2485 = _2464 * _2480;
                        _2753 = asuint(_2485);
                        _2754 = asuint(_2481);
                        _2755 = asuint(_2483);
                        _2756 = _1882;
                        _2757 = asuint(_2464);
                        _2758 = asuint(_2386);
                        _2759 = _2113;
                    }
                    float _2760 = _1902 - _965;
                    float _2761 = _1896 - _947;
                    float _2762 = _1908 - _953;
                    float _2763 = asfloat(_2755);
                    float _2764 = _2763 * _2763;
                    float _2766 = abs(asfloat(_1832));
                    uint _2769 = asuint(_2766) | asuint(_747);
                    float _2774 = _2760 * _2760;
                    float _2781 = (((_2165 | _2223) & 2147483647u) == 0u) ? asfloat(_2165 & _2223) : max(_2164, _2222);
                    uint _2783 = asuint(_2781);
                    float _2789 = (((_2783 | 953267991u) & 2147483647u) == 0u) ? asfloat(_2783 & 953267991u) : max(_2781, 9.9999997473787516355514526367188e-05f);
                    uint _2790 = asuint(_2789);
                    float _2792 = asfloat(_2754);
                    float _2793 = _2792 * _2792;
                    float _2794 = _2793 + _2764;
                    float _2795 = 3.0f * (((_2769 & 2147483647u) == 0u) ? asfloat(_2769) : min(_2766, _747));
                    float _2798 = _2761 * _2761;
                    float _2799 = _2798 + _2774;
                    float _2801 = asfloat(_2753);
                    float _2802 = _2801 * _2801;
                    float _2803 = _2802 + _2794;
                    uint _2804 = asuint(_2803);
                    float _2806 = _2762 * _2762;
                    float _2807 = _2806 + _2799;
                    float _2808 = rsqrt(_2803);
                    float _2810 = sqrt(_2803);
                    float _2811 = 0.001000000047497451305389404296875f * _2115;
                    float _2813 = _2811 + 0.001000000047497451305389404296875f;
                    float _2814 = _2792 * _2808;
                    float _2816 = _2763 * _2808;
                    float _2818 = _2801 * _2808;
                    float _2820 = 1.0f / sqrt(_2807);
                    float _2821 = _2789 * _2820;
                    uint _2926;
                    uint _2927;
                    uint _2928;
                    uint _2929;
                    if (_1910 || (!(0.0f < _2160)))
                    {
                        _2926 = _2272;
                        _2927 = _2276;
                        _2928 = _2282;
                        _2929 = _2264;
                    }
                    else
                    {
                        float _2823 = _2273 * _2816;
                        float _2824 = _2269 * _2814;
                        float _2825 = _2824 + _2823;
                        float _2826 = _2279 * _2818;
                        float _2827 = _2826 + _2825;
                        uint _25060;
                        uint _25062;
                        uint _25064;
                        uint _25066;
                        if (0.0f > _2827)
                        {
                            uint _2865;
                            if (0u == _1069)
                            {
                                uint _2837 = min(asuint(asfloat(_54.Load<uint>((_1994 >> 2u) * 4 + 0))), 999999u);
                                uint _2853 = min(asuint(asfloat(_54.Load<uint>((_2044 >> 2u) * 4 + 0))), 999999u);
                                _2865 = (1u == (1u & (asuint(asfloat(heap_srv_raw(_2853).Load<uint>(shifted(_2853, (min((((asuint(asfloat(heap_srv_raw(_2837).Load<uint>((min(((_762 * 48u) + 12u), 2147483584u) >> 2u) * 4 + 0))) >> 16u) * 32u) + 24u), 2147483584u) >> 2u) * 4 + 0)))) >> 20u))) ? 4294967295u : 0u;
                            }
                            else
                            {
                                _2865 = 0u;
                            }
                            uint _25059;
                            uint _25061;
                            uint _25063;
                            uint _25065;
                            if (4294967295u == _2865)
                            {
                                _25059 = _2272;
                                _25061 = _2276;
                                _25063 = _2282;
                                _25065 = _2264;
                            }
                            else
                            {
                                uint _2910;
                                if (0u != _1883)
                                {
                                    uint _2881 = min(asuint(asfloat(_54.Load<uint>((min((((_119 + 1440u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
                                    float _2882 = 1.0f - _2160;
                                    uint _2884 = _1883 * 48u;
                                    float _2897 = asfloat(heap_srv_raw(_2881).Load<uint>(shifted(_2881, (min((_2884 + 40u), 2147483584u) >> 2u) * 4 + 0)));
                                    float _2904 = asfloat(heap_srv_raw(_2881).Load<uint>(shifted(_2881, (min((_2884 + 36u), 2147483584u) >> 2u) * 4 + 0))) * log2(_2882);
                                    float _2905 = asfloat(heap_srv_raw(_2881).Load<uint>(shifted(_2881, (min((_2884 + 44u), 2147483584u) >> 2u) * 4 + 0))) - _2897;
                                    float _2907 = exp2(_2904) * _2905;
                                    float _2908 = _2907 + _2897;
                                    _2910 = asuint(_2908);
                                }
                                else
                                {
                                    _2910 = _2099 ? 1022739087u : 1036831949u;
                                }
                                float _2911 = (-0.0f) - _2269;
                                float _2912 = asfloat(_2910);
                                float _2913 = _2911 * _2912;
                                float _2914 = _2913 + _947;
                                float _2916 = (-0.0f) - _2273;
                                float _2917 = _2916 * _2912;
                                float _2918 = _2917 + _965;
                                float _2920 = (-0.0f) - _2279;
                                float _2921 = _2920 * _2912;
                                float _2922 = _2921 + _953;
                                float _2924 = 0.0f - _2912;
                                _25059 = asuint(_2914);
                                _25061 = asuint(_2918);
                                _25063 = asuint(_2922);
                                _25065 = asuint(_2924);
                            }
                            _25060 = _25059;
                            _25062 = _25061;
                            _25064 = _25063;
                            _25066 = _25065;
                        }
                        else
                        {
                            _25060 = _2272;
                            _25062 = _2276;
                            _25064 = _2282;
                            _25066 = _2264;
                        }
                        _2926 = _25060;
                        _2927 = _25062;
                        _2928 = _25064;
                        _2929 = _25066;
                    }
                    float _2930 = _2810 - _2072;
                    float _2935 = _2930 - asfloat(heap_srv_raw(_2055).Load<uint>(shifted(_2055, (min(((_205 << 3u) | 4u), 2147483584u) >> 2u) * 4 + 0)));
                    uint _2955;
                    if ((_1970 & 3221225472u) != 1073741824u)
                    {
                        _2955 = 0u;
                    }
                    else
                    {
                        uint _2942 = min(asuint(asfloat(_54.Load<uint>((_180 >> 2u) * 4 + 0))), 999999u);
                        float _2953 = 0.0039215688593685626983642578125f * float((asuint(asfloat(heap_srv_raw(_2942).Load<uint>(shifted(_2942, (min((_209 + 64u), 2147483584u) >> 2u) * 4 + 0)))) >> 24u) & 255u);
                        _2955 = asuint(_2953);
                    }
                    float _2956 = _2816 * _2273;
                    uint _2960 = min((((_119 + 448u) >> 5u) << 2u), 2147483584u);
                    uint _2964 = min((((_119 + 640u) >> 5u) << 2u), 2147483584u);
                    float _2966 = _2935 - asfloat(_2955);
                    float _2968 = _2813 + asfloat((6u != _682) ? asuint(_2795) : 0u);
                    uint _2969 = asuint(_2968);
                    float _2970 = _2814 * _2269;
                    float _2971 = _2970 + _2956;
                    float _2974 = _2818 * _2279;
                    float _2975 = _2974 + _2971;
                    float _2979 = (-0.0f) - asfloat(_2929);
                    float _2980 = abs(_2975) * _2979;
                    float _2981 = _2980 + _2966;
                    uint _2982 = asuint(_2981);
                    uint _2990 = asuint((((_2982 | _2969) & 2147483647u) == 0u) ? asfloat(_2982 & _2969) : max(_2981, _2968));
                    uint _15337;
                    uint _15338;
                    uint _15339;
                    uint _15340;
                    uint _15341;
                    uint _15342;
                    uint _15343;
                    uint _15344;
                    uint _15345;
                    uint _15346;
                    uint _15347;
                    uint _15348;
                    uint _15349;
                    uint _15350;
                    int _24088;
                    uint _24245;
                    uint _24253;
                    uint _24261;
                    uint _24269;
                    uint _24277;
                    uint _24285;
                    uint _24293;
                    uint _24301;
                    uint _24309;
                    uint _24317;
                    uint _24325;
                    uint _24333;
                    uint _24341;
                    uint _24349;
                    uint _24363;
                    uint _24374;
                    uint _24385;
                    uint _24396;
                    uint _24407;
                    uint _24418;
                    uint _24429;
                    uint _24440;
                    uint _24451;
                    uint _24462;
                    bool _25215;
                    if ((asuint(asfloat(heap_srv_raw(_2009).Load<uint>(shifted(_2009, (min((_209 + 96u), 2147483584u) >> 2u) * 4 + 0)))) & 16777215u) == 0u)
                    {
                        // The walk of the fixed copy, replaced by a host ray query (trace_shadow_rays.hlsli); its result in
                        // the registers the code after X reads ("Live at X"). The site: console view 0x4888, root load 0x48E8, root skip 0x490C, E 0x4948, W [0x4948, 0x7320), X 0x76E0.
                        ShadowRaysPass _rpF;
                        _rpF.records = min(asuint(asfloat(_54.Load<uint>((_2964 >> 2u) * 4 + 0))), 999999u);
                        _rpF.palette = min(asuint(asfloat(_54.Load<uint>((_2960 >> 2u) * 4 + 0))), 999999u);
                        _rpF.key52 = _2166;
                        _rpF.key53 = _2188;
                        _rpF.lod_scale = _2821;
                        _rpF.zero_term = float3(asfloat(_2926), asfloat(_2927), asfloat(_2928));
                        // The pass's fixed view: root parameter 1 +0x60 on the console (0x4888), t248 on the host.
                        ShadowRaysHit _rhF = shadow_rays_trace(scene0, float3(asfloat(_2926), asfloat(_2927), asfloat(_2928)), _2968, float3(_2814, _2816, _2818), asfloat(_2990), _rpF, _74);
                        uint _14576 = asuint(_rhF.t); // t, else t max
                        uint _14578 = asuint(_rhF.i); // I
                        uint _14577 = asuint(_rhF.j); // J
                        // The committed triangle and instance pointers: after X only tested (!= 0, the kind & 4 / & 7) and
                        // used as the addresses of the structure reads, which are the committed getters below.
                        uint _14579 = _rhF.hit ? 1u : 0u;
                        uint _14580 = _rhF.hit ? 1u : 0u;
                        // The pass count, which X counts as a hit when > 0xFFFE: the candidate loop's
                        // (trace_shadow_rays.hlsli, shadow_rays_trace_at).
                        uint _14581 = _rhF.count;
                        int _25226 = -1; // the walk's normal exit
                        bool _24090 = true; // the walk's normal exit
                        // Registers the walk uses as scratch (its stack, node and lane words): after X they enter only
                        // the initial values of the later loops that fill one element per iteration before it is read;
                        // they keep the values the console's root skip leaves in them.
                        uint _14582 = _2756;
                        uint _14583 = _1916;
                        uint _14584 = _2790;
                        uint _14585 = _2757;
                        uint _14586 = _2758;
                        uint _14587 = _2759;
                        uint _14588 = _2804;
                        uint _24244;
                        uint _24252;
                        uint _24260;
                        uint _24268;
                        uint _24276;
                        uint _24284;
                        uint _24292;
                        uint _24300;
                        uint _24308;
                        uint _24316;
                        uint _24324;
                        uint _24332;
                        uint _24340;
                        uint _24348;
                        uint _24362;
                        uint _24373;
                        uint _24384;
                        uint _24395;
                        uint _24406;
                        uint _24417;
                        uint _24428;
                        uint _24439;
                        uint _24450;
                        uint _24461;
                        uint _24472;
                        uint _24482;
                        uint _24492;
                        uint _24502;
                        uint _24512;
                        uint _24522;
                        uint _24532;
                        uint _24542;
                        uint _24552;
                        uint _24562;
                        uint _24572;
                        uint _24582;
                        uint _24592;
                        uint _24602;
                        bool _25214;
                        int _25231;
                        if (_24090)
                        {
                            bool _14590 = 65534u < _14581;
                            bool _14593 = 0u != _14579;
                            bool _14595 = 0u != (_14593 ? ((4u > (4u & _14579)) ? 1u : 2u) : 0u);
                            uint _24243;
                            uint _24251;
                            uint _24259;
                            uint _24267;
                            uint _24275;
                            uint _24283;
                            uint _24291;
                            uint _24299;
                            uint _24307;
                            uint _24315;
                            uint _24323;
                            uint _24331;
                            uint _24339;
                            uint _24347;
                            uint _24361;
                            uint _24372;
                            uint _24383;
                            uint _24394;
                            uint _24405;
                            uint _24416;
                            uint _24427;
                            uint _24438;
                            uint _24449;
                            uint _24460;
                            uint _24471;
                            uint _24481;
                            uint _24491;
                            uint _24501;
                            uint _24511;
                            uint _24521;
                            uint _24531;
                            uint _24541;
                            uint _24551;
                            uint _24561;
                            uint _24571;
                            uint _24581;
                            uint _24591;
                            uint _24601;
                            bool _25213;
                            int _25230;
                            if (_14590 ? false : (!_14595))
                            {
                                _24243 = _2753;
                                _24251 = _2754;
                                _24259 = _2755;
                                _24267 = 3296329728u;
                                _24275 = 1065353216u;
                                _24283 = _14580;
                                _24291 = _14582;
                                _24299 = _14583;
                                _24307 = 0u;
                                _24315 = _14584;
                                _24323 = _14585;
                                _24331 = _14586;
                                _24339 = _14587;
                                _24347 = _14588;
                                _24361 = _4259;
                                _24372 = _4259;
                                _24383 = _4259;
                                _24394 = _4259;
                                _24405 = _4259;
                                _24416 = _4259;
                                _24427 = _4259;
                                _24438 = _4259;
                                _24449 = _4259;
                                _24460 = _4259;
                                _24471 = _4259;
                                _24481 = _4259;
                                _24491 = _4259;
                                _24501 = _4259;
                                _24511 = _4259;
                                _24521 = _4259;
                                _24531 = _4259;
                                _24541 = _4259;
                                _24551 = _4259;
                                _24561 = _4259;
                                _24571 = _4259;
                                _24581 = _4259;
                                _24591 = _4259;
                                _24601 = _4259;
                                _25213 = false;
                                _25230 = _25226;
                            }
                            else
                            {
                                bool _14613 = 0u != _14580;
                                uint _14649 = _rhF.contribution; // instance +52 through the committed instance: CommittedInstanceContributionToHitGroupIndex
                                bool _14654 = _14613 ? (!_14593) : true;
                                bool _14656 = _14590 ? _14654 : (_14595 ? _14654 : true);
                                uint _14752;
                                if (_14656)
                                {
                                    _14752 = 0u;
                                }
                                else
                                {
                                    _14752 = _rhF.geometry; // triangle +48 >> 8 through the committed triangle: CommittedGeometryIndex
                                }
                                uint _14759 = min(asuint(asfloat(_54.Load<uint>((_356 >> 2u) * 4 + 0))), 999999u);
                                float _14768 = 0.0f + asfloat(_14576);
                                uint _14769 = asuint(_14768);
                                uint _14770 = (_14752 + (16383u & asuint(asfloat(_14649)))) * 116u;
                                uint _14777 = min(asuint(asfloat(_54.Load<uint>((_2964 >> 2u) * 4 + 0))), 999999u);
                                bool _14785 = asuint(asfloat(heap_srv_raw(_14759).Load<uint>(shifted(_14759, (min(1808u, 2147483584u) >> 2u) * 4 + 0)))) == asuint(asfloat(heap_srv_raw(_14777).Load<uint>(shifted(_14777, (min((_14770 + 8u), 2147483584u) >> 2u) * 4 + 0))));
                                bool _14786 = !_14785;
                                uint _24360;
                                uint _24371;
                                uint _24382;
                                uint _24393;
                                uint _24404;
                                uint _24415;
                                uint _24426;
                                uint _24437;
                                uint _24448;
                                uint _24459;
                                uint _24470;
                                uint _24480;
                                uint _24490;
                                uint _24500;
                                uint _24510;
                                uint _24520;
                                uint _24530;
                                uint _24540;
                                uint _24550;
                                uint _24560;
                                uint _24570;
                                uint _24580;
                                uint _24590;
                                uint _24600;
                                bool _25212;
                                int _25229;
                                if (_14590 ? _14786 : (_14595 ? _14786 : true))
                                {
                                    _24360 = _14769;
                                    _24371 = 0u;
                                    _24382 = _14580;
                                    _24393 = _14582;
                                    _24404 = _14583;
                                    _24415 = _14584;
                                    _24426 = _14585;
                                    _24437 = _14586;
                                    _24448 = _14587;
                                    _24459 = _14588;
                                    _24470 = _4259;
                                    _24480 = _4259;
                                    _24490 = _4259;
                                    _24500 = _4259;
                                    _24510 = _4259;
                                    _24520 = _4259;
                                    _24530 = _4259;
                                    _24540 = _4259;
                                    _24550 = _4259;
                                    _24560 = _4259;
                                    _24570 = _4259;
                                    _24580 = _4259;
                                    _24590 = _4259;
                                    _24600 = _4259;
                                    _25212 = true;
                                    _25229 = _25226;
                                }
                                else
                                {
                                    uint _14795 = min(asuint(asfloat(_54.Load<uint>((_2964 >> 2u) * 4 + 0))), 999999u);
                                    uint _14802 = asuint(asfloat(heap_srv_raw(_14795).Load<uint>(shifted(_14795, (min((_14770 + 88u), 2147483584u) >> 2u) * 4 + 0))));
                                    uint _14812 = _14802 >> 9u;
                                    uint _14813 = _14802 >> 18u;
                                    bool _14824 = _14785 && (1u == (1u & _14802));
                                    float _14828 = exp2(float(int((_14802 >> 27u) - 24u)));
                                    float _14832 = float(510u & _14802) * _14828;
                                    float _14833 = float(510u & _14812) * _14828;
                                    float _14835 = float(510u & _14813) * _14828;
                                    uint _14836 = asuint(_14835);
                                    bool _14837 = _14785 && (1u == (1u & _14812));
                                    float _14843 = asfloat((_14590 ? _14824 : (_14595 && _14824)) ? 3212836864u : 1065353216u) * _14832;
                                    float _14845 = asfloat((_14590 ? _14837 : (_14595 && _14837)) ? 3212836864u : 1065353216u) * _14833;
                                    bool _14846 = _14785 && (1u == (1u & _14813));
                                    float _14851 = asfloat((_14590 ? _14846 : (_14595 && _14846)) ? 3212836864u : 1065353216u) * _14835;
                                    bool _14852 = 0u == (8u & asuint(asfloat(heap_srv_raw(_14795).Load<uint>(shifted(_14795, (min((_14770 + 4u), 2147483584u) >> 2u) * 4 + 0)))));
                                    bool _14853 = !_14852;
                                    uint _24359;
                                    uint _24370;
                                    uint _24381;
                                    uint _24392;
                                    uint _24403;
                                    uint _24414;
                                    uint _24425;
                                    uint _24436;
                                    uint _24447;
                                    uint _24458;
                                    uint _24469;
                                    uint _24479;
                                    uint _24489;
                                    uint _24499;
                                    uint _24509;
                                    uint _24519;
                                    uint _24529;
                                    uint _24539;
                                    uint _24549;
                                    uint _24559;
                                    uint _24569;
                                    uint _24579;
                                    uint _24589;
                                    uint _24599;
                                    bool _25211;
                                    int _25228;
                                    if (_14590 ? _14853 : (_14595 ? _14853 : true))
                                    {
                                        _24359 = _14769;
                                        _24370 = 1065353216u;
                                        _24381 = _14836;
                                        _24392 = _14582;
                                        _24403 = _14583;
                                        _24414 = _14584;
                                        _24425 = _14585;
                                        _24436 = _14586;
                                        _24447 = _14587;
                                        _24458 = _14588;
                                        _24469 = _4259;
                                        _24479 = _4259;
                                        _24489 = _4259;
                                        _24499 = _4259;
                                        _24509 = _4259;
                                        _24519 = _4259;
                                        _24529 = _4259;
                                        _24539 = _4259;
                                        _24549 = _4259;
                                        _24559 = _4259;
                                        _24569 = _4259;
                                        _24579 = _4259;
                                        _24589 = _4259;
                                        _24599 = _4259;
                                        _25211 = true;
                                        _25228 = _25226;
                                    }
                                    else
                                    {
                                        uint _14862 = min(asuint(asfloat(_54.Load<uint>((_2964 >> 2u) * 4 + 0))), 999999u);
                                        uint _14869 = asuint(asfloat(heap_srv_raw(_14862).Load<uint>(shifted(_14862, (min((_14770 + 20u), 2147483584u) >> 2u) * 4 + 0))));
                                        float _14870 = _14845 * _14845;
                                        float _14871 = _14843 * _14843;
                                        float _14872 = _14871 + _14870;
                                        float _14873 = _14851 * _14851;
                                        float _14874 = _14873 + _14872;
                                        bool _14878 = 0u != _14869;
                                        bool _14879 = !_14878;
                                        uint _24358;
                                        uint _24369;
                                        uint _24380;
                                        uint _24391;
                                        uint _24402;
                                        uint _24413;
                                        uint _24424;
                                        uint _24435;
                                        uint _24446;
                                        uint _24457;
                                        uint _24468;
                                        uint _24478;
                                        uint _24488;
                                        uint _24498;
                                        uint _24508;
                                        uint _24518;
                                        uint _24528;
                                        uint _24538;
                                        uint _24548;
                                        uint _24558;
                                        uint _24568;
                                        uint _24578;
                                        uint _24588;
                                        uint _24598;
                                        bool _25210;
                                        int _25227;
                                        if (_14590 ? _14879 : (_14595 ? _14879 : true))
                                        {
                                            _24358 = _14769;
                                            _24369 = asuint(clamp(sqrt(_14874), 0.0f, 1.0f));
                                            _24380 = _14836;
                                            _24391 = _14582;
                                            _24402 = _14583;
                                            _24413 = _14584;
                                            _24424 = _14585;
                                            _24435 = _14586;
                                            _24446 = _14587;
                                            _24457 = _14588;
                                            _24468 = _4259;
                                            _24478 = _4259;
                                            _24488 = _4259;
                                            _24498 = _4259;
                                            _24508 = _4259;
                                            _24518 = _4259;
                                            _24528 = _4259;
                                            _24538 = _4259;
                                            _24548 = _4259;
                                            _24558 = _4259;
                                            _24568 = _4259;
                                            _24578 = _4259;
                                            _24588 = _4259;
                                            _24598 = _4259;
                                            _25210 = true;
                                            _25227 = _25226;
                                        }
                                        else
                                        {
                                            float _14882 = asfloat(_14578);
                                            float _14883 = 1.0f - _14882;
                                            float _14885 = _14883 - asfloat(_14577);
                                            uint _15006;
                                            uint _15007;
                                            if (_14656)
                                            {
                                                _15006 = 4294967295u;
                                                _15007 = asuint(_14833);
                                            }
                                            else
                                            {
                                                uint _14888 = 7u & _14579;
                                                uint _14926 = (_14888 << 2u) + 52u;
                                                _15006 = _rhF.primitive; // triangle +52 / +56 by the pointer's kind: CommittedPrimitiveIndex
                                                _15007 = _14926;
                                            }
                                            uint _15014 = min(asuint(asfloat(_54.Load<uint>((_2964 >> 2u) * 4 + 0))), 999999u);
                                            uint _15028 = asuint(asfloat(heap_srv_raw(_15014).Load<uint>(shifted(_15014, (min((_14770 + 24u), 2147483584u) >> 2u) * 4 + 0))));
                                            uint _15029 = asuint(asfloat(heap_srv_raw(_15014).Load<uint>(shifted(_15014, (min((_14770 + 12u), 2147483584u) >> 2u) * 4 + 0)))) << 5u;
                                            bool _15030 = int(0u) > int(_15028);
                                            bool _15031 = !_15030;
                                            uint _15152;
                                            uint _15153;
                                            uint _15154;
                                            uint _15155;
                                            if (_14590 ? _15031 : (_14595 ? _15031 : true))
                                            {
                                                _15152 = _15029;
                                                _15153 = _15028;
                                                _15154 = _15006;
                                                _15155 = _15007;
                                            }
                                            else
                                            {
                                                uint _15036 = min(min((_15029 >> 5u), 606782u), 999999u);
                                                uint _15039 = min(0u, 2147483584u) >> 2u;
                                                float2 _15046 = asfloat(uint2(heap_srv_raw(NonUniformResourceIndex(_15036)).Load<uint>(shifted(_15036, _15039 * 4 + 0)), heap_srv_raw(NonUniformResourceIndex(_15036)).Load<uint>(shifted(_15036, (_15039 + 1u) * 4 + 0))));
                                                uint _15053 = ((asuint(_15046.x) << 4u) & 2097136u) | 12u;
                                                uint _15061 = asuint(asfloat(heap_srv_raw(NonUniformResourceIndex(_15036)).Load<uint>(shifted(_15036, (min(((_15006 << 2u) + _15053), 2147483584u) >> 2u) * 4 + 0))));
                                                uint _15066 = min((12u + (32752u & (_15061 >> 17u))), 2147483584u) >> 2u;
                                                float2 _15073 = asfloat(uint2(heap_srv_raw(NonUniformResourceIndex(_15036)).Load<uint>(shifted(_15036, _15066 * 4 + 0)), heap_srv_raw(NonUniformResourceIndex(_15036)).Load<uint>(shifted(_15036, (_15066 + 1u) * 4 + 0))));
                                                uint _15086 = (_15053 + (asuint(_15046.y) << 2u)) + ((((asuint(_15073.x) << 2u) & 65536u) | (65535u & asuint(_15073.y))) << 1u);
                                                uint _15088 = _15086 + (254u & (_15061 << 1u));
                                                uint _15095 = asuint(asfloat(heap_srv_raw(NonUniformResourceIndex(_15036)).Load<uint>(shifted(_15036, (min((2147483644u & _15088), 2147483584u) >> 2u) * 4 + 0))));
                                                uint _15102 = _15086 + (254u & (_15061 >> 6u));
                                                bool _15107 = _14785 && (_14852 && (_14878 && (_15030 && (1u == (1u & (_15088 >> 1u))))));
                                                uint _15117 = asuint(asfloat(heap_srv_raw(NonUniformResourceIndex(_15036)).Load<uint>(shifted(_15036, (min((2147483644u & _15102), 2147483584u) >> 2u) * 4 + 0))));
                                                uint _15124 = _15086 + (254u & (_15061 >> 13u));
                                                bool _15130 = _14785 && (_14852 && (_14878 && (_15030 && (1u == (1u & (_15102 >> 1u))))));
                                                uint _15139 = asuint(asfloat(heap_srv_raw(NonUniformResourceIndex(_15036)).Load<uint>(shifted(_15036, (min((2147483644u & _15124), 2147483584u) >> 2u) * 4 + 0))));
                                                uint _15143 = 1u & (_15124 >> 1u);
                                                bool _15148 = _14785 && (_14852 && (_14878 && (_15030 && (1u == _15143))));
                                                _15152 = _15143;
                                                _15153 = (_14590 ? _15107 : (_14595 && _15107)) ? (_15095 >> 16u) : (65535u & _15095);
                                                _15154 = (_14590 ? _15148 : (_14595 && _15148)) ? (_15139 >> 16u) : (65535u & _15139);
                                                _15155 = (_14590 ? _15130 : (_14595 && _15130)) ? (_15117 >> 16u) : (65535u & _15117);
                                            }
                                            uint _15181;
                                            uint _15182;
                                            uint _15183;
                                            if (_14590 ? _15030 : (_14595 ? _15030 : true))
                                            {
                                                _15181 = _15153;
                                                _15182 = _15154;
                                                _15183 = _15155;
                                            }
                                            else
                                            {
                                                uint _15161 = ((_15154 << 1u) + _15154) + (2147483647u & _15153);
                                                uint _15164 = min(min((_15152 >> 5u), 606782u), 999999u);
                                                _15181 = asuint(heap_buf(NonUniformResourceIndex(_15164)).Load(min(_15161, 134217727u)).x);
                                                _15182 = asuint(heap_buf(NonUniformResourceIndex(_15164)).Load(min((2u + _15161), 134217727u)).x);
                                                _15183 = asuint(heap_buf(NonUniformResourceIndex(_15164)).Load(min((1u + _15161), 134217727u)).x);
                                            }
                                            uint _15190 = min(asuint(asfloat(_54.Load<uint>((_2964 >> 2u) * 4 + 0))), 999999u);
                                            uint _15193 = min((_14770 + 28u), 2147483584u) >> 2u;
                                            float2 _15200 = asfloat(uint2(heap_srv_raw(_15190).Load<uint>(shifted(_15190, _15193 * 4 + 0)), heap_srv_raw(_15190).Load<uint>(shifted(_15190, (_15193 + 1u) * 4 + 0))));
                                            uint _15202 = asuint(_15200.x);
                                            uint _15204 = asuint(_15200.y);
                                            uint _15211 = min(min(((_14869 << 5u) >> 5u), 606782u), 999999u);
                                            uint _15217 = asuint(heap_buf(NonUniformResourceIndex(_15211)).Load(min((1u + ((_15181 + _15202) * _15204)), 134217727u)).x);
                                            uint _15220 = _15217 >> 9u;
                                            uint _15221 = _15217 >> 18u;
                                            bool _15234 = _14785 && (_14852 && (_14878 && (1u == (1u & _15217))));
                                            float _15238 = exp2(float(int((_15217 >> 27u) - 24u)));
                                            bool _15244 = _14785 && (_14852 && (_14878 && (1u == (1u & _15220))));
                                            float _15250 = _15238 * float(510u & _15217);
                                            float _15251 = _15238 * float(510u & _15220);
                                            bool _15254 = _14785 && (_14852 && (_14878 && (1u == (1u & _15221))));
                                            float _15258 = _15238 * float(510u & _15221);
                                            float _15260 = _15250 * asfloat((_14590 ? _15234 : (_14595 && _15234)) ? 3212836864u : 1065353216u);
                                            float _15262 = asfloat((_14590 ? _15244 : (_14595 && _15244)) ? 3212836864u : 1065353216u) * _15251;
                                            float _15264 = asfloat((_14590 ? _15254 : (_14595 && _15254)) ? 3212836864u : 1065353216u) * _15258;
                                            float _15265 = _14885 * _15260;
                                            float _15266 = _15265 + 0.0f;
                                            float _15267 = _14885 * _15262;
                                            float _15268 = _15267 + 0.0f;
                                            float _15270 = _14885 * _15264;
                                            float _15271 = _15270 + 0.0f;
                                            uint _15275 = asuint(heap_buf(NonUniformResourceIndex(_15211)).Load(min((1u + ((_15183 + _15202) * _15204)), 134217727u)).x);
                                            uint _15278 = _15275 >> 18u;
                                            uint _15279 = _15275 >> 9u;
                                            uint _15288 = 1u & _15278;
                                            bool _15292 = _14785 && (_14852 && (_14878 && (1u == (1u & _15275))));
                                            float _15296 = exp2(float(int((_15275 >> 27u) - 24u)));
                                            bool _15303 = _14785 && (_14852 && (_14878 && (1u == (1u & _15279))));
                                            float _15308 = _15296 * float(510u & _15275);
                                            float _15309 = _15296 * float(510u & _15279);
                                            bool _15312 = _14785 && (_14852 && (_14878 && (1u == _15288)));
                                            float _15316 = _15296 * float(510u & _15278);
                                            float _15319 = _15308 * asfloat((_14590 ? _15292 : (_14595 && _15292)) ? 3212836864u : 1065353216u);
                                            float _15321 = asfloat((_14590 ? _15303 : (_14595 && _15303)) ? 3212836864u : 1065353216u) * _15309;
                                            float _15323 = asfloat((_14590 ? _15312 : (_14595 && _15312)) ? 3212836864u : 1065353216u) * _15316;
                                            float _15324 = _14882 * _15319;
                                            float _15325 = _15324 + _15266;
                                            float _15327 = _14882 * _15321;
                                            float _15328 = _15327 + _15268;
                                            float _15330 = _14882 * _15323;
                                            float _15331 = _15330 + _15271;
                                            _24358 = _4259;
                                            _24369 = _4259;
                                            _24380 = _4259;
                                            _24391 = _4259;
                                            _24402 = _4259;
                                            _24413 = _4259;
                                            _24424 = _4259;
                                            _24435 = _4259;
                                            _24446 = _4259;
                                            _24457 = _4259;
                                            _24468 = _14769;
                                            _24478 = asuint(_15331);
                                            _24488 = asuint(_15325);
                                            _24498 = asuint(_15328);
                                            _24508 = asuint(heap_buf(NonUniformResourceIndex(_15211)).Load(min((1u + ((_15182 + _15202) * _15204)), 134217727u)).x);
                                            _24518 = _14577;
                                            _24528 = _15288;
                                            _24538 = _14582;
                                            _24548 = _14583;
                                            _24558 = _15204;
                                            _24568 = _14585;
                                            _24578 = _14586;
                                            _24588 = asuint(_14885);
                                            _24598 = _14588;
                                            _25210 = false;
                                            _25227 = 0;
                                        }
                                        _24359 = _24358;
                                        _24370 = _24369;
                                        _24381 = _24380;
                                        _24392 = _24391;
                                        _24403 = _24402;
                                        _24414 = _24413;
                                        _24425 = _24424;
                                        _24436 = _24435;
                                        _24447 = _24446;
                                        _24458 = _24457;
                                        _24469 = _24468;
                                        _24479 = _24478;
                                        _24489 = _24488;
                                        _24499 = _24498;
                                        _24509 = _24508;
                                        _24519 = _24518;
                                        _24529 = _24528;
                                        _24539 = _24538;
                                        _24549 = _24548;
                                        _24559 = _24558;
                                        _24569 = _24568;
                                        _24579 = _24578;
                                        _24589 = _24588;
                                        _24599 = _24598;
                                        _25211 = _25210;
                                        _25228 = _25227;
                                    }
                                    _24360 = _24359;
                                    _24371 = _24370;
                                    _24382 = _24381;
                                    _24393 = _24392;
                                    _24404 = _24403;
                                    _24415 = _24414;
                                    _24426 = _24425;
                                    _24437 = _24436;
                                    _24448 = _24447;
                                    _24459 = _24458;
                                    _24470 = _24469;
                                    _24480 = _24479;
                                    _24490 = _24489;
                                    _24500 = _24499;
                                    _24510 = _24509;
                                    _24520 = _24519;
                                    _24530 = _24529;
                                    _24540 = _24539;
                                    _24550 = _24549;
                                    _24560 = _24559;
                                    _24570 = _24569;
                                    _24580 = _24579;
                                    _24590 = _24589;
                                    _24600 = _24599;
                                    _25212 = _25211;
                                    _25229 = _25228;
                                }
                                _24243 = _4259;
                                _24251 = _4259;
                                _24259 = _4259;
                                _24267 = _4259;
                                _24275 = _4259;
                                _24283 = _4259;
                                _24291 = _4259;
                                _24299 = _4259;
                                _24307 = _4259;
                                _24315 = _4259;
                                _24323 = _4259;
                                _24331 = _4259;
                                _24339 = _4259;
                                _24347 = _4259;
                                _24361 = _24360;
                                _24372 = _24371;
                                _24383 = _24382;
                                _24394 = _24393;
                                _24405 = _24404;
                                _24416 = _24415;
                                _24427 = _24426;
                                _24438 = _24437;
                                _24449 = _24448;
                                _24460 = _24459;
                                _24471 = _24470;
                                _24481 = _24480;
                                _24491 = _24490;
                                _24501 = _24500;
                                _24511 = _24510;
                                _24521 = _24520;
                                _24531 = _24530;
                                _24541 = _24540;
                                _24551 = _24550;
                                _24561 = _24560;
                                _24571 = _24570;
                                _24581 = _24580;
                                _24591 = _24590;
                                _24601 = _24600;
                                _25213 = _25212;
                                _25230 = _25229;
                            }
                            _24244 = _24243;
                            _24252 = _24251;
                            _24260 = _24259;
                            _24268 = _24267;
                            _24276 = _24275;
                            _24284 = _24283;
                            _24292 = _24291;
                            _24300 = _24299;
                            _24308 = _24307;
                            _24316 = _24315;
                            _24324 = _24323;
                            _24332 = _24331;
                            _24340 = _24339;
                            _24348 = _24347;
                            _24362 = _24361;
                            _24373 = _24372;
                            _24384 = _24383;
                            _24395 = _24394;
                            _24406 = _24405;
                            _24417 = _24416;
                            _24428 = _24427;
                            _24439 = _24438;
                            _24450 = _24449;
                            _24461 = _24460;
                            _24472 = _24471;
                            _24482 = _24481;
                            _24492 = _24491;
                            _24502 = _24501;
                            _24512 = _24511;
                            _24522 = _24521;
                            _24532 = _24531;
                            _24542 = _24541;
                            _24552 = _24551;
                            _24562 = _24561;
                            _24572 = _24571;
                            _24582 = _24581;
                            _24592 = _24591;
                            _24602 = _24601;
                            _25214 = _25213;
                            _25231 = _25230;
                        }
                        else
                        {
                            _24244 = _4259;
                            _24252 = _4259;
                            _24260 = _4259;
                            _24268 = _4259;
                            _24276 = _4259;
                            _24284 = _4259;
                            _24292 = _4259;
                            _24300 = _4259;
                            _24308 = _4259;
                            _24316 = _4259;
                            _24324 = _4259;
                            _24332 = _4259;
                            _24340 = _4259;
                            _24348 = _4259;
                            _24362 = _4259;
                            _24373 = _4259;
                            _24384 = _4259;
                            _24395 = _4259;
                            _24406 = _4259;
                            _24417 = _4259;
                            _24428 = _4259;
                            _24439 = _4259;
                            _24450 = _4259;
                            _24461 = _4259;
                            _24472 = _4259;
                            _24482 = _4259;
                            _24492 = _4259;
                            _24502 = _4259;
                            _24512 = _4259;
                            _24522 = _4259;
                            _24532 = _4259;
                            _24542 = _4259;
                            _24552 = _4259;
                            _24562 = _4259;
                            _24572 = _4259;
                            _24582 = _4259;
                            _24592 = _4259;
                            _24602 = _4259;
                            _25214 = false;
                            _25231 = _25226;
                        }
                        _24245 = _24244;
                        _24253 = _24252;
                        _24261 = _24260;
                        _24269 = _24268;
                        _24277 = _24276;
                        _24285 = _24284;
                        _24293 = _24292;
                        _24301 = _24300;
                        _24309 = _24308;
                        _24317 = _24316;
                        _24325 = _24324;
                        _24333 = _24332;
                        _24341 = _24340;
                        _24349 = _24348;
                        _24363 = _24362;
                        _24374 = _24373;
                        _24385 = _24384;
                        _24396 = _24395;
                        _24407 = _24406;
                        _24418 = _24417;
                        _24429 = _24428;
                        _24440 = _24439;
                        _24451 = _24450;
                        _24462 = _24461;
                        _15337 = _24472;
                        _15338 = _24482;
                        _15339 = _24492;
                        _15340 = _24502;
                        _15341 = _24512;
                        _15342 = _24522;
                        _15343 = _24532;
                        _15344 = _24542;
                        _15345 = _24552;
                        _15346 = _24562;
                        _15347 = _24572;
                        _15348 = _24582;
                        _15349 = _24592;
                        _15350 = _24602;
                        _25215 = _25214;
                        _24088 = _25231;
                    }
                    else
                    {
                        // The walk of the heap copy, replaced by a host ray query (trace_shadow_rays.hlsli); its result in
                        // the registers the code after X reads ("Live at X"). The site: console view 0x1DE8, root load 0x1E4C, root skip 0x1E70, E 0x1EA8, W [0x1EA8, 0x4888), X 0x7330.
                        ShadowRaysPass _rpH;
                        _rpH.records = min(asuint(asfloat(_54.Load<uint>((_2964 >> 2u) * 4 + 0))), 999999u);
                        _rpH.palette = min(asuint(asfloat(_54.Load<uint>((_2960 >> 2u) * 4 + 0))), 999999u);
                        _rpH.key52 = _2166;
                        _rpH.key53 = _2188;
                        _rpH.lod_scale = _2821;
                        _rpH.zero_term = float3(asfloat(_2926), asfloat(_2927), asfloat(_2928));
                        // The structure in the view-heap slot of light record +0x60 bits 0-23 (0x1DE8); title slot i is host
                        // slot i. Departure: a slot past the title's area (606782, where the
                        // translation clamps view slots) is not traced: the ray misses.
                        uint _rsH = asuint(asfloat(heap_srv_raw(_2009).Load<uint>(shifted(_2009, (min((_209 + 96u), 2147483584u) >> 2u) * 4 + 0)))) & 16777215u;
                        ShadowRaysHit _rhH = shadow_rays_miss(asfloat(_2990));
                        if (shows_structure(_rsH))
                        {
                            RaytracingAccelerationStructure _rsS = ResourceDescriptorHeap[_rsH];
                            _rhH = shadow_rays_trace(_rsS, float3(asfloat(_2926), asfloat(_2927), asfloat(_2928)), _2968, float3(_2814, _2816, _2818), asfloat(_2990), _rpH, _74);
                        }
                        uint _8425 = asuint(_rhH.t); // t, else t max
                        uint _8427 = asuint(_rhH.i); // I
                        uint _8426 = asuint(_rhH.j); // J
                        // The committed triangle and instance pointers: after X only tested (!= 0, the kind & 4 / & 7) and
                        // used as the addresses of the structure reads, which are the committed getters below.
                        uint _8428 = _rhH.hit ? 1u : 0u;
                        uint _8429 = _rhH.hit ? 1u : 0u;
                        // The pass count, which X counts as a hit when > 0xFFFE: the candidate loop's
                        // (trace_shadow_rays.hlsli, shadow_rays_trace_at).
                        uint _8430 = _rhH.count;
                        int _25218 = -1; // the walk's normal exit
                        bool _24109 = true; // the walk's normal exit
                        // Registers the walk uses as scratch (its stack, node and lane words): after X they enter only
                        // the initial values of the later loops that fill one element per iteration before it is read;
                        // they keep the values the console's root skip leaves in them.
                        uint _8431 = _2756;
                        uint _8432 = _1916;
                        uint _8433 = _2790;
                        uint _8434 = _2757;
                        uint _8435 = _2758;
                        uint _8436 = _2759;
                        uint _8437 = _2804;
                        uint _24242;
                        uint _24250;
                        uint _24258;
                        uint _24266;
                        uint _24274;
                        uint _24282;
                        uint _24290;
                        uint _24298;
                        uint _24306;
                        uint _24314;
                        uint _24322;
                        uint _24330;
                        uint _24338;
                        uint _24346;
                        uint _24357;
                        uint _24368;
                        uint _24379;
                        uint _24390;
                        uint _24401;
                        uint _24412;
                        uint _24423;
                        uint _24434;
                        uint _24445;
                        uint _24456;
                        uint _24467;
                        uint _24477;
                        uint _24487;
                        uint _24497;
                        uint _24507;
                        uint _24517;
                        uint _24527;
                        uint _24537;
                        uint _24547;
                        uint _24557;
                        uint _24567;
                        uint _24577;
                        uint _24587;
                        uint _24597;
                        bool _25209;
                        int _25223;
                        if (_24109)
                        {
                            bool _8439 = 65534u < _8430;
                            bool _8443 = 0u != _8428;
                            bool _8445 = 0u != (_8443 ? ((4u > (4u & _8428)) ? 1u : 2u) : 0u);
                            uint _24241;
                            uint _24249;
                            uint _24257;
                            uint _24265;
                            uint _24273;
                            uint _24281;
                            uint _24289;
                            uint _24297;
                            uint _24305;
                            uint _24313;
                            uint _24321;
                            uint _24329;
                            uint _24337;
                            uint _24345;
                            uint _24356;
                            uint _24367;
                            uint _24378;
                            uint _24389;
                            uint _24400;
                            uint _24411;
                            uint _24422;
                            uint _24433;
                            uint _24444;
                            uint _24455;
                            uint _24466;
                            uint _24476;
                            uint _24486;
                            uint _24496;
                            uint _24506;
                            uint _24516;
                            uint _24526;
                            uint _24536;
                            uint _24546;
                            uint _24556;
                            uint _24566;
                            uint _24576;
                            uint _24586;
                            uint _24596;
                            bool _25208;
                            int _25222;
                            if (_8439 ? false : (!_8445))
                            {
                                _24241 = _2753;
                                _24249 = _2754;
                                _24257 = _2755;
                                _24265 = 3296329728u;
                                _24273 = 1065353216u;
                                _24281 = _8429;
                                _24289 = _8431;
                                _24297 = _8432;
                                _24305 = 0u;
                                _24313 = _8433;
                                _24321 = _8434;
                                _24329 = _8435;
                                _24337 = _8436;
                                _24345 = _8437;
                                _24356 = _4259;
                                _24367 = _4259;
                                _24378 = _4259;
                                _24389 = _4259;
                                _24400 = _4259;
                                _24411 = _4259;
                                _24422 = _4259;
                                _24433 = _4259;
                                _24444 = _4259;
                                _24455 = _4259;
                                _24466 = _4259;
                                _24476 = _4259;
                                _24486 = _4259;
                                _24496 = _4259;
                                _24506 = _4259;
                                _24516 = _4259;
                                _24526 = _4259;
                                _24536 = _4259;
                                _24546 = _4259;
                                _24556 = _4259;
                                _24566 = _4259;
                                _24576 = _4259;
                                _24586 = _4259;
                                _24596 = _4259;
                                _25208 = false;
                                _25222 = _25218;
                            }
                            else
                            {
                                bool _8463 = 0u != _8429;
                                uint _8499 = _rhH.contribution; // instance +52 through the committed instance: CommittedInstanceContributionToHitGroupIndex
                                bool _8504 = _8463 ? (!_8443) : true;
                                bool _8506 = _8439 ? _8504 : (_8445 ? _8504 : true);
                                uint _8602;
                                if (_8506)
                                {
                                    _8602 = 0u;
                                }
                                else
                                {
                                    _8602 = _rhH.geometry; // triangle +48 >> 8 through the committed triangle: CommittedGeometryIndex
                                }
                                uint _8609 = min(asuint(asfloat(_54.Load<uint>((_356 >> 2u) * 4 + 0))), 999999u);
                                float _8619 = 0.0f + asfloat(_8425);
                                uint _8620 = asuint(_8619);
                                uint _8621 = (_8602 + (16383u & asuint(asfloat(_8499)))) * 116u;
                                uint _8628 = min(asuint(asfloat(_54.Load<uint>((_2964 >> 2u) * 4 + 0))), 999999u);
                                bool _8636 = asuint(asfloat(heap_srv_raw(_8609).Load<uint>(shifted(_8609, (min(1808u, 2147483584u) >> 2u) * 4 + 0)))) == asuint(asfloat(heap_srv_raw(_8628).Load<uint>(shifted(_8628, (min((_8621 + 8u), 2147483584u) >> 2u) * 4 + 0))));
                                bool _8637 = !_8636;
                                uint _24355;
                                uint _24366;
                                uint _24377;
                                uint _24388;
                                uint _24399;
                                uint _24410;
                                uint _24421;
                                uint _24432;
                                uint _24443;
                                uint _24454;
                                uint _24465;
                                uint _24475;
                                uint _24485;
                                uint _24495;
                                uint _24505;
                                uint _24515;
                                uint _24525;
                                uint _24535;
                                uint _24545;
                                uint _24555;
                                uint _24565;
                                uint _24575;
                                uint _24585;
                                uint _24595;
                                bool _25207;
                                int _25221;
                                if (_8439 ? _8637 : (_8445 ? _8637 : true))
                                {
                                    _24355 = _8620;
                                    _24366 = 0u;
                                    _24377 = _8429;
                                    _24388 = _8431;
                                    _24399 = _8432;
                                    _24410 = _8433;
                                    _24421 = _8434;
                                    _24432 = _8435;
                                    _24443 = _8436;
                                    _24454 = _8437;
                                    _24465 = _4259;
                                    _24475 = _4259;
                                    _24485 = _4259;
                                    _24495 = _4259;
                                    _24505 = _4259;
                                    _24515 = _4259;
                                    _24525 = _4259;
                                    _24535 = _4259;
                                    _24545 = _4259;
                                    _24555 = _4259;
                                    _24565 = _4259;
                                    _24575 = _4259;
                                    _24585 = _4259;
                                    _24595 = _4259;
                                    _25207 = true;
                                    _25221 = _25218;
                                }
                                else
                                {
                                    uint _8647 = min(asuint(asfloat(_54.Load<uint>((_2964 >> 2u) * 4 + 0))), 999999u);
                                    uint _8654 = asuint(asfloat(heap_srv_raw(_8647).Load<uint>(shifted(_8647, (min((_8621 + 88u), 2147483584u) >> 2u) * 4 + 0))));
                                    uint _8665 = _8654 >> 9u;
                                    uint _8666 = _8654 >> 18u;
                                    bool _8677 = _8636 && (1u == (1u & _8654));
                                    float _8681 = exp2(float(int((_8654 >> 27u) - 24u)));
                                    float _8685 = float(510u & _8654) * _8681;
                                    float _8686 = float(510u & _8665) * _8681;
                                    float _8688 = float(510u & _8666) * _8681;
                                    uint _8689 = asuint(_8688);
                                    bool _8690 = _8636 && (1u == (1u & _8665));
                                    float _8696 = asfloat((_8439 ? _8677 : (_8445 && _8677)) ? 3212836864u : 1065353216u) * _8685;
                                    float _8698 = asfloat((_8439 ? _8690 : (_8445 && _8690)) ? 3212836864u : 1065353216u) * _8686;
                                    bool _8699 = _8636 && (1u == (1u & _8666));
                                    float _8704 = asfloat((_8439 ? _8699 : (_8445 && _8699)) ? 3212836864u : 1065353216u) * _8688;
                                    bool _8705 = 0u == (8u & asuint(asfloat(heap_srv_raw(_8647).Load<uint>(shifted(_8647, (min((_8621 + 4u), 2147483584u) >> 2u) * 4 + 0)))));
                                    bool _8706 = !_8705;
                                    uint _24354;
                                    uint _24365;
                                    uint _24376;
                                    uint _24387;
                                    uint _24398;
                                    uint _24409;
                                    uint _24420;
                                    uint _24431;
                                    uint _24442;
                                    uint _24453;
                                    uint _24464;
                                    uint _24474;
                                    uint _24484;
                                    uint _24494;
                                    uint _24504;
                                    uint _24514;
                                    uint _24524;
                                    uint _24534;
                                    uint _24544;
                                    uint _24554;
                                    uint _24564;
                                    uint _24574;
                                    uint _24584;
                                    uint _24594;
                                    bool _25206;
                                    int _25220;
                                    if (_8439 ? _8706 : (_8445 ? _8706 : true))
                                    {
                                        _24354 = _8620;
                                        _24365 = 1065353216u;
                                        _24376 = _8689;
                                        _24387 = _8431;
                                        _24398 = _8432;
                                        _24409 = _8433;
                                        _24420 = _8434;
                                        _24431 = _8435;
                                        _24442 = _8436;
                                        _24453 = _8437;
                                        _24464 = _4259;
                                        _24474 = _4259;
                                        _24484 = _4259;
                                        _24494 = _4259;
                                        _24504 = _4259;
                                        _24514 = _4259;
                                        _24524 = _4259;
                                        _24534 = _4259;
                                        _24544 = _4259;
                                        _24554 = _4259;
                                        _24564 = _4259;
                                        _24574 = _4259;
                                        _24584 = _4259;
                                        _24594 = _4259;
                                        _25206 = true;
                                        _25220 = _25218;
                                    }
                                    else
                                    {
                                        uint _8715 = min(asuint(asfloat(_54.Load<uint>((_2964 >> 2u) * 4 + 0))), 999999u);
                                        uint _8722 = asuint(asfloat(heap_srv_raw(_8715).Load<uint>(shifted(_8715, (min((_8621 + 20u), 2147483584u) >> 2u) * 4 + 0))));
                                        float _8723 = _8698 * _8698;
                                        float _8724 = _8696 * _8696;
                                        float _8725 = _8724 + _8723;
                                        float _8726 = _8704 * _8704;
                                        float _8727 = _8726 + _8725;
                                        bool _8731 = 0u != _8722;
                                        bool _8732 = !_8731;
                                        uint _24353;
                                        uint _24364;
                                        uint _24375;
                                        uint _24386;
                                        uint _24397;
                                        uint _24408;
                                        uint _24419;
                                        uint _24430;
                                        uint _24441;
                                        uint _24452;
                                        uint _24463;
                                        uint _24473;
                                        uint _24483;
                                        uint _24493;
                                        uint _24503;
                                        uint _24513;
                                        uint _24523;
                                        uint _24533;
                                        uint _24543;
                                        uint _24553;
                                        uint _24563;
                                        uint _24573;
                                        uint _24583;
                                        uint _24593;
                                        bool _25205;
                                        int _25219;
                                        if (_8439 ? _8732 : (_8445 ? _8732 : true))
                                        {
                                            _24353 = _8620;
                                            _24364 = asuint(clamp(sqrt(_8727), 0.0f, 1.0f));
                                            _24375 = _8689;
                                            _24386 = _8431;
                                            _24397 = _8432;
                                            _24408 = _8433;
                                            _24419 = _8434;
                                            _24430 = _8435;
                                            _24441 = _8436;
                                            _24452 = _8437;
                                            _24463 = _4259;
                                            _24473 = _4259;
                                            _24483 = _4259;
                                            _24493 = _4259;
                                            _24503 = _4259;
                                            _24513 = _4259;
                                            _24523 = _4259;
                                            _24533 = _4259;
                                            _24543 = _4259;
                                            _24553 = _4259;
                                            _24563 = _4259;
                                            _24573 = _4259;
                                            _24583 = _4259;
                                            _24593 = _4259;
                                            _25205 = true;
                                            _25219 = _25218;
                                        }
                                        else
                                        {
                                            float _8735 = asfloat(_8427);
                                            float _8736 = 1.0f - _8735;
                                            float _8738 = _8736 - asfloat(_8426);
                                            uint _8859;
                                            uint _8860;
                                            if (_8506)
                                            {
                                                _8859 = 4294967295u;
                                                _8860 = asuint(_8686);
                                            }
                                            else
                                            {
                                                uint _8741 = 7u & _8428;
                                                uint _8779 = (_8741 << 2u) + 52u;
                                                _8859 = _rhH.primitive; // triangle +52 / +56 by the pointer's kind: CommittedPrimitiveIndex
                                                _8860 = _8779;
                                            }
                                            uint _8867 = min(asuint(asfloat(_54.Load<uint>((_2964 >> 2u) * 4 + 0))), 999999u);
                                            uint _8881 = asuint(asfloat(heap_srv_raw(_8867).Load<uint>(shifted(_8867, (min((_8621 + 24u), 2147483584u) >> 2u) * 4 + 0))));
                                            uint _8882 = asuint(asfloat(heap_srv_raw(_8867).Load<uint>(shifted(_8867, (min((_8621 + 12u), 2147483584u) >> 2u) * 4 + 0)))) << 5u;
                                            bool _8883 = int(0u) > int(_8881);
                                            bool _8884 = !_8883;
                                            uint _9005;
                                            uint _9006;
                                            uint _9007;
                                            uint _9008;
                                            if (_8439 ? _8884 : (_8445 ? _8884 : true))
                                            {
                                                _9005 = _8882;
                                                _9006 = _8881;
                                                _9007 = _8859;
                                                _9008 = _8860;
                                            }
                                            else
                                            {
                                                uint _8889 = min(min((_8882 >> 5u), 606782u), 999999u);
                                                uint _8892 = min(0u, 2147483584u) >> 2u;
                                                float2 _8899 = asfloat(uint2(heap_srv_raw(NonUniformResourceIndex(_8889)).Load<uint>(shifted(_8889, _8892 * 4 + 0)), heap_srv_raw(NonUniformResourceIndex(_8889)).Load<uint>(shifted(_8889, (_8892 + 1u) * 4 + 0))));
                                                uint _8906 = ((asuint(_8899.x) << 4u) & 2097136u) | 12u;
                                                uint _8914 = asuint(asfloat(heap_srv_raw(NonUniformResourceIndex(_8889)).Load<uint>(shifted(_8889, (min(((_8859 << 2u) + _8906), 2147483584u) >> 2u) * 4 + 0))));
                                                uint _8919 = min((12u + (32752u & (_8914 >> 17u))), 2147483584u) >> 2u;
                                                float2 _8926 = asfloat(uint2(heap_srv_raw(NonUniformResourceIndex(_8889)).Load<uint>(shifted(_8889, _8919 * 4 + 0)), heap_srv_raw(NonUniformResourceIndex(_8889)).Load<uint>(shifted(_8889, (_8919 + 1u) * 4 + 0))));
                                                uint _8939 = (_8906 + (asuint(_8899.y) << 2u)) + ((((asuint(_8926.x) << 2u) & 65536u) | (65535u & asuint(_8926.y))) << 1u);
                                                uint _8941 = _8939 + (254u & (_8914 << 1u));
                                                uint _8948 = asuint(asfloat(heap_srv_raw(NonUniformResourceIndex(_8889)).Load<uint>(shifted(_8889, (min((2147483644u & _8941), 2147483584u) >> 2u) * 4 + 0))));
                                                uint _8955 = _8939 + (254u & (_8914 >> 6u));
                                                bool _8960 = _8636 && (_8705 && (_8731 && (_8883 && (1u == (1u & (_8941 >> 1u))))));
                                                uint _8970 = asuint(asfloat(heap_srv_raw(NonUniformResourceIndex(_8889)).Load<uint>(shifted(_8889, (min((2147483644u & _8955), 2147483584u) >> 2u) * 4 + 0))));
                                                uint _8977 = _8939 + (254u & (_8914 >> 13u));
                                                bool _8983 = _8636 && (_8705 && (_8731 && (_8883 && (1u == (1u & (_8955 >> 1u))))));
                                                uint _8992 = asuint(asfloat(heap_srv_raw(NonUniformResourceIndex(_8889)).Load<uint>(shifted(_8889, (min((2147483644u & _8977), 2147483584u) >> 2u) * 4 + 0))));
                                                uint _8996 = 1u & (_8977 >> 1u);
                                                bool _9001 = _8636 && (_8705 && (_8731 && (_8883 && (1u == _8996))));
                                                _9005 = _8996;
                                                _9006 = (_8439 ? _8960 : (_8445 && _8960)) ? (_8948 >> 16u) : (65535u & _8948);
                                                _9007 = (_8439 ? _9001 : (_8445 && _9001)) ? (_8992 >> 16u) : (65535u & _8992);
                                                _9008 = (_8439 ? _8983 : (_8445 && _8983)) ? (_8970 >> 16u) : (65535u & _8970);
                                            }
                                            uint _9034;
                                            uint _9035;
                                            uint _9036;
                                            if (_8439 ? _8883 : (_8445 ? _8883 : true))
                                            {
                                                _9034 = _9006;
                                                _9035 = _9007;
                                                _9036 = _9008;
                                            }
                                            else
                                            {
                                                uint _9014 = ((_9007 << 1u) + _9007) + (2147483647u & _9006);
                                                uint _9017 = min(min((_9005 >> 5u), 606782u), 999999u);
                                                _9034 = asuint(heap_buf(NonUniformResourceIndex(_9017)).Load(min(_9014, 134217727u)).x);
                                                _9035 = asuint(heap_buf(NonUniformResourceIndex(_9017)).Load(min((2u + _9014), 134217727u)).x);
                                                _9036 = asuint(heap_buf(NonUniformResourceIndex(_9017)).Load(min((1u + _9014), 134217727u)).x);
                                            }
                                            uint _9043 = min(asuint(asfloat(_54.Load<uint>((_2964 >> 2u) * 4 + 0))), 999999u);
                                            uint _9046 = min((_8621 + 28u), 2147483584u) >> 2u;
                                            float2 _9053 = asfloat(uint2(heap_srv_raw(_9043).Load<uint>(shifted(_9043, _9046 * 4 + 0)), heap_srv_raw(_9043).Load<uint>(shifted(_9043, (_9046 + 1u) * 4 + 0))));
                                            uint _9055 = asuint(_9053.x);
                                            uint _9057 = asuint(_9053.y);
                                            uint _9064 = min(min(((_8722 << 5u) >> 5u), 606782u), 999999u);
                                            uint _9070 = asuint(heap_buf(NonUniformResourceIndex(_9064)).Load(min((1u + ((_9034 + _9055) * _9057)), 134217727u)).x);
                                            uint _9073 = _9070 >> 9u;
                                            uint _9074 = _9070 >> 18u;
                                            bool _9087 = _8636 && (_8705 && (_8731 && (1u == (1u & _9070))));
                                            float _9091 = exp2(float(int((_9070 >> 27u) - 24u)));
                                            bool _9097 = _8636 && (_8705 && (_8731 && (1u == (1u & _9073))));
                                            float _9103 = _9091 * float(510u & _9070);
                                            float _9104 = _9091 * float(510u & _9073);
                                            bool _9107 = _8636 && (_8705 && (_8731 && (1u == (1u & _9074))));
                                            float _9111 = _9091 * float(510u & _9074);
                                            float _9113 = _9103 * asfloat((_8439 ? _9087 : (_8445 && _9087)) ? 3212836864u : 1065353216u);
                                            float _9115 = asfloat((_8439 ? _9097 : (_8445 && _9097)) ? 3212836864u : 1065353216u) * _9104;
                                            float _9117 = asfloat((_8439 ? _9107 : (_8445 && _9107)) ? 3212836864u : 1065353216u) * _9111;
                                            float _9118 = _8738 * _9113;
                                            float _9119 = _9118 + 0.0f;
                                            float _9120 = _8738 * _9115;
                                            float _9121 = _9120 + 0.0f;
                                            float _9123 = _8738 * _9117;
                                            float _9124 = _9123 + 0.0f;
                                            uint _9128 = asuint(heap_buf(NonUniformResourceIndex(_9064)).Load(min((1u + ((_9036 + _9055) * _9057)), 134217727u)).x);
                                            uint _9131 = _9128 >> 18u;
                                            uint _9132 = _9128 >> 9u;
                                            uint _9141 = 1u & _9131;
                                            bool _9145 = _8636 && (_8705 && (_8731 && (1u == (1u & _9128))));
                                            float _9149 = exp2(float(int((_9128 >> 27u) - 24u)));
                                            bool _9156 = _8636 && (_8705 && (_8731 && (1u == (1u & _9132))));
                                            float _9161 = _9149 * float(510u & _9128);
                                            float _9162 = _9149 * float(510u & _9132);
                                            bool _9165 = _8636 && (_8705 && (_8731 && (1u == _9141)));
                                            float _9169 = _9149 * float(510u & _9131);
                                            float _9172 = _9161 * asfloat((_8439 ? _9145 : (_8445 && _9145)) ? 3212836864u : 1065353216u);
                                            float _9174 = asfloat((_8439 ? _9156 : (_8445 && _9156)) ? 3212836864u : 1065353216u) * _9162;
                                            float _9176 = asfloat((_8439 ? _9165 : (_8445 && _9165)) ? 3212836864u : 1065353216u) * _9169;
                                            float _9177 = _8735 * _9172;
                                            float _9178 = _9177 + _9119;
                                            float _9180 = _8735 * _9174;
                                            float _9181 = _9180 + _9121;
                                            float _9183 = _8735 * _9176;
                                            float _9184 = _9183 + _9124;
                                            _24353 = _4259;
                                            _24364 = _4259;
                                            _24375 = _4259;
                                            _24386 = _4259;
                                            _24397 = _4259;
                                            _24408 = _4259;
                                            _24419 = _4259;
                                            _24430 = _4259;
                                            _24441 = _4259;
                                            _24452 = _4259;
                                            _24463 = _8620;
                                            _24473 = asuint(_9184);
                                            _24483 = asuint(_9178);
                                            _24493 = asuint(_9181);
                                            _24503 = asuint(heap_buf(NonUniformResourceIndex(_9064)).Load(min((1u + ((_9035 + _9055) * _9057)), 134217727u)).x);
                                            _24513 = _8426;
                                            _24523 = _9141;
                                            _24533 = _8431;
                                            _24543 = _8432;
                                            _24553 = _9057;
                                            _24563 = _8434;
                                            _24573 = _8435;
                                            _24583 = asuint(_8738);
                                            _24593 = _8437;
                                            _25205 = false;
                                            _25219 = 0;
                                        }
                                        _24354 = _24353;
                                        _24365 = _24364;
                                        _24376 = _24375;
                                        _24387 = _24386;
                                        _24398 = _24397;
                                        _24409 = _24408;
                                        _24420 = _24419;
                                        _24431 = _24430;
                                        _24442 = _24441;
                                        _24453 = _24452;
                                        _24464 = _24463;
                                        _24474 = _24473;
                                        _24484 = _24483;
                                        _24494 = _24493;
                                        _24504 = _24503;
                                        _24514 = _24513;
                                        _24524 = _24523;
                                        _24534 = _24533;
                                        _24544 = _24543;
                                        _24554 = _24553;
                                        _24564 = _24563;
                                        _24574 = _24573;
                                        _24584 = _24583;
                                        _24594 = _24593;
                                        _25206 = _25205;
                                        _25220 = _25219;
                                    }
                                    _24355 = _24354;
                                    _24366 = _24365;
                                    _24377 = _24376;
                                    _24388 = _24387;
                                    _24399 = _24398;
                                    _24410 = _24409;
                                    _24421 = _24420;
                                    _24432 = _24431;
                                    _24443 = _24442;
                                    _24454 = _24453;
                                    _24465 = _24464;
                                    _24475 = _24474;
                                    _24485 = _24484;
                                    _24495 = _24494;
                                    _24505 = _24504;
                                    _24515 = _24514;
                                    _24525 = _24524;
                                    _24535 = _24534;
                                    _24545 = _24544;
                                    _24555 = _24554;
                                    _24565 = _24564;
                                    _24575 = _24574;
                                    _24585 = _24584;
                                    _24595 = _24594;
                                    _25207 = _25206;
                                    _25221 = _25220;
                                }
                                _24241 = _4259;
                                _24249 = _4259;
                                _24257 = _4259;
                                _24265 = _4259;
                                _24273 = _4259;
                                _24281 = _4259;
                                _24289 = _4259;
                                _24297 = _4259;
                                _24305 = _4259;
                                _24313 = _4259;
                                _24321 = _4259;
                                _24329 = _4259;
                                _24337 = _4259;
                                _24345 = _4259;
                                _24356 = _24355;
                                _24367 = _24366;
                                _24378 = _24377;
                                _24389 = _24388;
                                _24400 = _24399;
                                _24411 = _24410;
                                _24422 = _24421;
                                _24433 = _24432;
                                _24444 = _24443;
                                _24455 = _24454;
                                _24466 = _24465;
                                _24476 = _24475;
                                _24486 = _24485;
                                _24496 = _24495;
                                _24506 = _24505;
                                _24516 = _24515;
                                _24526 = _24525;
                                _24536 = _24535;
                                _24546 = _24545;
                                _24556 = _24555;
                                _24566 = _24565;
                                _24576 = _24575;
                                _24586 = _24585;
                                _24596 = _24595;
                                _25208 = _25207;
                                _25222 = _25221;
                            }
                            _24242 = _24241;
                            _24250 = _24249;
                            _24258 = _24257;
                            _24266 = _24265;
                            _24274 = _24273;
                            _24282 = _24281;
                            _24290 = _24289;
                            _24298 = _24297;
                            _24306 = _24305;
                            _24314 = _24313;
                            _24322 = _24321;
                            _24330 = _24329;
                            _24338 = _24337;
                            _24346 = _24345;
                            _24357 = _24356;
                            _24368 = _24367;
                            _24379 = _24378;
                            _24390 = _24389;
                            _24401 = _24400;
                            _24412 = _24411;
                            _24423 = _24422;
                            _24434 = _24433;
                            _24445 = _24444;
                            _24456 = _24455;
                            _24467 = _24466;
                            _24477 = _24476;
                            _24487 = _24486;
                            _24497 = _24496;
                            _24507 = _24506;
                            _24517 = _24516;
                            _24527 = _24526;
                            _24537 = _24536;
                            _24547 = _24546;
                            _24557 = _24556;
                            _24567 = _24566;
                            _24577 = _24576;
                            _24587 = _24586;
                            _24597 = _24596;
                            _25209 = _25208;
                            _25223 = _25222;
                        }
                        else
                        {
                            _24242 = _4259;
                            _24250 = _4259;
                            _24258 = _4259;
                            _24266 = _4259;
                            _24274 = _4259;
                            _24282 = _4259;
                            _24290 = _4259;
                            _24298 = _4259;
                            _24306 = _4259;
                            _24314 = _4259;
                            _24322 = _4259;
                            _24330 = _4259;
                            _24338 = _4259;
                            _24346 = _4259;
                            _24357 = _4259;
                            _24368 = _4259;
                            _24379 = _4259;
                            _24390 = _4259;
                            _24401 = _4259;
                            _24412 = _4259;
                            _24423 = _4259;
                            _24434 = _4259;
                            _24445 = _4259;
                            _24456 = _4259;
                            _24467 = _4259;
                            _24477 = _4259;
                            _24487 = _4259;
                            _24497 = _4259;
                            _24507 = _4259;
                            _24517 = _4259;
                            _24527 = _4259;
                            _24537 = _4259;
                            _24547 = _4259;
                            _24557 = _4259;
                            _24567 = _4259;
                            _24577 = _4259;
                            _24587 = _4259;
                            _24597 = _4259;
                            _25209 = false;
                            _25223 = _25218;
                        }
                        _24245 = _24242;
                        _24253 = _24250;
                        _24261 = _24258;
                        _24269 = _24266;
                        _24277 = _24274;
                        _24285 = _24282;
                        _24293 = _24290;
                        _24301 = _24298;
                        _24309 = _24306;
                        _24317 = _24314;
                        _24325 = _24322;
                        _24333 = _24330;
                        _24341 = _24338;
                        _24349 = _24346;
                        _24363 = _24357;
                        _24374 = _24368;
                        _24385 = _24379;
                        _24396 = _24390;
                        _24407 = _24401;
                        _24418 = _24412;
                        _24429 = _24423;
                        _24440 = _24434;
                        _24451 = _24445;
                        _24462 = _24456;
                        _15337 = _24467;
                        _15338 = _24477;
                        _15339 = _24487;
                        _15340 = _24497;
                        _15341 = _24507;
                        _15342 = _24517;
                        _15343 = _24527;
                        _15344 = _24537;
                        _15345 = _24547;
                        _15346 = _24557;
                        _15347 = _24567;
                        _15348 = _24577;
                        _15349 = _24587;
                        _15350 = _24597;
                        _25215 = _25209;
                        _24088 = _25223;
                    }
                    uint _15399;
                    uint _15400;
                    uint _15401;
                    uint _15402;
                    uint _15403;
                    uint _15404;
                    uint _15405;
                    uint _15406;
                    uint _15407;
                    uint _15408;
                    bool _24083;
                    switch (_24088)
                    {
                        case 0:
                        {
                            uint _15352 = _15341 >> 9u;
                            uint _15354 = _15341 >> 18u;
                            float _15366 = exp2(float(int((_15341 >> 27u) - 24u)));
                            float _15371 = _15366 * float(510u & _15352);
                            float _15372 = _15366 * float(510u & _15341);
                            float _15373 = _15366 * float(510u & _15354);
                            float _15376 = asfloat((1u == (1u & _15352)) ? 3212836864u : 1065353216u) * _15371;
                            float _15378 = _15372 * asfloat((1u == (1u & _15341)) ? 3212836864u : 1065353216u);
                            float _15380 = asfloat((1u == (1u & _15354)) ? 3212836864u : 1065353216u) * _15373;
                            float _15381 = asfloat(_15342);
                            float _15383 = _15381 * _15376;
                            float _15384 = _15383 + asfloat(_15340);
                            float _15386 = _15381 * _15378;
                            float _15387 = _15386 + asfloat(_15339);
                            float _15389 = _15381 * _15380;
                            float _15390 = _15389 + asfloat(_15338);
                            float _15391 = _15384 * _15384;
                            float _15392 = _15387 * _15387;
                            float _15393 = _15392 + _15391;
                            float _15394 = _15390 * _15390;
                            float _15395 = _15394 + _15393;
                            _15399 = _15337;
                            _15400 = asuint(clamp(sqrt(_15395), 0.0f, 1.0f));
                            _15401 = _15343;
                            _15402 = _15344;
                            _15403 = _15345;
                            _15404 = _15346;
                            _15405 = _15347;
                            _15406 = _15348;
                            _15407 = _15349;
                            _15408 = _15350;
                            _24083 = true;
                            break;
                        }
                        case 1:
                        {
                            return;
                        }
                        default:
                        {
                            _15399 = _24363;
                            _15400 = _24374;
                            _15401 = _24385;
                            _15402 = _24396;
                            _15403 = _24407;
                            _15404 = _24418;
                            _15405 = _24429;
                            _15406 = _24440;
                            _15407 = _24451;
                            _15408 = _24462;
                            _24083 = _25215;
                            break;
                        }
                    }
                    uint _24246;
                    uint _24254;
                    uint _24262;
                    uint _24270;
                    uint _24278;
                    uint _24286;
                    uint _24294;
                    uint _24302;
                    uint _24310;
                    uint _24318;
                    uint _24326;
                    uint _24334;
                    uint _24342;
                    uint _24350;
                    if (_24083)
                    {
                        float _15410 = 0.0f + asfloat(_15400);
                        _24246 = _2753;
                        _24254 = _2754;
                        _24262 = _2755;
                        _24270 = _15399;
                        _24278 = 0u;
                        _24286 = _15401;
                        _24294 = _15402;
                        _24302 = _15403;
                        _24310 = asuint(_15410);
                        _24318 = _15404;
                        _24326 = _15405;
                        _24334 = _15406;
                        _24342 = _15407;
                        _24350 = _15408;
                    }
                    else
                    {
                        _24246 = _24245;
                        _24254 = _24253;
                        _24262 = _24261;
                        _24270 = _24269;
                        _24278 = _24277;
                        _24286 = _24285;
                        _24294 = _24293;
                        _24302 = _24301;
                        _24310 = _24309;
                        _24318 = _24317;
                        _24326 = _24325;
                        _24334 = _24333;
                        _24342 = _24341;
                        _24350 = _24349;
                    }
                    _24247 = _24246;
                    _24255 = _24254;
                    _24263 = _24262;
                    _24271 = _24270;
                    _24279 = _24278;
                    _24287 = _24286;
                    _24295 = _24294;
                    _24303 = _24302;
                    _24311 = _24310;
                    _24319 = _24318;
                    _24327 = _24326;
                    _24335 = _24334;
                    _24343 = _24342;
                    _24351 = _24350;
                }
                _24248 = _24247;
                _24256 = _24255;
                _24264 = _24263;
                _24272 = _24271;
                _24280 = _24279;
                _24288 = _24287;
                _24296 = _24295;
                _24304 = _24303;
                _24312 = _24311;
                _24320 = _24319;
                _24328 = _24327;
                _24336 = _24335;
                _24344 = _24343;
                _24352 = _24351;
            }
            _15424 = _24248;
            _15425 = _24256;
            _15426 = _24264;
            _15427 = _24272;
            _15428 = _24280;
            _15429 = _24288;
            _15430 = _24296;
            _15431 = _24304;
            _15432 = _24312;
            _15433 = _24320;
            _15434 = _24328;
            _15435 = _24336;
            _15436 = _24344;
            _15437 = _24352;
        }
        float _15438 = _1902 - _965;
        float _15439 = _1896 - _947;
        float _15440 = _1908 - _953;
        uint _15441 = _209 + 128u;
        uint _15450 = min(asuint(asfloat(_54.Load<uint>((_180 >> 2u) * 4 + 0))), 999999u);
        float _15458 = _15438 * _15438;
        uint _15464 = asuint(asfloat(heap_srv_raw(_15450).Load<uint>(shifted(_15450, (min(_15441, 2147483584u) >> 2u) * 4 + 0))));
        uint4 _15481 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_126 >> 2u) * 4 + 0))), 12u));
        float _15484 = _15439 * _15439;
        float _15485 = _15484 + _15458;
        float _15486 = _15440 * _15440;
        float _15487 = _15486 + _15485;
        float2 _15491 = spvUnpackHalf2x16(_15464 & 65535u);
        float _15492 = _15491.x;
        uint _15493 = asuint(_15492);
        float2 _15495 = spvUnpackHalf2x16((_15464 >> 16u) & 65535u);
        float _15496 = _15495.x;
        uint _15497 = asuint(_15496);
        float _15498 = 1.0f / sqrt(_15487);
        float _15505 = (((_15493 | _15497) & 2147483647u) == 0u) ? asfloat(_15493 & _15497) : max(_15492, _15496);
        uint _15507 = asuint(_15505);
        float _15515 = asfloat(_15481.x) * _938;
        float _15516 = 8.0f * _15515;
        float _15517 = asfloat(_15427);
        float _15518 = _15517 * _15498;
        float _15519 = ((((_15507 | 953267991u) & 2147483647u) == 0u) ? asfloat(_15507 & 953267991u) : max(_15505, 9.9999997473787516355514526367188e-05f)) * _15518;
        float _15524 = ((asuint(_15519) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _15519);
        float _15525 = 0.0199999995529651641845703125f * _15524;
        uint _15527 = asuint(_15525);
        uint _15535 = WaveReadLaneFirst(asuint(asfloat(heap_srv_raw(_15450).Load<uint>(shifted(_15450, (min(((_205 * 512u) + 108u), 2147483584u) >> 2u) * 4 + 0)))));
        float _15546 = asfloat(_15432) + asfloat((((_15535 >> 22u) & 1u) != 0u) ? asuint(spvUnpackHalf2x16(asuint(asfloat(heap_srv_raw(_15450).Load<uint>(shifted(_15450, (min((_15441 + 4u), 2147483584u) >> 2u) * 4 + 0)))) & 65535u).x) : 0u);
        uint _15568;
        if ((_15546 > ((((981668463u | _15527) & 2147483647u) == 0u) ? asfloat(981668463u & _15527) : max(0.001000000047497451305389404296875f, _15525))) && (_15546 > _15516))
        {
            _15568 = 4294967295u;
        }
        else
        {
            _15568 = (asuint(table_cbv(asuint(asfloat(_54.Load<uint>((min((((_119 + 5824u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 13u)).y != 0u) ? 4294967295u : 0u;
        }
        uint _15573 = min((((_119 + 3520u) >> 5u) << 2u), 2147483584u);
        uint4 _15575 = WaveActiveBallot(4294967295u == _15568);
        uint _15579 = uint(countbits(_15575.x) != 0u);
        bool _15581 = _15579 != 0u;
        uint _15587 = min(asuint(asfloat(_54.Load<uint>((_260 >> 2u) * 4 + 0))), 999999u);
        bool _15594 = ((_15535 >> 21u) & 1u) != 0u;
        uint _15600 = min(asuint(asfloat(_54.Load<uint>((_180 >> 2u) * 4 + 0))), 999999u);
        heap_rwtex2d_float(_15587)[uint2(_287, _286)] = asfloat(_15581 ? 2u : 0u).x;
        float4 _15611 = heap_rwtex2d_float(_15587)[uint2(_287, _286)].xxxx;
        uint _15614 = asuint(_15611.x);
        uint _15617 = (asuint(asfloat(heap_srv_raw(_15600).Load<uint>(shifted(_15600, (min((_209 + 52u), 2147483584u) >> 2u) * 4 + 0)))) >> 16u) & 511u;
        heap_rwtex2d_float(_15587)[uint2(_287, _286)] = asfloat(_15614 | (16u & _304)).x;
        uint _15622 = _15581 ? 0u : 1065353216u;
        uint _15625 = (WaveGetLaneIndex() & 3u) << 1u;
        uint _15629 = WaveGetLaneIndex() & 4294967292u;
        uint _15630 = _15629 | ((177u >> _15625) & 3u);
        uint _15631 = WaveReadLaneAt(_15428, _15630);
        uint _15633 = WaveReadLaneAt(_15622, _15630);
        uint _15636 = _15629 | ((27u >> _15625) & 3u);
        uint _15637 = WaveReadLaneAt(_15622, _15636);
        uint _15641 = _15629 | ((78u >> _15625) & 3u);
        uint _15642 = WaveReadLaneAt(_15622, _15641);
        uint _15643 = WaveReadLaneAt(_15428, _15636);
        uint _15644 = WaveReadLaneAt(_15428, _15641);
        uint _15645 = WaveReadLaneAt(_939, _15630);
        uint _15646 = WaveReadLaneAt(_939, _15636);
        uint _15647 = WaveReadLaneAt(_939, _15641);
        uint _22179;
        uint _22180;
        uint _22181;
        uint _22182;
        uint _22183;
        uint _22184;
        uint _22185;
        uint _22186;
        uint _22187;
        uint _22188;
        uint _22189;
        uint _22190;
        uint _22191;
        uint _22192;
        uint _22193;
        uint _22194;
        uint _22195;
        uint _22196;
        if ((_15579 == 0u) ? (_15594 ? (!(_15617 < 511u)) : true) : true)
        {
            uint _21687;
            uint _21689;
            uint _21693;
            uint _21697;
            uint _21699;
            uint _21701;
            uint _21703;
            uint _21705;
            uint _21713;
            uint _21719;
            uint _21941;
            uint _21944;
            float _21984;
            float _21987;
            uint _21989;
            uint _21990;
            uint _21991;
            uint _21992;
            uint _21993;
            uint _21994;
            bool _22008;
            bool _22014;
            bool _22016;
            bool _22019;
            bool _22021;
            bool _22023;
            bool _22025;
            uint _21685;
            uint _21691;
            uint _21695;
            uint _21707;
            uint _21709;
            uint _21711;
            uint _21715;
            uint _21717;
            uint _22156;
            uint _21680 = 0u;
            uint _21682 = 0u;
            uint _21684 = _412;
            uint _21686 = _543;
            uint _21688 = _544;
            uint _21690 = _15614;
            uint _21692 = _15424;
            uint _21694 = _15425;
            uint _21696 = _15426;
            uint _21698 = 0u;
            uint _21700 = _15429;
            uint _21702 = 0u;
            uint _21704 = _15430;
            uint _21706 = _15431;
            uint _21708 = _15432;
            uint _21710 = _15433;
            uint _21712 = _15434;
            uint _21714 = _15435;
            uint _21716 = _15436;
            uint _21718 = _15437;
            uint _21723;
            float _21734;
            float _21762;
            bool _21773;
            bool _21777;
            bool _21783;
            uint _21784;
            bool _21785;
            bool _21788;
            uint _21789;
            bool _21790;
            uint _21791;
            bool _21792;
            uint _21793;
            bool _21794;
            uint _21798;
            uint _21799;
            uint _21800;
            uint _21801;
            uint _21802;
            bool _21809;
            bool _21818;
            bool _21827;
            for (;;)
            {
                uint _21722 = (_21682 & 3u) + _545;
                _21723 = (_21682 >> 2u) + _546;
                uint _21729 = min(asuint(asfloat(_54.Load<uint>((_344 >> 2u) * 4 + 0))), 999999u);
                _21734 = asfloat(heap_srv_raw(_21729).Load<uint>(shifted(_21729, (_443 >> 2u) * 4 + 0)));
                uint _21761 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_368 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_21722, _21723), 0u)).y);
                _21762 = asfloat(heap_srv_raw(_21729).Load<uint>(shifted(_21729, (_448 >> 2u) * 4 + 0))) + 1.0f;
                float _21763 = _21762 - heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15573 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_21722, _21723), 0u)).x;
                float _21767 = 1.0f / _21763;
                float _21772 = _21734 * _21767;
                _21773 = _21734 == 0.0f;
                float _21776 = (_21773 || (_21767 == 0.0f)) ? 0.0f : _21772;
                _21777 = _21682 == 0u;
                float _21780 = (-0.0f) - _21776;
                float _21781 = ((1u == (3u & _21761)) || ((2u == (7u & _21761)) || (1u == (1u & (_21761 >> 6u))))) ? _21780 : _21776;
                uint _21782 = asuint(_21781);
                _21783 = _21682 == 2u;
                _21784 = _21777 ? 0u : _21690;
                _21785 = _21682 == 3u;
                float _21787 = 1.0f / abs(_21781);
                _21788 = _21682 == 4u;
                _21789 = _21783 ? 0u : _21706;
                _21790 = _21682 == 5u;
                _21791 = _21785 ? 0u : _21708;
                _21792 = _21682 == 6u;
                _21793 = 2147483647u & _21782;
                _21794 = _21682 == 7u;
                float _21796 = (-0.0f) - abs(_938);
                _21798 = 2147483647u & _939;
                _21799 = _21788 ? 0u : _21710;
                _21800 = _21790 ? 0u : _21714;
                _21801 = _21792 ? 0u : _21716;
                _21802 = _21794 ? 0u : _21684;
                bool _21804 = 0.0199999995529651641845703125f > abs(mad(_21796, _21787, 1.0f));
                _21809 = 0.0f > _938;
                _21818 = 0.0f < _938;
                _21827 = 4294967295u == (_21804 ? ((_21804 && ((_21804 ? ((_21804 ? ((_21804 && (0.0f > _21781)) ? 4294967295u : 0u) : _21716) + uint(_21804 && (0.0f < _21781))) : _21716) != (_21804 ? ((_21804 ? ((_21804 && _21809) ? 4294967295u : 0u) : 4294967295u) + uint(_21804 && _21818)) : _21782))) ? 4294967295u : 0u) : 4294967295u);
                uint _21928;
                uint _21929;
                uint _21930;
                uint _21931;
                uint _21932;
                uint _21933;
                uint _21934;
                if (_21827)
                {
                    float _21830 = 1.0f / abs(asfloat(_15645));
                    float _21831 = asfloat(_15631);
                    float _21832 = 0.25f * _21831;
                    bool _21833 = _21831 == 0.0f;
                    float _21836 = 1.0f / asfloat(_21798);
                    float _21837 = asfloat(_15428);
                    float _21841 = 1.0f / abs(asfloat(_15647));
                    float _21843 = (-0.0f) - asfloat(_21793);
                    float _21845 = asfloat(_15644);
                    float _21849 = 1.0f / abs(asfloat(_15646));
                    bool _21852 = 0.02500000037252902984619140625f > abs(mad(_21843, _21830, 1.0f));
                    float _21853 = asfloat(_15643);
                    bool _21858 = 0.02500000037252902984619140625f > abs(mad(_21843, _21836, 1.0f));
                    bool _21861 = 0.02500000037252902984619140625f > abs(mad(_21843, _21841, 1.0f));
                    bool _21865 = 0.02500000037252902984619140625f > abs(mad(_21843, _21849, 1.0f));
                    uint _21917;
                    uint _21918;
                    if (_21852 ? false : (_21858 ? false : (_21861 ? false : (!_21865))))
                    {
                        _21917 = asuint(mad(0.25f, _21853, mad(0.25f, _21845, mad(0.25f, _21837, _21833 ? 0.0f : _21832))));
                        _21918 = 0u;
                    }
                    else
                    {
                        float _21872 = asfloat(_21858 ? 1065353216u : 0u);
                        float _21873 = asfloat(_21852 ? 1065353216u : 0u);
                        float _21874 = _21872 + _21873;
                        float _21875 = asfloat(_21865 ? 1065353216u : 0u);
                        float _21876 = asfloat(_21861 ? 1065353216u : 0u);
                        float _21877 = _21875 + _21876;
                        float _21878 = _21874 + _21877;
                        float _21879 = 1.0f / _21878;
                        float _21880 = _21879 * _21873;
                        bool _21881 = _21879 == 0.0f;
                        float _21884 = (_21881 || (_21873 == 0.0f)) ? 0.0f : _21880;
                        float _21885 = _21879 * _21872;
                        float _21888 = (_21881 || (_21872 == 0.0f)) ? 0.0f : _21885;
                        float _21889 = _21879 * _21876;
                        float _21892 = (_21881 || (_21876 == 0.0f)) ? 0.0f : _21889;
                        float _21893 = _21879 * _21875;
                        float _21896 = (_21881 || (_21875 == 0.0f)) ? 0.0f : _21893;
                        float _21897 = _21831 * _21884;
                        bool _21898 = _21884 == 0.0f;
                        float _21901 = asfloat(_15633);
                        float _21902 = _21901 * _21884;
                        _21917 = asuint(mad(_21853, _21896, mad(_21845, _21892, mad(_21837, _21888, (_21833 || _21898) ? 0.0f : _21897))));
                        _21918 = asuint(mad(asfloat(_15637), _21896, mad(asfloat(_15642), _21892, mad(asfloat(_15622), _21888, ((_21901 == 0.0f) || _21898) ? 0.0f : _21902))));
                    }
                    uint _21920 = uint(asfloat(_21918));
                    _21928 = _21794 ? _21920 : _21684;
                    _21691 = _21777 ? _21920 : _21690;
                    _21929 = _21792 ? _21920 : _21716;
                    _21930 = _21783 ? _21920 : _21706;
                    _21931 = _21788 ? _21920 : _21710;
                    _21932 = _21790 ? _21920 : _21714;
                    _21933 = _21917;
                    _21934 = _21785 ? _21920 : _21708;
                }
                else
                {
                    _21928 = _21802;
                    _21691 = _21784;
                    _21929 = _21801;
                    _21930 = _21789;
                    _21931 = _21799;
                    _21932 = _21800;
                    _21933 = _15428;
                    _21934 = _21791;
                }
                _21941 = uint((uint64_t(_21682) | (uint64_t(uint(int(_21682) >> int(31u))) << 32ull)) << 2ull);
                _21944 = _21682 + 1u;
                uint _21946 = (_21944 & 3u) + _545;
                uint _21948 = ((_21941 + 54640u) - 54512u) >> 2u;
                uint _21975 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_368 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_21946, _21723), 0u)).y);
                float _21976 = asfloat(_86[(_21948 > 83u) ? 83u : _21948]);
                float _21977 = asfloat(_21933);
                float _21978 = _21976 * _21977;
                float _21982 = ((_21976 == 0.0f) || (_21977 == 0.0f)) ? 0.0f : _21978;
                _21984 = mad(_21976, _21977, asfloat(_21702));
                _21987 = mad(_21982, _21982, asfloat(_21698));
                uint _21988 = uint(mad(_21982, 255.0f, 0.5f));
                _21989 = _21785 ? _21988 : _21686;
                _21990 = _21794 ? _21988 : _21700;
                _21991 = _21788 ? _21988 : _21712;
                _21992 = _21790 ? _21988 : _21718;
                _21693 = _21777 ? _21988 : _21692;
                _21993 = _21783 ? _21988 : _21688;
                _21994 = _21792 ? _21988 : _21704;
                float _21995 = _21762 - heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15573 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_21946, _21723), 0u)).x;
                float _21999 = 1.0f / _21995;
                float _22004 = _21734 * _21999;
                float _22007 = (_21773 || (_21999 == 0.0f)) ? 0.0f : _22004;
                _22008 = _21944 == 1u;
                float _22011 = (-0.0f) - _22007;
                float _22012 = ((1u == (3u & _21975)) || ((2u == (7u & _21975)) || (1u == (1u & (_21975 >> 6u))))) ? _22011 : _22007;
                uint _22013 = asuint(_22012);
                _22014 = _21944 == 2u;
                _22016 = _21944 == 3u;
                float _22018 = 1.0f / abs(_22012);
                _22019 = _21944 == 4u;
                _22021 = _21944 == 5u;
                _22023 = _21944 == 6u;
                _22025 = _21944 == 7u;
                float _22027 = asfloat(_21798);
                float _22028 = (-0.0f) - _22027;
                float _22029 = mad(_22028, _22018, 1.0f);
                uint _22030 = asuint(_22029);
                bool _22035 = 0.0199999995529651641845703125f > abs(_22029);
                if (4294967295u == (_22035 ? ((_22035 && ((_22035 ? ((_22035 ? ((_22035 && (0.0f > _22012)) ? 4294967295u : 0u) : _22030) + uint(_22035 && (0.0f < _22012))) : _22030) != (_22035 ? ((_22035 ? ((_22035 && _21809) ? 4294967295u : 0u) : 4294967295u) + uint(_22035 && _21818)) : _22013))) ? 4294967295u : 0u) : 4294967295u))
                {
                    float _22059 = 1.0f / abs(asfloat(_15645));
                    float _22060 = asfloat(_15631);
                    float _22061 = 0.25f * _22060;
                    bool _22062 = _22060 == 0.0f;
                    float _22064 = 1.0f / _22027;
                    float _22065 = asfloat(_15428);
                    float _22069 = 1.0f / abs(asfloat(_15647));
                    float _22071 = (-0.0f) - asfloat(2147483647u & _22013);
                    float _22073 = asfloat(_15644);
                    float _22077 = 1.0f / abs(asfloat(_15646));
                    bool _22080 = 0.02500000037252902984619140625f > abs(mad(_22071, _22059, 1.0f));
                    float _22081 = asfloat(_15643);
                    bool _22086 = 0.02500000037252902984619140625f > abs(mad(_22071, _22064, 1.0f));
                    bool _22089 = 0.02500000037252902984619140625f > abs(mad(_22071, _22069, 1.0f));
                    bool _22093 = 0.02500000037252902984619140625f > abs(mad(_22071, _22077, 1.0f));
                    uint _22145;
                    uint _22146;
                    if (_22080 ? false : (_22086 ? false : (_22089 ? false : (!_22093))))
                    {
                        _22145 = 0u;
                        _22146 = asuint(mad(0.25f, _22081, mad(0.25f, _22073, mad(0.25f, _22065, _22062 ? 0.0f : _22061))));
                    }
                    else
                    {
                        float _22100 = asfloat(_22086 ? 1065353216u : 0u);
                        float _22101 = asfloat(_22080 ? 1065353216u : 0u);
                        float _22102 = _22100 + _22101;
                        float _22103 = asfloat(_22093 ? 1065353216u : 0u);
                        float _22104 = asfloat(_22089 ? 1065353216u : 0u);
                        float _22105 = _22103 + _22104;
                        float _22106 = _22102 + _22105;
                        float _22107 = 1.0f / _22106;
                        float _22108 = _22107 * _22101;
                        bool _22109 = _22107 == 0.0f;
                        float _22112 = (_22109 || (_22101 == 0.0f)) ? 0.0f : _22108;
                        float _22113 = _22107 * _22100;
                        float _22116 = (_22109 || (_22100 == 0.0f)) ? 0.0f : _22113;
                        float _22117 = _22107 * _22104;
                        float _22120 = (_22109 || (_22104 == 0.0f)) ? 0.0f : _22117;
                        float _22121 = _22107 * _22103;
                        float _22124 = (_22109 || (_22103 == 0.0f)) ? 0.0f : _22121;
                        float _22125 = _22060 * _22112;
                        bool _22126 = _22112 == 0.0f;
                        float _22129 = asfloat(_15633);
                        float _22130 = _22129 * _22112;
                        _22145 = asuint(mad(asfloat(_15637), _22124, mad(asfloat(_15642), _22120, mad(asfloat(_15622), _22116, ((_22129 == 0.0f) || _22126) ? 0.0f : _22130))));
                        _22146 = asuint(mad(_22081, _22124, mad(_22073, _22120, mad(_22065, _22116, (_22062 || _22126) ? 0.0f : _22125))));
                    }
                    uint _22148 = uint(asfloat(_22145));
                    _21685 = _22025 ? _22148 : _21928;
                    _21695 = _22008 ? _22148 : _21694;
                    _21707 = _22014 ? _22148 : _21930;
                    _21709 = _22016 ? _22148 : _21934;
                    _21711 = _22019 ? _22148 : _21931;
                    _21715 = _22021 ? _22148 : _21932;
                    _21717 = _22023 ? _22148 : _21929;
                    _22156 = _22146;
                }
                else
                {
                    _21685 = _22025 ? 0u : _21928;
                    _21695 = _22008 ? 0u : _21694;
                    _21707 = _22014 ? 0u : _21930;
                    _21709 = _22016 ? 0u : _21934;
                    _21711 = _22019 ? 0u : _21931;
                    _21715 = _22021 ? 0u : _21932;
                    _21717 = _22023 ? 0u : _21929;
                    _22156 = _15428;
                }
                uint _22160 = ((54644u + _21941) - 54512u) >> 2u;
                float _22165 = asfloat(_86[(_22160 > 83u) ? 83u : _22160]);
                float _22166 = asfloat(_22156);
                float _22167 = _22165 * _22166;
                float _22171 = ((_22165 == 0.0f) || (_22166 == 0.0f)) ? 0.0f : _22167;
                _21703 = asuint(mad(_22165, _22166, _21984));
                _21699 = asuint(mad(_22171, _22171, _21987));
                uint _22175 = uint(mad(_22171, 255.0f, 0.5f));
                _21687 = _22016 ? _22175 : _21989;
                _21697 = _22008 ? _22175 : _21696;
                _21689 = _22014 ? _22175 : _21993;
                _21713 = _22019 ? _22175 : _21991;
                _21719 = _22021 ? _22175 : _21992;
                _21705 = _22023 ? _22175 : _21994;
                _21701 = _22025 ? _22175 : _21990;
                uint _21683 = _21944 + 1u;
                uint _21681 = _21680 + 1u;
                if ((_21683 == 8u) || (_21681 >= 4096u))
                {
                    break;
                }
                else
                {
                    _21680 = _21681;
                    _21682 = _21683;
                    _21684 = _21685;
                    _21686 = _21687;
                    _21688 = _21689;
                    _21690 = _21691;
                    _21692 = _21693;
                    _21694 = _21695;
                    _21696 = _21697;
                    _21698 = _21699;
                    _21700 = _21701;
                    _21702 = _21703;
                    _21704 = _21705;
                    _21706 = _21707;
                    _21708 = _21709;
                    _21710 = _21711;
                    _21712 = _21713;
                    _21714 = _21715;
                    _21716 = _21717;
                    _21718 = _21719;
                    continue;
                }
            }
            _22179 = _21685;
            _22180 = _21687;
            _22181 = _21689;
            _22182 = _21691;
            _22183 = _21693;
            _22184 = _21695;
            _22185 = _21697;
            _22186 = _21699;
            _22187 = _21701;
            _22188 = _21703;
            _22189 = _21705;
            _22190 = _21707;
            _22191 = _21709;
            _22192 = _21711;
            _22193 = _21713;
            _22194 = _21715;
            _22195 = _21717;
            _22196 = _21719;
        }
        else
        {
            uint _15655 = min((((_118 + 288u) >> 5u) << 2u), 2147483584u);
            uint _15673 = min(asuint(asfloat(_54.Load<uint>((min((((_118 + 128u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
            uint _15685 = min(asuint(asfloat(_54.Load<uint>((min((((_118 + 160u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
            uint _15695 = 63u & _423;
            uint _15696 = 63u & _429;
            float _15697 = asfloat(_15426);
            float _15698 = _15697 * _15697;
            bool _15699 = _15697 == 0.0f;
            uint _15706 = min(asuint(asfloat(_54.Load<uint>((_344 >> 2u) * 4 + 0))), 999999u);
            float _15712 = asfloat(heap_srv_raw(_15706).Load<uint>(shifted(_15706, (min(4u, 2147483584u) >> 2u) * 4 + 0)));
            float _15716 = asfloat(heap_srv_raw(_15706).Load<uint>(shifted(_15706, (_443 >> 2u) * 4 + 0)));
            float _15726 = asfloat(heap_srv_raw(_15706).Load<uint>(shifted(_15706, (_513 >> 2u) * 4 + 0)));
            float _15730 = asfloat(heap_srv_raw(_15706).Load<uint>(shifted(_15706, (_519 >> 2u) * 4 + 0)));
            float _15734 = asfloat(heap_srv_raw(_15706).Load<uint>(shifted(_15706, (_525 >> 2u) * 4 + 0)));
            float _15738 = asfloat(heap_srv_raw(_15706).Load<uint>(shifted(_15706, (_531 >> 2u) * 4 + 0)));
            float _15740 = asfloat(_15425);
            uint _15742 = WaveReadLaneFirst(uint(asfloat(_15481.y)));
            float _15744 = 0.5f + float(_546);
            float _15745 = asfloat(_15424);
            float4 _15748 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15655 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_545, _546), 0u));
            uint _15774 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_368 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_545, _546), 0u)).y);
            float _15778 = rsqrt(mad(_15745, _15745, mad(_15740, _15740, _15699 ? 0.0f : _15698)));
            float _15779 = 0.5f + float(_545);
            uint _15780 = _15617 << 3u;
            float _15781 = asfloat(heap_srv_raw(_15706).Load<uint>(shifted(_15706, (_448 >> 2u) * 4 + 0))) + 1.0f;
            uint _15782 = min(_15780, 2147483584u);
            uint _15787 = asuint(asfloat(heap_srv_raw(_15673).Load<uint>(shifted(_15673, (_15782 >> 2u) * 4 + 0))));
            uint _15789 = min((_15780 + 4u), 2147483584u);
            uint _15794 = asuint(asfloat(heap_srv_raw(_15673).Load<uint>(shifted(_15673, (_15789 >> 2u) * 4 + 0))));
            uint _15799 = asuint(asfloat(heap_srv_raw(_15685).Load<uint>(shifted(_15685, (_15782 >> 2u) * 4 + 0))));
            uint _15804 = asuint(asfloat(heap_srv_raw(_15685).Load<uint>(shifted(_15685, (_15789 >> 2u) * 4 + 0))));
            float _15806 = float((_15742 & 63u) & 255u);
            float _15807 = _15778 * _15740;
            bool _15808 = _15778 == 0.0f;
            float _15811 = (_15808 || (_15740 == 0.0f)) ? 0.0f : _15807;
            float _15812 = _15778 * _15697;
            float _15814 = (_15808 || _15699) ? 0.0f : _15812;
            float _15815 = 0.61803400516510009765625f * _15806;
            float _15817 = (_15806 == 0.0f) ? 0.0f : _15815;
            float _15818 = _15748.x + _15779;
            float _15819 = _15781 - heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15573 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_545, _546), 0u)).x;
            float _15823 = _15734 * _15818;
            bool _15824 = _15734 == 0.0f;
            float _15828 = 1.0f / _15819;
            float _15830 = _15748.y + _15744;
            float _15832 = mad(_15726, (_15824 || (_15818 == 0.0f)) ? 0.0f : _15823, -0.5f);
            float _15835 = _15778 * _15745;
            float _15838 = (_15808 || (_15745 == 0.0f)) ? 0.0f : _15835;
            float _15840 = _15738 * _15830;
            bool _15841 = _15738 == 0.0f;
            uint _15845 = uint(_15832);
            float _15848 = mad(_15730, (_15841 || (_15830 == 0.0f)) ? 0.0f : _15840, -0.5f);
            float _15849 = _15716 * _15828;
            bool _15850 = _15716 == 0.0f;
            float _15853 = (_15850 || (_15828 == 0.0f)) ? 0.0f : _15849;
            float _15856 = frac(mad(0.61803400516510009765625f, _15806, heap_tex2darray(min(asuint(asfloat(_54.Load<uint>((_326 >> 2u) * 4 + 0))), 999999u)).Load(int4(uint3(_15695, _15696, 0u), 0u)).x));
            float _15858 = (_15856 >= 1.0f) ? 0.999999940395355224609375f : _15856;
            float _15862 = (-0.0f) - _15853;
            float _15863 = ((1u == (3u & _15774)) || ((2u == (7u & _15774)) || (1u == (1u & (_15774 >> 6u))))) ? _15862 : _15853;
            uint _15864 = uint(_15848);
            uint _16403;
            uint _16404;
            uint _16405;
            if ((_15787 > _15845) || (_15794 < _15845))
            {
                _16403 = _15428;
                _16404 = 0u;
                _16405 = 1065353216u;
            }
            else
            {
                uint _15866 = _142 + 1u;
                float _15871 = frac(_15832);
                float _15873 = (_15871 >= 1.0f) ? 0.999999940395355224609375f : _15871;
                uint _15874 = (_141 << 2u) & 4u;
                float _15875 = frac(_15848);
                float _15877 = (_15875 >= 1.0f) ? 0.999999940395355224609375f : _15875;
                float _15879 = 1.0f / float(_15866 & 255u);
                float _15881 = 1.0f - _15873;
                float _15883 = 1.0f - _15877;
                float _15884 = mad(_15881, _15877, _15883);
                float _15885 = 4294966784.0f * _15879;
                uint _15890 = WaveReadLaneFirst(uint((_15879 == 0.0f) ? 0.0f : _15885));
                uint _15902 = uint((uint64_t(_15845) * uint64_t(_15890 + uint((uint64_t(_15890) * uint64_t((~_142) * _15890)) >> 32ull))) >> 32ull);
                uint _15904 = _15845 - (_15902 * _15866);
                bool _15906 = _15866 <= _15904;
                uint _15909 = _15906 ? (1u + _15902) : _15902;
                uint _15914 = _15799 + _15845;
                uint _15919 = _15804 + _15864;
                float _15924 = mad(_15877, _15873, _15884);
                bool _15928 = (0.0f < _15924) || (0.0f > _15924);
                float _15929 = _15883 * _15881;
                uint _15935 = _15928 ? asuint(((_15883 == 0.0f) || (_15881 == 0.0f)) ? 0.0f : _15929) : asuint(_15881);
                float _15936 = _15924 * _15858;
                uint _15943 = _15928 ? 0u : 4294967295u;
                float _15944 = asfloat(_15928 ? asuint(((_15924 == 0.0f) || (_15858 == 0.0f)) ? 0.0f : _15936) : asuint(_15858));
                bool _15946 = _15944 > asfloat(_15935);
                bool _15948 = _15928 && _15946;
                uint _15957 = _15948 ? ((_15928 && (_15946 && (_15944 > _15883))) ? (_15948 ? ((_15928 && (_15946 && (_15944 > _15884))) ? 3u : 2u) : _15943) : 1u) : _15943;
                uint _15958 = 1u & _15957;
                uint _15959 = _15958 + ((_15874 ^ 7u) & ((_15866 <= (_15906 ? (_15904 - _15866) : _15904)) ? (1u + _15909) : _15909));
                uint _15960 = _15957 >> 1u;
                uint _15963 = _15960 + (7u & _15864);
                bool _15966 = int(7u) < int(_15963);
                uint _15972 = _15966 ? (_15963 + (_15966 ? ((_15966 ? uint(int(_15963) >> int(31u)) : _15959) >> 29u) : _15959)) : _15959;
                uint _15975 = _15966 ? (4294967288u & _15972) : _15935;
                uint _15979 = _15966 ? (_15963 - _15975) : _15963;
                uint _15999;
                uint _16000;
                if (_15966)
                {
                    _15999 = _15979;
                    _16000 = _15966 ? uint(int(_15972) >> int(3u)) : asuint(_15877);
                }
                else
                {
                    bool _15980 = int(0u) > int(_15979);
                    uint _15982 = _15980 ? (1u + _15979) : _15979;
                    uint _15988 = _15980 ? (_15982 + (_15980 ? ((_15980 ? uint(int(_15982) >> int(31u)) : _15972) >> 29u) : _15972)) : _15972;
                    _15999 = _15980 ? (7u + (_15980 ? (_15982 - (_15980 ? (4294967288u & _15988) : _15975)) : _15979)) : _15979;
                    _16000 = _15980 ? (4294967295u + (_15980 ? uint(int(_15988) >> int(3u)) : _15972)) : 0u;
                }
                uint _16013 = ((7u < _15959) ? (_15959 >> 3u) : 0u) + uint(int(_15914 + (uint(int(_15914) >> int(31u)) >> 29u)) >> int(3u));
                uint _16014 = _16000 + uint(int(_15919 + (uint(int(_15919) >> int(31u)) >> 29u)) >> int(3u));
                uint _16018 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 320u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_16013, _16014), 0u)).x);
                uint _16134;
                uint _16135;
                if (4294967295u != _16018)
                {
                    float _16033 = float(_16018);
                    float _16042 = 1.0f / asfloat((_142 != 0u) ? 1097859072u : 1132396544u);
                    float _16043 = _16033 * _16042;
                    uint _24239;
                    uint _24240;
                    if (255u < _16018)
                    {
                        uint4 _16061 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_126 >> 2u) * 4 + 0))), 5u));
                        uint _16062 = _16061.x;
                        float _16067 = 1.0f / float(_16062);
                        float _16068 = 4294966784.0f * _16067;
                        uint _16072 = WaveReadLaneFirst(uint((_16067 == 0.0f) ? 0.0f : _16068));
                        uint _16073 = 4294967040u + _16018;
                        uint _16085 = uint((uint64_t(_16073) * uint64_t(_16072 + uint((uint64_t(_16072) * uint64_t((-_16062) * _16072)) >> 32ull))) >> 32ull);
                        uint _16100 = _16073 - (_16085 * _16062);
                        bool _16101 = _16062 <= _16100;
                        uint _16103 = _16101 ? (1u + _16085) : _16085;
                        uint _16107 = (_16062 <= (_16101 ? (_16100 - _16062) : _16100)) ? (1u + _16103) : _16103;
                        uint _16117 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 224u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2((((_15874 ^ 4u) + 4u) * (_16073 - (_16107 * _16062))) + (7u & _15959), (_16107 << 3u) + _15999), 0u)).x);
                        float _16122 = float((_16117 >> 2u) & 255u);
                        float _16123 = 0.01587301678955554962158203125f * _16122;
                        float _16126 = (_16122 == 0.0f) ? 0.0f : _16123;
                        float _16130 = _16126 * _16126;
                        _24239 = asuint((_16126 == 0.0f) ? 0.0f : _16130);
                        _24240 = asuint(float((_16117 & 3u) & 255u));
                    }
                    else
                    {
                        _24239 = asuint(((_16033 == 0.0f) || (_16042 == 0.0f)) ? 0.0f : _16043);
                        _24240 = asuint(float(asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 352u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_16013, _16014), 0u)).x)));
                    }
                    _16134 = _24239;
                    _16135 = _24240;
                }
                else
                {
                    _16134 = _15428;
                    _16135 = 0u;
                }
                bool _16138 = 0u != _412;
                float _16143 = 0.5f + float(int(uint(int(_15832)) + _15958));
                float _16144 = 0.5f + float(int(uint(int(_15848)) + _15960));
                float _16145 = _15734 * _16143;
                float _16148 = (_15824 || (_16143 == 0.0f)) ? 0.0f : _16145;
                float _16149 = _15738 * _16144;
                float _16152 = (_15841 || (_16144 == 0.0f)) ? 0.0f : _16149;
                float _16153 = mad(_16148, 2.0f, -1.0f);
                bool _16157 = abs(_16153) < 1.0f;
                bool _16159 = abs(mad(_16152, 2.0f, -1.0f)) < 1.0f;
                uint _16160 = _16138 ? 4294967295u : 0u;
                uint _16395;
                uint _16396;
                uint _16397;
                uint _16398;
                if (_16157 ? (!_16159) : true)
                {
                    _16395 = _16160;
                    _16396 = _15428;
                    _16397 = 1065353216u;
                    _16398 = 0u;
                }
                else
                {
                    float _16175 = _15712 + _15712;
                    float _16176 = 1.0f / _15730;
                    float _16177 = 1.0f - mad(_15738, _16144, _16152);
                    float _16179 = asfloat(_16135);
                    float _16181 = abs(_15863);
                    float _16182 = _16181 * _16175;
                    float _16186 = ((_16181 == 0.0f) || (_16175 == 0.0f)) ? 0.0f : _16182;
                    float _16187 = _16186 * _16176;
                    float _16191 = ((_16186 == 0.0f) || (_16176 == 0.0f)) ? 0.0f : _16187;
                    float _16192 = _15779 + _15779;
                    uint _16203 = min(asuint(asfloat(_54.Load<uint>((_344 >> 2u) * 4 + 0))), 999999u);
                    float _16241 = _15744 + _15744;
                    float _16242 = mad(_16192, _15734, -1.0f);
                    float _16243 = (-0.0f) - _16241;
                    float _16244 = mad(_16243, _15738, 1.0f);
                    uint _16260 = asuint(asfloat(_54.Load<uint>((min((((_119 + 5824u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                    uint4 _16264 = asuint(table_cbv(_16260, 0u));
                    uint4 _16270 = asuint(table_cbv(_16260, 1u));
                    uint4 _16276 = asuint(table_cbv(_16260, 2u));
                    uint4 _16282 = asuint(table_cbv(_16260, 3u));
                    float _16296 = mad(asfloat(_16264.x), _16153, mad(asfloat(_16264.y), _16177, asfloat(_16264.z)));
                    float _16298 = mad(asfloat(_16270.x), _16153, mad(asfloat(_16270.y), _16177, asfloat(_16270.z)));
                    float _16300 = mad(asfloat(_16276.x), _16153, mad(asfloat(_16276.y), _16177, asfloat(_16276.z)));
                    float _16301 = abs(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 256u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).SampleLevel(_75, float2(_16148, _16152), 0.0f).x);
                    float _16302 = _16296 * _16301;
                    bool _16304 = _16301 == 0.0f;
                    float _16307 = _16298 * _16301;
                    float _16311 = _16300 * _16301;
                    float _16315 = (-0.0f) - (((_16296 == 0.0f) || _16304) ? 0.0f : _16302);
                    float _16317 = (-0.0f) - (((_16298 == 0.0f) || _16304) ? 0.0f : _16307);
                    float _16319 = (-0.0f) - (((_16300 == 0.0f) || _16304) ? 0.0f : _16311);
                    float _16322 = asfloat(_16282.x) + mad(mad(asfloat(heap_srv_raw(_16203).Load<uint>(shifted(_16203, (_453 >> 2u) * 4 + 0))), _16242, mad(_16244, asfloat(heap_srv_raw(_16203).Load<uint>(shifted(_16203, (_459 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_16203).Load<uint>(shifted(_16203, (_465 >> 2u) * 4 + 0))))), _16181, _16315);
                    float _16324 = asfloat(_16282.y) + mad(mad(asfloat(heap_srv_raw(_16203).Load<uint>(shifted(_16203, (_471 >> 2u) * 4 + 0))), _16242, mad(_16244, asfloat(heap_srv_raw(_16203).Load<uint>(shifted(_16203, (_477 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_16203).Load<uint>(shifted(_16203, (_483 >> 2u) * 4 + 0))))), _16181, _16317);
                    float _16326 = asfloat(_16282.z) + mad(mad(asfloat(heap_srv_raw(_16203).Load<uint>(shifted(_16203, (_495 >> 2u) * 4 + 0))), _16242, mad(_16244, asfloat(heap_srv_raw(_16203).Load<uint>(shifted(_16203, (_501 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_16203).Load<uint>(shifted(_16203, (_507 >> 2u) * 4 + 0))))), _16181, _16319);
                    float _16327 = _16324 * _15814;
                    bool _16328 = _16324 == 0.0f;
                    float _16332 = _16324 * _16324;
                    uint _16336 = (_16157 && (_16159 && (0.0f > _15863))) ? 1086324736u : 1108344832u;
                    float _16341 = asfloat(_16336);
                    float _16342 = _16191 * _16341;
                    float _16347 = mad(_16326, _15838, mad(_16322, _15811, (_16328 || (_15814 == 0.0f)) ? 0.0f : _16327));
                    float _16349 = (-0.0f) - _16347;
                    bool _16352 = sqrt(mad(_16349, _16347, mad(_16326, _16326, mad(_16322, _16322, _16328 ? 0.0f : _16332)))) < (((_16191 == 0.0f) || (_16341 == 0.0f)) ? 0.0f : _16342);
                    uint _16359 = (_16157 && (_16159 && ((0.0f == _16179) && _16352))) ? 0u : uint(_16157 && (_16159 && _16352));
                    bool _16360 = 0u == _16359;
                    bool _16362 = _16157 && (_16159 && _16360);
                    uint _16363 = _16362 ? _15428 : _16134;
                    bool _16366 = _16138 ? false : (!_16360);
                    float _16367 = 1.0f + _16179;
                    uint _16369 = _16366 ? asuint(_16367) : _16160;
                    float _16371 = asfloat(_16134);
                    float _16372 = asfloat(_15428) - _16371;
                    uint _16377 = 1077936128u | _16369;
                    uint _16384 = _16366 ? asuint(((_16377 & 2147483647u) == 0u) ? asfloat(_16377) : min(3.0f, asfloat(_16369))) : (_16362 ? 1065353216u : _16135);
                    float _16387 = 1.0f / asfloat(_16384);
                    _16395 = _16366 ? 0u : _16160;
                    _16396 = _16366 ? asuint(mad(asfloat(_16366 ? asuint(_16387) : _16363), asfloat(_16366 ? asuint(_16372) : _16336), _16371)) : _16363;
                    _16397 = _16384;
                    _16398 = _16359;
                }
                _16403 = _16396;
                _16404 = uint((0u == _16398) && (4294967295u == _16395));
                _16405 = _16397;
            }
            bool _16408 = 0u != _16404;
            float _16409 = abs(_15863);
            float _16410 = 1.0f / _16409;
            float _16413 = abs(_938);
            float _16414 = (-0.0f) - _16413;
            uint _16518;
            uint _16519;
            if (0u != (_16408 ? ((_16408 && (0.0199999995529651641845703125f <= abs(asfloat(_16408 ? asuint(mad(_16414, asfloat(_16408 ? asuint(_16410) : 0u), 1.0f)) : 0u)))) ? _16404 : 0u) : 0u))
            {
                float _16428 = 1.0f / abs(asfloat(_15645));
                float _16429 = asfloat(_15631);
                float _16430 = 0.25f * _16429;
                bool _16431 = _16429 == 0.0f;
                float _16433 = 1.0f / _16413;
                float _16434 = asfloat(_15428);
                float _16438 = 1.0f / abs(asfloat(_15647));
                float _16439 = (-0.0f) - _16409;
                float _16441 = asfloat(_15644);
                float _16445 = 1.0f / abs(asfloat(_15646));
                bool _16448 = 0.02500000037252902984619140625f > abs(mad(_16439, _16428, 1.0f));
                float _16450 = asfloat(_15643);
                bool _16455 = 0.02500000037252902984619140625f > abs(mad(_16439, _16433, 1.0f));
                bool _16459 = 0.02500000037252902984619140625f > abs(mad(_16439, _16438, 1.0f));
                bool _16462 = 0.02500000037252902984619140625f > abs(mad(_16439, _16445, 1.0f));
                uint _16514;
                uint _16515;
                if (_16448 ? false : (_16455 ? false : (_16459 ? false : (!_16462))))
                {
                    _16514 = 0u;
                    _16515 = asuint(mad(0.25f, _16450, mad(0.25f, _16441, mad(0.25f, _16434, _16431 ? 0.0f : _16430))));
                }
                else
                {
                    float _16469 = asfloat(_16455 ? 1065353216u : 0u);
                    float _16470 = asfloat(_16448 ? 1065353216u : 0u);
                    float _16471 = _16469 + _16470;
                    float _16472 = asfloat(_16462 ? 1065353216u : 0u);
                    float _16473 = asfloat(_16459 ? 1065353216u : 0u);
                    float _16474 = _16472 + _16473;
                    float _16475 = _16471 + _16474;
                    float _16476 = 1.0f / _16475;
                    float _16477 = _16476 * _16470;
                    bool _16478 = _16476 == 0.0f;
                    float _16481 = (_16478 || (_16470 == 0.0f)) ? 0.0f : _16477;
                    float _16482 = _16476 * _16469;
                    float _16485 = (_16478 || (_16469 == 0.0f)) ? 0.0f : _16482;
                    float _16486 = _16476 * _16473;
                    float _16489 = (_16478 || (_16473 == 0.0f)) ? 0.0f : _16486;
                    float _16490 = _16476 * _16472;
                    float _16493 = (_16478 || (_16472 == 0.0f)) ? 0.0f : _16490;
                    float _16494 = _16429 * _16481;
                    bool _16495 = _16481 == 0.0f;
                    float _16498 = asfloat(_15633);
                    float _16499 = _16498 * _16481;
                    _16514 = asuint(mad(asfloat(_15637), _16493, mad(asfloat(_15642), _16489, mad(asfloat(_15622), _16485, ((_16498 == 0.0f) || _16495) ? 0.0f : _16499))));
                    _16515 = asuint(mad(_16450, _16493, mad(_16441, _16489, mad(_16434, _16485, (_16431 || _16495) ? 0.0f : _16494))));
                }
                _16518 = uint(asfloat(_16514));
                _16519 = _16515;
            }
            else
            {
                _16518 = uint(asfloat(_16405));
                _16519 = _16403;
            }
            uint _16528 = 1u + _423;
            uint _16540 = _16528 + _544;
            uint _16541 = 63u & _16528;
            float _16544 = asfloat((6.103515625e-05f <= asfloat(_16519)) ? _16519 : 0u);
            float _16546 = 0.5f + float(_16540);
            float _16547 = _16544 * _16544;
            float4 _16550 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15655 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_16540, _546), 0u));
            uint _16576 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_368 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_16540, _546), 0u)).y);
            float _16580 = _16550.x + _16546;
            float _16581 = _15781 - heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15573 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_16540, _546), 0u)).x;
            float _16585 = _15734 * _16580;
            float _16589 = 1.0f / _16581;
            float _16591 = _16550.y + _15744;
            float _16593 = mad(_15726, (_15824 || (_16580 == 0.0f)) ? 0.0f : _16585, -0.5f);
            float _16596 = _15738 * _16591;
            uint _16600 = uint(_16593);
            float _16602 = _15817 + heap_tex2darray(min(asuint(asfloat(_54.Load<uint>((_326 >> 2u) * 4 + 0))), 999999u)).Load(int4(uint3(_16541, _15696, 0u), 0u)).x;
            float _16603 = mad(_15730, (_15841 || (_16591 == 0.0f)) ? 0.0f : _16596, -0.5f);
            float _16604 = _15716 * _16589;
            float _16607 = (_15850 || (_16589 == 0.0f)) ? 0.0f : _16604;
            float _16610 = frac(_16602);
            float _16612 = (_16610 >= 1.0f) ? 0.999999940395355224609375f : _16610;
            float _16615 = (-0.0f) - _16607;
            float _16616 = ((1u == (3u & _16576)) || ((2u == (7u & _16576)) || (1u == (1u & (_16576 >> 6u))))) ? _16615 : _16607;
            uint _16617 = uint(_16603);
            uint _17145;
            uint _17146;
            uint _17147;
            if ((_15787 > _16600) || (_15794 < _16600))
            {
                _17145 = 1065353216u;
                _17146 = 0u;
                _17147 = _15428;
            }
            else
            {
                uint _16619 = _142 + 1u;
                float _16624 = frac(_16593);
                float _16626 = (_16624 >= 1.0f) ? 0.999999940395355224609375f : _16624;
                uint _16627 = (_141 << 2u) & 4u;
                float _16628 = frac(_16603);
                float _16630 = (_16628 >= 1.0f) ? 0.999999940395355224609375f : _16628;
                float _16631 = 1.0f / float(_16619 & 255u);
                float _16633 = 1.0f - _16626;
                float _16635 = 4294966784.0f * _16631;
                uint _16639 = WaveReadLaneFirst(uint((_16631 == 0.0f) ? 0.0f : _16635));
                uint _16651 = uint((uint64_t(_16600) * uint64_t(_16639 + uint((uint64_t(_16639) * uint64_t((~_142) * _16639)) >> 32ull))) >> 32ull);
                uint _16653 = _16600 - (_16651 * _16619);
                bool _16655 = _16619 <= _16653;
                uint _16658 = _16655 ? (1u + _16651) : _16651;
                uint _16663 = _15799 + _16600;
                uint _16668 = _15804 + _16617;
                float _16674 = 1.0f - _16630;
                float _16675 = mad(_16633, _16630, _16674);
                float _16676 = mad(_16630, _16626, _16675);
                bool _16680 = (0.0f < _16676) || (0.0f > _16676);
                float _16681 = _16674 * _16633;
                uint _16687 = _16680 ? asuint(((_16674 == 0.0f) || (_16633 == 0.0f)) ? 0.0f : _16681) : asuint(_16633);
                float _16688 = _16676 * _16612;
                uint _16695 = _16680 ? 0u : 4294967295u;
                float _16696 = asfloat(_16680 ? asuint(((_16676 == 0.0f) || (_16612 == 0.0f)) ? 0.0f : _16688) : asuint(_16676));
                bool _16698 = _16696 > asfloat(_16687);
                bool _16700 = _16680 && _16698;
                uint _16709 = _16700 ? ((_16680 && (_16698 && (_16696 > _16674))) ? (_16700 ? ((_16680 && (_16698 && (_16696 > _16675))) ? 3u : 2u) : _16695) : 1u) : _16695;
                uint _16710 = 1u & _16709;
                uint _16711 = _16709 >> 1u;
                uint _16712 = _16710 + ((_16627 ^ 7u) & ((_16619 <= (_16655 ? (_16653 - _16619) : _16653)) ? (1u + _16658) : _16658));
                uint _16713 = _16711 + (7u & _16617);
                bool _16718 = int(7u) < int(_16713);
                uint _16724 = _16718 ? (_16713 + (_16718 ? ((_16718 ? uint(int(_16713) >> int(31u)) : _16712) >> 29u) : _16712)) : _16712;
                uint _16726 = _16718 ? (4294967288u & _16724) : _16687;
                uint _16730 = _16718 ? (_16713 - _16726) : _16713;
                uint _16750;
                uint _16751;
                if (_16718)
                {
                    _16750 = _16730;
                    _16751 = _16718 ? uint(int(_16724) >> int(3u)) : _16712;
                }
                else
                {
                    bool _16731 = int(0u) > int(_16730);
                    uint _16733 = _16731 ? (1u + _16730) : _16730;
                    uint _16739 = _16731 ? (_16733 + (_16731 ? ((_16731 ? uint(int(_16733) >> int(31u)) : 0u) >> 29u) : 0u)) : 0u;
                    _16750 = _16731 ? (7u + (_16731 ? (_16733 - (_16731 ? (4294967288u & _16739) : _16726)) : _16730)) : _16730;
                    _16751 = _16731 ? (4294967295u + (_16731 ? uint(int(_16739) >> int(3u)) : 0u)) : 0u;
                }
                uint _16764 = ((7u < _16712) ? (_16712 >> 3u) : 0u) + uint(int(_16663 + (uint(int(_16663) >> int(31u)) >> 29u)) >> int(3u));
                uint _16765 = _16751 + uint(int(_16668 + (uint(int(_16668) >> int(31u)) >> 29u)) >> int(3u));
                uint _16769 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 320u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_16764, _16765), 0u)).x);
                uint _16879;
                uint _16880;
                if (4294967295u != _16769)
                {
                    float _16783 = 1.0f / 255.0f;
                    float _16784 = float(_16769);
                    float _16785 = _16784 * _16783;
                    uint _24237;
                    uint _24238;
                    if (255u < _16769)
                    {
                        uint4 _16807 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_126 >> 2u) * 4 + 0))), 5u));
                        uint _16808 = _16807.x;
                        float _16813 = 1.0f / float(_16808);
                        float _16814 = 4294966784.0f * _16813;
                        uint _16818 = WaveReadLaneFirst(uint((_16813 == 0.0f) ? 0.0f : _16814));
                        uint _16819 = 4294967040u + _16769;
                        uint _16831 = uint((uint64_t(_16819) * uint64_t(_16818 + uint((uint64_t(_16818) * uint64_t((-_16808) * _16818)) >> 32ull))) >> 32ull);
                        uint _16834 = _16819 - (_16831 * _16808);
                        bool _16835 = _16808 <= _16834;
                        uint _16837 = _16835 ? (1u + _16831) : _16831;
                        uint _16841 = (_16808 <= (_16835 ? (_16834 - _16808) : _16834)) ? (1u + _16837) : _16837;
                        uint _16863 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 224u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2((((_16627 ^ 4u) + 4u) * (_16819 - (_16841 * _16808))) + (7u & _16712), (_16841 << 3u) + _16750), 0u)).x);
                        float _16868 = float((_16863 >> 2u) & 255u);
                        float _16869 = 0.01587301678955554962158203125f * _16868;
                        float _16871 = (_16868 == 0.0f) ? 0.0f : _16869;
                        float _16875 = _16871 * _16871;
                        _24237 = asuint((_16871 == 0.0f) ? 0.0f : _16875);
                        _24238 = asuint(float((_16863 & 3u) & 255u));
                    }
                    else
                    {
                        _24237 = asuint(((_16784 == 0.0f) || (_16783 == 0.0f)) ? 0.0f : _16785);
                        _24238 = asuint(float(asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 352u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_16764, _16765), 0u)).x)));
                    }
                    _16879 = _24237;
                    _16880 = _24238;
                }
                else
                {
                    _16879 = _15428;
                    _16880 = 0u;
                }
                bool _16883 = 1u != _412;
                float _16888 = 0.5f + float(int(uint(int(_16593)) + _16710));
                float _16889 = 0.5f + float(int(uint(int(_16603)) + _16711));
                float _16890 = _15734 * _16888;
                float _16893 = (_15824 || (_16888 == 0.0f)) ? 0.0f : _16890;
                float _16894 = _15738 * _16889;
                float _16897 = (_15841 || (_16889 == 0.0f)) ? 0.0f : _16894;
                float _16898 = mad(_16893, 2.0f, -1.0f);
                bool _16902 = abs(_16898) < 1.0f;
                bool _16904 = abs(mad(_16897, 2.0f, -1.0f)) < 1.0f;
                uint _16905 = _16883 ? 4294967295u : 0u;
                uint _17137;
                uint _17138;
                uint _17139;
                uint _17140;
                if (_16902 ? (!_16904) : true)
                {
                    _17137 = _16905;
                    _17138 = 1065353216u;
                    _17139 = _15428;
                    _17140 = 0u;
                }
                else
                {
                    float _16920 = _15712 + _15712;
                    float _16921 = 1.0f / _15730;
                    float _16922 = 1.0f - mad(_15738, _16889, _16897);
                    float _16924 = asfloat(_16880);
                    float _16926 = abs(_16616);
                    float _16927 = _16926 * _16920;
                    float _16931 = ((_16926 == 0.0f) || (_16920 == 0.0f)) ? 0.0f : _16927;
                    float _16932 = _16931 * _16921;
                    float _16936 = ((_16931 == 0.0f) || (_16921 == 0.0f)) ? 0.0f : _16932;
                    float _16937 = _16546 + _16546;
                    uint _16948 = min(asuint(asfloat(_54.Load<uint>((_344 >> 2u) * 4 + 0))), 999999u);
                    float _16986 = _15744 + _15744;
                    float _16987 = mad(_16937, _15734, -1.0f);
                    float _16988 = (-0.0f) - _16986;
                    float _16989 = mad(_16988, _15738, 1.0f);
                    uint _17005 = asuint(asfloat(_54.Load<uint>((min((((_119 + 5824u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                    uint4 _17009 = asuint(table_cbv(_17005, 0u));
                    uint4 _17015 = asuint(table_cbv(_17005, 1u));
                    uint4 _17021 = asuint(table_cbv(_17005, 2u));
                    uint4 _17027 = asuint(table_cbv(_17005, 3u));
                    float _17041 = mad(asfloat(_17009.x), _16898, mad(asfloat(_17009.y), _16922, asfloat(_17009.z)));
                    float _17043 = mad(asfloat(_17015.x), _16898, mad(asfloat(_17015.y), _16922, asfloat(_17015.z)));
                    float _17045 = mad(asfloat(_17021.x), _16898, mad(asfloat(_17021.y), _16922, asfloat(_17021.z)));
                    float _17046 = abs(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 256u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).SampleLevel(_75, float2(_16893, _16897), 0.0f).x);
                    float _17047 = _17041 * _17046;
                    bool _17049 = _17046 == 0.0f;
                    float _17052 = _17043 * _17046;
                    float _17056 = _17045 * _17046;
                    float _17060 = (-0.0f) - (((_17041 == 0.0f) || _17049) ? 0.0f : _17047);
                    float _17062 = (-0.0f) - (((_17043 == 0.0f) || _17049) ? 0.0f : _17052);
                    float _17064 = (-0.0f) - (((_17045 == 0.0f) || _17049) ? 0.0f : _17056);
                    float _17067 = asfloat(_17027.x) + mad(mad(asfloat(heap_srv_raw(_16948).Load<uint>(shifted(_16948, (_453 >> 2u) * 4 + 0))), _16987, mad(_16989, asfloat(heap_srv_raw(_16948).Load<uint>(shifted(_16948, (_459 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_16948).Load<uint>(shifted(_16948, (_465 >> 2u) * 4 + 0))))), _16926, _17060);
                    float _17069 = asfloat(_17027.y) + mad(mad(asfloat(heap_srv_raw(_16948).Load<uint>(shifted(_16948, (_471 >> 2u) * 4 + 0))), _16987, mad(_16989, asfloat(heap_srv_raw(_16948).Load<uint>(shifted(_16948, (_477 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_16948).Load<uint>(shifted(_16948, (_483 >> 2u) * 4 + 0))))), _16926, _17062);
                    float _17071 = asfloat(_17027.z) + mad(mad(asfloat(heap_srv_raw(_16948).Load<uint>(shifted(_16948, (_495 >> 2u) * 4 + 0))), _16987, mad(_16989, asfloat(heap_srv_raw(_16948).Load<uint>(shifted(_16948, (_501 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_16948).Load<uint>(shifted(_16948, (_507 >> 2u) * 4 + 0))))), _16926, _17064);
                    float _17072 = _17069 * _15814;
                    bool _17073 = _17069 == 0.0f;
                    float _17077 = _17069 * _17069;
                    float _17081 = mad(_17071, _15838, mad(_17067, _15811, (_17073 || (_15814 == 0.0f)) ? 0.0f : _17072));
                    float _17083 = (-0.0f) - _17081;
                    float _17089 = asfloat((_16902 && (_16904 && (0.0f > _16616))) ? 1086324736u : 1108344832u);
                    float _17090 = _16936 * _17089;
                    bool _17095 = sqrt(mad(_17083, _17081, mad(_17071, _17071, mad(_17067, _17067, _17073 ? 0.0f : _17077)))) < (((_16936 == 0.0f) || (_17089 == 0.0f)) ? 0.0f : _17090);
                    uint _17098 = uint(_16902 && (_16904 && _17095));
                    uint _17102 = (_16902 && (_16904 && ((0.0f == _16924) && _17095))) ? 0u : _17098;
                    bool _17103 = 0u == _17102;
                    bool _17105 = _16902 && (_16904 && _17103);
                    bool _17109 = _16883 ? false : (!_17103);
                    float _17110 = 1.0f + _16924;
                    uint _17112 = _17109 ? asuint(_17110) : _16905;
                    float _17114 = asfloat(_16879);
                    float _17115 = asfloat(_15428) - _17114;
                    uint _17120 = 1077936128u | _17112;
                    uint _17126 = _17109 ? asuint(((_17120 & 2147483647u) == 0u) ? asfloat(_17120) : min(3.0f, asfloat(_17112))) : (_17105 ? 1065353216u : _16880);
                    float _17128 = 1.0f / asfloat(_17126);
                    _17137 = _17109 ? 0u : _16905;
                    _17138 = _17126;
                    _17139 = _17109 ? asuint(mad(asfloat(_17109 ? asuint(_17128) : _16905), asfloat(_17109 ? asuint(_17115) : _17098), _17114)) : (_17105 ? _15428 : _16879);
                    _17140 = _17102;
                }
                _17145 = _17138;
                _17146 = uint((0u == _17140) && (4294967295u == _17137));
                _17147 = _17139;
            }
            bool _17150 = 0u != _17146;
            float _17151 = abs(_16616);
            float _17152 = 1.0f / _17151;
            uint _17257;
            uint _17258;
            if (0u != (_17150 ? ((_17150 && (0.0199999995529651641845703125f <= abs(asfloat(_17150 ? asuint(mad(_16414, asfloat(_17150 ? asuint(_17152) : 0u), 1.0f)) : 0u)))) ? _17146 : 0u) : 0u))
            {
                float _17166 = 1.0f / _16413;
                float _17167 = asfloat(_15631);
                float _17168 = 0.25f * _17167;
                bool _17169 = _17167 == 0.0f;
                float _17173 = 1.0f / abs(asfloat(_15645));
                float _17174 = asfloat(_15428);
                float _17178 = 1.0f / abs(asfloat(_15647));
                float _17179 = (-0.0f) - _17151;
                float _17181 = asfloat(_15644);
                float _17185 = 1.0f / abs(asfloat(_15646));
                bool _17188 = 0.02500000037252902984619140625f > abs(mad(_17179, _17166, 1.0f));
                float _17189 = asfloat(_15643);
                bool _17194 = 0.02500000037252902984619140625f > abs(mad(_17179, _17173, 1.0f));
                bool _17198 = 0.02500000037252902984619140625f > abs(mad(_17179, _17178, 1.0f));
                bool _17201 = 0.02500000037252902984619140625f > abs(mad(_17179, _17185, 1.0f));
                uint _17253;
                uint _17254;
                if (_17188 ? false : (_17194 ? false : (_17198 ? false : (!_17201))))
                {
                    _17253 = asuint(mad(0.25f, _17189, mad(0.25f, _17181, mad(0.25f, _17174, _17169 ? 0.0f : _17168))));
                    _17254 = 0u;
                }
                else
                {
                    float _17208 = asfloat(_17188 ? 1065353216u : 0u);
                    float _17209 = asfloat(_17194 ? 1065353216u : 0u);
                    float _17210 = _17208 + _17209;
                    float _17211 = asfloat(_17201 ? 1065353216u : 0u);
                    float _17212 = asfloat(_17198 ? 1065353216u : 0u);
                    float _17213 = _17211 + _17212;
                    float _17214 = _17210 + _17213;
                    float _17215 = 1.0f / _17214;
                    float _17216 = _17215 * _17209;
                    bool _17217 = _17215 == 0.0f;
                    float _17220 = (_17217 || (_17209 == 0.0f)) ? 0.0f : _17216;
                    float _17221 = _17215 * _17208;
                    float _17224 = (_17217 || (_17208 == 0.0f)) ? 0.0f : _17221;
                    float _17225 = _17215 * _17212;
                    float _17228 = (_17217 || (_17212 == 0.0f)) ? 0.0f : _17225;
                    float _17229 = _17215 * _17211;
                    float _17232 = (_17217 || (_17211 == 0.0f)) ? 0.0f : _17229;
                    float _17233 = _17167 * _17220;
                    bool _17234 = _17220 == 0.0f;
                    float _17237 = asfloat(_15633);
                    float _17238 = _17237 * _17220;
                    _17253 = asuint(mad(_17189, _17232, mad(_17181, _17228, mad(_17174, _17224, (_17169 || _17234) ? 0.0f : _17233))));
                    _17254 = asuint(mad(asfloat(_15637), _17232, mad(asfloat(_15642), _17228, mad(asfloat(_15622), _17224, ((_17237 == 0.0f) || _17234) ? 0.0f : _17238))));
                }
                _17257 = uint(asfloat(_17254));
                _17258 = _17253;
            }
            else
            {
                _17257 = uint(asfloat(_17145));
                _17258 = _17147;
            }
            uint _17267 = 2u + _423;
            uint _17278 = _17267 + _544;
            uint _17279 = 63u & _17267;
            float _17282 = asfloat((6.103515625e-05f <= asfloat(_17258)) ? _17258 : 0u);
            float _17283 = _17282 + _16544;
            float _17285 = 0.5f + float(_17278);
            float4 _17287 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15655 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_17278, _546), 0u));
            uint _17313 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_368 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_17278, _546), 0u)).y);
            float _17318 = _17287.x + _17285;
            float _17319 = _15781 - heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15573 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_17278, _546), 0u)).x;
            float _17323 = _15734 * _17318;
            float _17327 = 1.0f / _17319;
            float _17328 = _17287.y + _15744;
            float _17331 = mad(_15726, (_15824 || (_17318 == 0.0f)) ? 0.0f : _17323, -0.5f);
            float _17333 = _15738 * _17328;
            uint _17337 = uint(_17331);
            float _17339 = _15817 + heap_tex2darray(min(asuint(asfloat(_54.Load<uint>((_326 >> 2u) * 4 + 0))), 999999u)).Load(int4(uint3(_17279, _15696, 0u), 0u)).x;
            float _17340 = mad(_15730, (_15841 || (_17328 == 0.0f)) ? 0.0f : _17333, -0.5f);
            float _17341 = _15716 * _17327;
            float _17344 = (_15850 || (_17327 == 0.0f)) ? 0.0f : _17341;
            float _17347 = frac(_17339);
            float _17349 = (_17347 >= 1.0f) ? 0.999999940395355224609375f : _17347;
            float _17353 = (-0.0f) - _17344;
            float _17354 = ((1u == (3u & _17313)) || ((2u == (7u & _17313)) || (1u == (1u & (_17313 >> 6u))))) ? _17353 : _17344;
            uint _17355 = uint(_17340);
            uint _17882;
            uint _17883;
            uint _17884;
            if ((_15787 > _17337) || (_15794 < _17337))
            {
                _17882 = _15428;
                _17883 = 1065353216u;
                _17884 = 0u;
            }
            else
            {
                uint _17357 = _142 + 1u;
                float _17362 = frac(_17331);
                float _17364 = (_17362 >= 1.0f) ? 0.999999940395355224609375f : _17362;
                uint _17365 = (_141 << 2u) & 4u;
                float _17366 = frac(_17340);
                float _17368 = (_17366 >= 1.0f) ? 0.999999940395355224609375f : _17366;
                float _17369 = 1.0f / float(_17357 & 255u);
                float _17371 = 1.0f - _17364;
                float _17373 = 4294966784.0f * _17369;
                uint _17377 = WaveReadLaneFirst(uint((_17369 == 0.0f) ? 0.0f : _17373));
                uint _17389 = uint((uint64_t(_17337) * uint64_t(_17377 + uint((uint64_t(_17377) * uint64_t((~_142) * _17377)) >> 32ull))) >> 32ull);
                uint _17391 = _17337 - (_17389 * _17357);
                bool _17393 = _17357 <= _17391;
                uint _17396 = _17393 ? (1u + _17389) : _17389;
                uint _17401 = _15799 + _17337;
                uint _17406 = _15804 + _17355;
                float _17412 = 1.0f - _17368;
                float _17413 = mad(_17371, _17368, _17412);
                float _17414 = mad(_17368, _17364, _17413);
                bool _17417 = (0.0f < _17414) || (0.0f > _17414);
                float _17418 = _17412 * _17371;
                uint _17424 = _17417 ? asuint(((_17412 == 0.0f) || (_17371 == 0.0f)) ? 0.0f : _17418) : asuint(_17371);
                float _17425 = _17414 * _17349;
                uint _17432 = _17417 ? 0u : 4294967295u;
                float _17433 = asfloat(_17417 ? asuint(((_17414 == 0.0f) || (_17349 == 0.0f)) ? 0.0f : _17425) : asuint(_17349));
                bool _17435 = _17433 > asfloat(_17424);
                bool _17437 = _17417 && _17435;
                uint _17446 = _17437 ? ((_17417 && (_17435 && (_17433 > _17412))) ? (_17437 ? ((_17417 && (_17435 && (_17433 > _17413))) ? 3u : 2u) : _17432) : 1u) : _17432;
                uint _17447 = 1u & _17446;
                uint _17448 = _17447 + ((_17365 ^ 7u) & ((_17357 <= (_17393 ? (_17391 - _17357) : _17391)) ? (1u + _17396) : _17396));
                uint _17449 = _17446 >> 1u;
                uint _17452 = _17449 + (7u & _17355);
                bool _17455 = int(7u) < int(_17452);
                uint _17461 = _17455 ? (_17452 + (_17455 ? ((_17455 ? uint(int(_17452) >> int(31u)) : _17448) >> 29u) : _17448)) : _17448;
                uint _17463 = _17455 ? (4294967288u & _17461) : _17424;
                uint _17467 = _17455 ? (_17452 - _17463) : _17452;
                uint _17487;
                uint _17488;
                if (_17455)
                {
                    _17487 = _17467;
                    _17488 = _17455 ? uint(int(_17461) >> int(3u)) : _17448;
                }
                else
                {
                    bool _17468 = int(0u) > int(_17467);
                    uint _17470 = _17468 ? (1u + _17467) : _17467;
                    uint _17476 = _17468 ? (_17470 + (_17468 ? ((_17468 ? uint(int(_17470) >> int(31u)) : 0u) >> 29u) : 0u)) : 0u;
                    _17487 = _17468 ? (7u + (_17468 ? (_17470 - (_17468 ? (4294967288u & _17476) : _17463)) : _17467)) : _17467;
                    _17488 = _17468 ? (4294967295u + (_17468 ? uint(int(_17476) >> int(3u)) : 0u)) : 0u;
                }
                uint _17501 = ((7u < _17448) ? (_17448 >> 3u) : 0u) + uint(int(_17401 + (uint(int(_17401) >> int(31u)) >> 29u)) >> int(3u));
                uint _17502 = _17488 + uint(int(_17406 + (uint(int(_17406) >> int(31u)) >> 29u)) >> int(3u));
                uint _17506 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 320u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_17501, _17502), 0u)).x);
                uint _17616;
                uint _17617;
                if (4294967295u != _17506)
                {
                    float _17520 = 1.0f / 255.0f;
                    float _17525 = float(_17506);
                    float _17526 = _17525 * _17520;
                    uint _24235;
                    uint _24236;
                    if (255u < _17506)
                    {
                        uint4 _17544 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_126 >> 2u) * 4 + 0))), 5u));
                        uint _17545 = _17544.x;
                        float _17550 = 1.0f / float(_17545);
                        float _17551 = 4294966784.0f * _17550;
                        uint _17555 = WaveReadLaneFirst(uint((_17550 == 0.0f) ? 0.0f : _17551));
                        uint _17556 = 4294967040u + _17506;
                        uint _17568 = uint((uint64_t(_17556) * uint64_t(_17555 + uint((uint64_t(_17555) * uint64_t((-_17545) * _17555)) >> 32ull))) >> 32ull);
                        uint _17571 = _17556 - (_17568 * _17545);
                        bool _17572 = _17545 <= _17571;
                        uint _17574 = _17572 ? (1u + _17568) : _17568;
                        uint _17578 = (_17545 <= (_17572 ? (_17571 - _17545) : _17571)) ? (1u + _17574) : _17574;
                        uint _17600 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 224u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2((((_17365 ^ 4u) + 4u) * (_17556 - (_17578 * _17545))) + (7u & _17448), (_17578 << 3u) + _17487), 0u)).x);
                        float _17605 = float((_17600 >> 2u) & 255u);
                        float _17606 = 0.01587301678955554962158203125f * _17605;
                        float _17608 = (_17605 == 0.0f) ? 0.0f : _17606;
                        float _17612 = _17608 * _17608;
                        _24235 = asuint((_17608 == 0.0f) ? 0.0f : _17612);
                        _24236 = asuint(float((_17600 & 3u) & 255u));
                    }
                    else
                    {
                        _24235 = asuint(((_17525 == 0.0f) || (_17520 == 0.0f)) ? 0.0f : _17526);
                        _24236 = asuint(float(asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 352u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_17501, _17502), 0u)).x)));
                    }
                    _17616 = _24235;
                    _17617 = _24236;
                }
                else
                {
                    _17616 = _15428;
                    _17617 = 0u;
                }
                bool _17620 = 2u != _412;
                float _17625 = 0.5f + float(int(uint(int(_17331)) + _17447));
                float _17626 = 0.5f + float(int(uint(int(_17340)) + _17449));
                float _17627 = _15734 * _17625;
                float _17630 = (_15824 || (_17625 == 0.0f)) ? 0.0f : _17627;
                float _17631 = _15738 * _17626;
                float _17634 = (_15841 || (_17626 == 0.0f)) ? 0.0f : _17631;
                float _17635 = mad(_17630, 2.0f, -1.0f);
                bool _17639 = abs(_17635) < 1.0f;
                bool _17641 = abs(mad(_17634, 2.0f, -1.0f)) < 1.0f;
                uint _17642 = _17620 ? 4294967295u : 0u;
                uint _17874;
                uint _17875;
                uint _17876;
                uint _17877;
                if (_17639 ? (!_17641) : true)
                {
                    _17874 = _17642;
                    _17875 = _15428;
                    _17876 = 1065353216u;
                    _17877 = 0u;
                }
                else
                {
                    float _17657 = _15712 + _15712;
                    float _17658 = 1.0f / _15730;
                    float _17659 = _17285 + _17285;
                    float _17660 = 1.0f - mad(_15738, _17626, _17634);
                    float _17662 = abs(_17354);
                    float _17663 = _17662 * _17657;
                    float _17667 = ((_17662 == 0.0f) || (_17657 == 0.0f)) ? 0.0f : _17663;
                    float _17668 = asfloat(_17617);
                    float _17670 = mad(_17659, _15734, -1.0f);
                    float _17671 = _17667 * _17658;
                    float _17675 = ((_17667 == 0.0f) || (_17658 == 0.0f)) ? 0.0f : _17671;
                    uint _17686 = min(asuint(asfloat(_54.Load<uint>((_344 >> 2u) * 4 + 0))), 999999u);
                    float _17724 = _15744 + _15744;
                    float _17725 = (-0.0f) - _17724;
                    float _17726 = mad(_17725, _15738, 1.0f);
                    uint _17742 = asuint(asfloat(_54.Load<uint>((min((((_119 + 5824u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                    uint4 _17746 = asuint(table_cbv(_17742, 0u));
                    uint4 _17752 = asuint(table_cbv(_17742, 1u));
                    uint4 _17758 = asuint(table_cbv(_17742, 2u));
                    uint4 _17764 = asuint(table_cbv(_17742, 3u));
                    float _17778 = mad(asfloat(_17746.x), _17635, mad(asfloat(_17746.y), _17660, asfloat(_17746.z)));
                    float _17780 = mad(asfloat(_17752.x), _17635, mad(asfloat(_17752.y), _17660, asfloat(_17752.z)));
                    float _17782 = mad(asfloat(_17758.x), _17635, mad(asfloat(_17758.y), _17660, asfloat(_17758.z)));
                    float _17783 = abs(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 256u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).SampleLevel(_75, float2(_17630, _17634), 0.0f).x);
                    float _17784 = _17778 * _17783;
                    bool _17786 = _17783 == 0.0f;
                    float _17789 = _17780 * _17783;
                    float _17793 = _17782 * _17783;
                    float _17797 = (-0.0f) - (((_17778 == 0.0f) || _17786) ? 0.0f : _17784);
                    float _17799 = (-0.0f) - (((_17780 == 0.0f) || _17786) ? 0.0f : _17789);
                    float _17801 = (-0.0f) - (((_17782 == 0.0f) || _17786) ? 0.0f : _17793);
                    float _17804 = asfloat(_17764.x) + mad(mad(asfloat(heap_srv_raw(_17686).Load<uint>(shifted(_17686, (_453 >> 2u) * 4 + 0))), _17670, mad(_17726, asfloat(heap_srv_raw(_17686).Load<uint>(shifted(_17686, (_459 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_17686).Load<uint>(shifted(_17686, (_465 >> 2u) * 4 + 0))))), _17662, _17797);
                    float _17806 = asfloat(_17764.y) + mad(mad(asfloat(heap_srv_raw(_17686).Load<uint>(shifted(_17686, (_471 >> 2u) * 4 + 0))), _17670, mad(_17726, asfloat(heap_srv_raw(_17686).Load<uint>(shifted(_17686, (_477 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_17686).Load<uint>(shifted(_17686, (_483 >> 2u) * 4 + 0))))), _17662, _17799);
                    float _17808 = asfloat(_17764.z) + mad(mad(asfloat(heap_srv_raw(_17686).Load<uint>(shifted(_17686, (_495 >> 2u) * 4 + 0))), _17670, mad(_17726, asfloat(heap_srv_raw(_17686).Load<uint>(shifted(_17686, (_501 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_17686).Load<uint>(shifted(_17686, (_507 >> 2u) * 4 + 0))))), _17662, _17801);
                    float _17809 = _17806 * _15814;
                    bool _17810 = _17806 == 0.0f;
                    float _17814 = _17806 * _17806;
                    float _17818 = mad(_17808, _15838, mad(_17804, _15811, (_17810 || (_15814 == 0.0f)) ? 0.0f : _17809));
                    float _17820 = (-0.0f) - _17818;
                    float _17826 = asfloat((_17639 && (_17641 && (0.0f > _17354))) ? 1086324736u : 1108344832u);
                    float _17827 = _17675 * _17826;
                    bool _17832 = sqrt(mad(_17820, _17818, mad(_17808, _17808, mad(_17804, _17804, _17810 ? 0.0f : _17814)))) < (((_17675 == 0.0f) || (_17826 == 0.0f)) ? 0.0f : _17827);
                    uint _17835 = uint(_17639 && (_17641 && _17832));
                    uint _17839 = (_17639 && (_17641 && ((0.0f == _17668) && _17832))) ? 0u : _17835;
                    bool _17840 = 0u == _17839;
                    bool _17842 = _17639 && (_17641 && _17840);
                    uint _17843 = _17842 ? _15428 : _17616;
                    bool _17846 = _17620 ? false : (!_17840);
                    float _17847 = 1.0f + _17668;
                    uint _17849 = _17846 ? asuint(_17847) : _17642;
                    float _17851 = asfloat(_17616);
                    float _17852 = asfloat(_15428) - _17851;
                    uint _17857 = 1077936128u | _17849;
                    uint _17863 = _17846 ? asuint(((_17857 & 2147483647u) == 0u) ? asfloat(_17857) : min(3.0f, asfloat(_17849))) : (_17842 ? 1065353216u : _17617);
                    float _17866 = 1.0f / asfloat(_17863);
                    _17874 = _17846 ? 0u : _17642;
                    _17875 = _17846 ? asuint(mad(asfloat(_17846 ? asuint(_17866) : _17843), asfloat(_17846 ? asuint(_17852) : _17835), _17851)) : _17843;
                    _17876 = _17863;
                    _17877 = _17839;
                }
                _17882 = _17875;
                _17883 = _17876;
                _17884 = uint((0u == _17877) && (4294967295u == _17874));
            }
            bool _17887 = 0u != _17884;
            float _17888 = abs(_17354);
            float _17889 = 1.0f / _17888;
            uint _17994;
            uint _17995;
            if (0u != (_17887 ? ((_17887 && (0.0199999995529651641845703125f <= abs(asfloat(_17887 ? asuint(mad(_16414, asfloat(_17887 ? asuint(_17889) : 0u), 1.0f)) : 0u)))) ? _17884 : 0u) : 0u))
            {
                float _17905 = 1.0f / abs(asfloat(_15645));
                float _17906 = asfloat(_15631);
                float _17907 = 0.25f * _17906;
                bool _17908 = _17906 == 0.0f;
                float _17910 = 1.0f / _16413;
                float _17911 = asfloat(_15428);
                float _17915 = 1.0f / abs(asfloat(_15647));
                float _17916 = (-0.0f) - _17888;
                float _17918 = asfloat(_15644);
                float _17922 = 1.0f / abs(asfloat(_15646));
                bool _17925 = 0.02500000037252902984619140625f > abs(mad(_17916, _17905, 1.0f));
                float _17926 = asfloat(_15643);
                bool _17931 = 0.02500000037252902984619140625f > abs(mad(_17916, _17910, 1.0f));
                bool _17934 = 0.02500000037252902984619140625f > abs(mad(_17916, _17915, 1.0f));
                bool _17938 = 0.02500000037252902984619140625f > abs(mad(_17916, _17922, 1.0f));
                uint _17990;
                uint _17991;
                if (_17925 ? false : (_17931 ? false : (_17934 ? false : (!_17938))))
                {
                    _17990 = asuint(mad(0.25f, _17926, mad(0.25f, _17918, mad(0.25f, _17911, _17908 ? 0.0f : _17907))));
                    _17991 = 0u;
                }
                else
                {
                    float _17945 = asfloat(_17931 ? 1065353216u : 0u);
                    float _17946 = asfloat(_17925 ? 1065353216u : 0u);
                    float _17947 = _17945 + _17946;
                    float _17948 = asfloat(_17938 ? 1065353216u : 0u);
                    float _17949 = asfloat(_17934 ? 1065353216u : 0u);
                    float _17950 = _17948 + _17949;
                    float _17951 = _17947 + _17950;
                    float _17952 = 1.0f / _17951;
                    float _17953 = _17952 * _17946;
                    bool _17954 = _17952 == 0.0f;
                    float _17957 = (_17954 || (_17946 == 0.0f)) ? 0.0f : _17953;
                    float _17958 = _17952 * _17945;
                    float _17961 = (_17954 || (_17945 == 0.0f)) ? 0.0f : _17958;
                    float _17962 = _17952 * _17949;
                    float _17965 = (_17954 || (_17949 == 0.0f)) ? 0.0f : _17962;
                    float _17966 = _17952 * _17948;
                    float _17969 = (_17954 || (_17948 == 0.0f)) ? 0.0f : _17966;
                    float _17970 = _17906 * _17957;
                    bool _17971 = _17957 == 0.0f;
                    float _17974 = asfloat(_15633);
                    float _17975 = _17974 * _17957;
                    _17990 = asuint(mad(_17926, _17969, mad(_17918, _17965, mad(_17911, _17961, (_17908 || _17971) ? 0.0f : _17970))));
                    _17991 = asuint(mad(asfloat(_15637), _17969, mad(asfloat(_15642), _17965, mad(asfloat(_15622), _17961, ((_17974 == 0.0f) || _17971) ? 0.0f : _17975))));
                }
                _17994 = uint(asfloat(_17991));
                _17995 = _17990;
            }
            else
            {
                _17994 = uint(asfloat(_17883));
                _17995 = _17882;
            }
            uint _18004 = 3u + _423;
            uint _18015 = _18004 + _544;
            uint _18016 = 63u & _18004;
            float _18018 = asfloat((6.103515625e-05f <= asfloat(_17995)) ? _17995 : 0u);
            float _18019 = _17283 + _18018;
            float4 _18022 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15655 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_18015, _546), 0u));
            uint _18048 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_368 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_18015, _546), 0u)).y);
            float _18053 = 0.5f + float(_18015);
            uint _18054 = asuint(_18053);
            float _18055 = _18022.x + _18053;
            float _18056 = _15781 - heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15573 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_18015, _546), 0u)).x;
            float _18060 = _15734 * _18055;
            float _18064 = 1.0f / _18056;
            float _18066 = _18022.y + _15744;
            float _18068 = mad(_15726, (_15824 || (_18055 == 0.0f)) ? 0.0f : _18060, -0.5f);
            float _18070 = _15817 + heap_tex2darray(min(asuint(asfloat(_54.Load<uint>((_326 >> 2u) * 4 + 0))), 999999u)).Load(int4(uint3(_18016, _15696, 0u), 0u)).x;
            float _18071 = _15738 * _18066;
            uint _18075 = uint(_18068);
            float _18077 = _15716 * _18064;
            float _18080 = (_15850 || (_18064 == 0.0f)) ? 0.0f : _18077;
            float _18081 = mad(_15730, (_15841 || (_18066 == 0.0f)) ? 0.0f : _18071, -0.5f);
            float _18085 = frac(_18070);
            float _18087 = (_18085 >= 1.0f) ? 0.999999940395355224609375f : _18085;
            float _18091 = (-0.0f) - _18080;
            float _18092 = ((1u == (3u & _18048)) || ((2u == (7u & _18048)) || (1u == (1u & (_18048 >> 6u))))) ? _18091 : _18080;
            uint _18093 = uint(_18081);
            uint _18620;
            uint _18621;
            uint _18622;
            if ((_15787 > _18075) || (_15794 < _18075))
            {
                _18620 = _15428;
                _18621 = 1065353216u;
                _18622 = 0u;
            }
            else
            {
                uint _18095 = _142 + 1u;
                float _18100 = frac(_18068);
                float _18102 = (_18100 >= 1.0f) ? 0.999999940395355224609375f : _18100;
                uint _18103 = (_141 << 2u) & 4u;
                float _18104 = frac(_18081);
                float _18106 = (_18104 >= 1.0f) ? 0.999999940395355224609375f : _18104;
                float _18107 = 1.0f / float(_18095 & 255u);
                float _18109 = 1.0f - _18102;
                float _18111 = 4294966784.0f * _18107;
                uint _18115 = WaveReadLaneFirst(uint((_18107 == 0.0f) ? 0.0f : _18111));
                uint _18127 = uint((uint64_t(_18075) * uint64_t(_18115 + uint((uint64_t(_18115) * uint64_t((~_142) * _18115)) >> 32ull))) >> 32ull);
                uint _18129 = _18075 - (_18127 * _18095);
                bool _18131 = _18095 <= _18129;
                uint _18134 = _18131 ? (1u + _18127) : _18127;
                uint _18139 = _15799 + _18075;
                uint _18144 = _15804 + _18093;
                float _18150 = 1.0f - _18106;
                float _18151 = mad(_18109, _18106, _18150);
                float _18152 = mad(_18106, _18102, _18151);
                bool _18155 = (0.0f < _18152) || (0.0f > _18152);
                float _18156 = _18150 * _18109;
                uint _18162 = _18155 ? asuint(((_18150 == 0.0f) || (_18109 == 0.0f)) ? 0.0f : _18156) : asuint(_18109);
                float _18163 = _18152 * _18087;
                uint _18170 = _18155 ? 0u : 4294967295u;
                float _18171 = asfloat(_18155 ? asuint(((_18152 == 0.0f) || (_18087 == 0.0f)) ? 0.0f : _18163) : asuint(_18087));
                bool _18173 = _18171 > asfloat(_18162);
                bool _18175 = _18155 && _18173;
                uint _18184 = _18175 ? ((_18155 && (_18173 && (_18171 > _18150))) ? (_18175 ? ((_18155 && (_18173 && (_18171 > _18151))) ? 3u : 2u) : _18170) : 1u) : _18170;
                uint _18185 = 1u & _18184;
                uint _18186 = _18185 + ((_18103 ^ 7u) & ((_18095 <= (_18131 ? (_18129 - _18095) : _18129)) ? (1u + _18134) : _18134));
                uint _18187 = _18184 >> 1u;
                uint _18190 = _18187 + (7u & _18093);
                bool _18193 = int(7u) < int(_18190);
                uint _18199 = _18193 ? (_18190 + (_18193 ? ((_18193 ? uint(int(_18190) >> int(31u)) : _18186) >> 29u) : _18186)) : _18186;
                uint _18201 = _18193 ? (4294967288u & _18199) : _18162;
                uint _18205 = _18193 ? (_18190 - _18201) : _18190;
                uint _18225;
                uint _18226;
                if (_18193)
                {
                    _18225 = _18205;
                    _18226 = _18193 ? uint(int(_18199) >> int(3u)) : _18186;
                }
                else
                {
                    bool _18206 = int(0u) > int(_18205);
                    uint _18208 = _18206 ? (1u + _18205) : _18205;
                    uint _18214 = _18206 ? (_18208 + (_18206 ? ((_18206 ? uint(int(_18208) >> int(31u)) : 0u) >> 29u) : 0u)) : 0u;
                    _18225 = _18206 ? (7u + (_18206 ? (_18208 - (_18206 ? (4294967288u & _18214) : _18201)) : _18205)) : _18205;
                    _18226 = _18206 ? (4294967295u + (_18206 ? uint(int(_18214) >> int(3u)) : 0u)) : 0u;
                }
                uint _18239 = ((7u < _18186) ? (_18186 >> 3u) : 0u) + uint(int(_18139 + (uint(int(_18139) >> int(31u)) >> 29u)) >> int(3u));
                uint _18240 = _18226 + uint(int(_18144 + (uint(int(_18144) >> int(31u)) >> 29u)) >> int(3u));
                uint _18244 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 320u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_18239, _18240), 0u)).x);
                uint _18354;
                uint _18355;
                if (4294967295u != _18244)
                {
                    float _18258 = 1.0f / 255.0f;
                    float _18263 = float(_18244);
                    float _18264 = _18263 * _18258;
                    uint _24233;
                    uint _24234;
                    if (255u < _18244)
                    {
                        uint4 _18282 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_126 >> 2u) * 4 + 0))), 5u));
                        uint _18283 = _18282.x;
                        float _18288 = 1.0f / float(_18283);
                        float _18289 = 4294966784.0f * _18288;
                        uint _18293 = WaveReadLaneFirst(uint((_18288 == 0.0f) ? 0.0f : _18289));
                        uint _18294 = 4294967040u + _18244;
                        uint _18306 = uint((uint64_t(_18294) * uint64_t(_18293 + uint((uint64_t(_18293) * uint64_t((-_18283) * _18293)) >> 32ull))) >> 32ull);
                        uint _18309 = _18294 - (_18306 * _18283);
                        bool _18310 = _18283 <= _18309;
                        uint _18312 = _18310 ? (1u + _18306) : _18306;
                        uint _18316 = (_18283 <= (_18310 ? (_18309 - _18283) : _18309)) ? (1u + _18312) : _18312;
                        uint _18338 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 224u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2((((_18103 ^ 4u) + 4u) * (_18294 - (_18316 * _18283))) + (7u & _18186), (_18316 << 3u) + _18225), 0u)).x);
                        float _18343 = float((_18338 >> 2u) & 255u);
                        float _18344 = 0.01587301678955554962158203125f * _18343;
                        float _18346 = (_18343 == 0.0f) ? 0.0f : _18344;
                        float _18350 = _18346 * _18346;
                        _24233 = asuint((_18346 == 0.0f) ? 0.0f : _18350);
                        _24234 = asuint(float((_18338 & 3u) & 255u));
                    }
                    else
                    {
                        _24233 = asuint(((_18263 == 0.0f) || (_18258 == 0.0f)) ? 0.0f : _18264);
                        _24234 = asuint(float(asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 352u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_18239, _18240), 0u)).x)));
                    }
                    _18354 = _24233;
                    _18355 = _24234;
                }
                else
                {
                    _18354 = _15428;
                    _18355 = 0u;
                }
                bool _18358 = 3u != _412;
                float _18363 = 0.5f + float(int(uint(int(_18068)) + _18185));
                float _18364 = 0.5f + float(int(uint(int(_18081)) + _18187));
                float _18365 = _15734 * _18363;
                float _18368 = (_15824 || (_18363 == 0.0f)) ? 0.0f : _18365;
                float _18369 = _15738 * _18364;
                float _18372 = (_15841 || (_18364 == 0.0f)) ? 0.0f : _18369;
                float _18373 = mad(_18368, 2.0f, -1.0f);
                bool _18377 = abs(_18373) < 1.0f;
                bool _18379 = abs(mad(_18372, 2.0f, -1.0f)) < 1.0f;
                uint _18380 = _18358 ? 4294967295u : 0u;
                uint _18612;
                uint _18613;
                uint _18614;
                uint _18615;
                if (_18377 ? (!_18379) : true)
                {
                    _18612 = _18380;
                    _18613 = _15428;
                    _18614 = 1065353216u;
                    _18615 = 0u;
                }
                else
                {
                    float _18395 = _15712 + _15712;
                    float _18396 = _15744 + _15744;
                    float _18397 = _18053 + _18053;
                    float _18398 = 1.0f - mad(_15738, _18364, _18372);
                    float _18400 = abs(_18092);
                    float _18401 = _18400 * _18395;
                    float _18405 = ((_18400 == 0.0f) || (_18395 == 0.0f)) ? 0.0f : _18401;
                    float _18406 = (-0.0f) - _18396;
                    float _18407 = mad(_18406, _15738, 1.0f);
                    float _18408 = mad(_18397, _15734, -1.0f);
                    float _18409 = asfloat(_18355);
                    uint _18421 = min(asuint(asfloat(_54.Load<uint>((_344 >> 2u) * 4 + 0))), 999999u);
                    float _18459 = 1.0f / _15730;
                    float _18460 = _18405 * _18459;
                    float _18464 = ((_18405 == 0.0f) || (_18459 == 0.0f)) ? 0.0f : _18460;
                    uint _18480 = asuint(asfloat(_54.Load<uint>((min((((_119 + 5824u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                    uint4 _18484 = asuint(table_cbv(_18480, 0u));
                    uint4 _18490 = asuint(table_cbv(_18480, 1u));
                    uint4 _18496 = asuint(table_cbv(_18480, 2u));
                    uint4 _18502 = asuint(table_cbv(_18480, 3u));
                    float _18516 = mad(asfloat(_18484.x), _18373, mad(asfloat(_18484.y), _18398, asfloat(_18484.z)));
                    float _18518 = mad(asfloat(_18490.x), _18373, mad(asfloat(_18490.y), _18398, asfloat(_18490.z)));
                    float _18520 = mad(asfloat(_18496.x), _18373, mad(asfloat(_18496.y), _18398, asfloat(_18496.z)));
                    float _18521 = abs(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 256u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).SampleLevel(_75, float2(_18368, _18372), 0.0f).x);
                    float _18522 = _18516 * _18521;
                    bool _18524 = _18521 == 0.0f;
                    float _18527 = _18518 * _18521;
                    float _18531 = _18520 * _18521;
                    float _18535 = (-0.0f) - (((_18516 == 0.0f) || _18524) ? 0.0f : _18522);
                    float _18537 = (-0.0f) - (((_18518 == 0.0f) || _18524) ? 0.0f : _18527);
                    float _18539 = (-0.0f) - (((_18520 == 0.0f) || _18524) ? 0.0f : _18531);
                    float _18542 = asfloat(_18502.x) + mad(mad(asfloat(heap_srv_raw(_18421).Load<uint>(shifted(_18421, (_453 >> 2u) * 4 + 0))), _18408, mad(_18407, asfloat(heap_srv_raw(_18421).Load<uint>(shifted(_18421, (_459 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_18421).Load<uint>(shifted(_18421, (_465 >> 2u) * 4 + 0))))), _18400, _18535);
                    float _18544 = asfloat(_18502.y) + mad(mad(asfloat(heap_srv_raw(_18421).Load<uint>(shifted(_18421, (_471 >> 2u) * 4 + 0))), _18408, mad(_18407, asfloat(heap_srv_raw(_18421).Load<uint>(shifted(_18421, (_477 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_18421).Load<uint>(shifted(_18421, (_483 >> 2u) * 4 + 0))))), _18400, _18537);
                    float _18546 = asfloat(_18502.z) + mad(mad(asfloat(heap_srv_raw(_18421).Load<uint>(shifted(_18421, (_495 >> 2u) * 4 + 0))), _18408, mad(_18407, asfloat(heap_srv_raw(_18421).Load<uint>(shifted(_18421, (_501 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_18421).Load<uint>(shifted(_18421, (_507 >> 2u) * 4 + 0))))), _18400, _18539);
                    float _18547 = _18544 * _15814;
                    bool _18548 = _18544 == 0.0f;
                    float _18552 = _18544 * _18544;
                    float _18556 = mad(_18546, _15838, mad(_18542, _15811, (_18548 || (_15814 == 0.0f)) ? 0.0f : _18547));
                    float _18558 = (-0.0f) - _18556;
                    float _18564 = asfloat((_18377 && (_18379 && (0.0f > _18092))) ? 1086324736u : 1108344832u);
                    float _18565 = _18464 * _18564;
                    bool _18570 = sqrt(mad(_18558, _18556, mad(_18546, _18546, mad(_18542, _18542, _18548 ? 0.0f : _18552)))) < (((_18464 == 0.0f) || (_18564 == 0.0f)) ? 0.0f : _18565);
                    uint _18573 = uint(_18377 && (_18379 && _18570));
                    uint _18577 = (_18377 && (_18379 && ((0.0f == _18409) && _18570))) ? 0u : _18573;
                    bool _18578 = 0u == _18577;
                    bool _18580 = _18377 && (_18379 && _18578);
                    uint _18581 = _18580 ? _15428 : _18354;
                    bool _18584 = _18358 ? false : (!_18578);
                    float _18585 = 1.0f + _18409;
                    uint _18587 = _18584 ? asuint(_18585) : _18573;
                    float _18589 = asfloat(_18354);
                    float _18590 = asfloat(_15428) - _18589;
                    uint _18596 = 1077936128u | _18587;
                    uint _18602 = _18584 ? asuint(((_18596 & 2147483647u) == 0u) ? asfloat(_18596) : min(3.0f, asfloat(_18587))) : (_18580 ? 1065353216u : _18355);
                    float _18604 = 1.0f / asfloat(_18602);
                    _18612 = _18584 ? 0u : _18380;
                    _18613 = _18584 ? asuint(mad(asfloat(_18584 ? asuint(_18604) : _18573), asfloat(_18584 ? asuint(_18590) : _18581), _18589)) : _18581;
                    _18614 = _18602;
                    _18615 = _18577;
                }
                _18620 = _18613;
                _18621 = _18614;
                _18622 = uint((0u == _18615) && (4294967295u == _18612));
            }
            bool _18625 = 0u != _18622;
            float _18626 = abs(_18092);
            float _18627 = 1.0f / _18626;
            uint _18732;
            uint _18733;
            if (0u != (_18625 ? ((_18625 && (0.0199999995529651641845703125f <= abs(asfloat(_18625 ? asuint(mad(_16414, asfloat(_18625 ? asuint(_18627) : 0u), 1.0f)) : 0u)))) ? _18622 : 0u) : 0u))
            {
                float _18643 = 1.0f / abs(asfloat(_15645));
                float _18644 = asfloat(_15631);
                float _18645 = 0.25f * _18644;
                bool _18646 = _18644 == 0.0f;
                float _18648 = 1.0f / _16413;
                float _18649 = asfloat(_15428);
                float _18653 = 1.0f / abs(asfloat(_15647));
                float _18654 = (-0.0f) - _18626;
                float _18656 = asfloat(_15644);
                float _18660 = 1.0f / abs(asfloat(_15646));
                bool _18663 = 0.02500000037252902984619140625f > abs(mad(_18654, _18643, 1.0f));
                float _18664 = asfloat(_15643);
                bool _18669 = 0.02500000037252902984619140625f > abs(mad(_18654, _18648, 1.0f));
                bool _18672 = 0.02500000037252902984619140625f > abs(mad(_18654, _18653, 1.0f));
                bool _18676 = 0.02500000037252902984619140625f > abs(mad(_18654, _18660, 1.0f));
                uint _18728;
                uint _18729;
                if (_18663 ? false : (_18669 ? false : (_18672 ? false : (!_18676))))
                {
                    _18728 = asuint(mad(0.25f, _18664, mad(0.25f, _18656, mad(0.25f, _18649, _18646 ? 0.0f : _18645))));
                    _18729 = 0u;
                }
                else
                {
                    float _18683 = asfloat(_18669 ? 1065353216u : 0u);
                    float _18684 = asfloat(_18663 ? 1065353216u : 0u);
                    float _18685 = _18683 + _18684;
                    float _18686 = asfloat(_18676 ? 1065353216u : 0u);
                    float _18687 = asfloat(_18672 ? 1065353216u : 0u);
                    float _18688 = _18686 + _18687;
                    float _18689 = _18685 + _18688;
                    float _18690 = 1.0f / _18689;
                    float _18691 = _18690 * _18684;
                    bool _18692 = _18690 == 0.0f;
                    float _18695 = (_18692 || (_18684 == 0.0f)) ? 0.0f : _18691;
                    float _18696 = _18690 * _18683;
                    float _18699 = (_18692 || (_18683 == 0.0f)) ? 0.0f : _18696;
                    float _18700 = _18690 * _18687;
                    float _18703 = (_18692 || (_18687 == 0.0f)) ? 0.0f : _18700;
                    float _18704 = _18690 * _18686;
                    float _18707 = (_18692 || (_18686 == 0.0f)) ? 0.0f : _18704;
                    float _18708 = _18644 * _18695;
                    bool _18709 = _18695 == 0.0f;
                    float _18712 = asfloat(_15633);
                    float _18713 = _18712 * _18695;
                    _18728 = asuint(mad(_18664, _18707, mad(_18656, _18703, mad(_18649, _18699, (_18646 || _18709) ? 0.0f : _18708))));
                    _18729 = asuint(mad(asfloat(_15637), _18707, mad(asfloat(_15642), _18703, mad(asfloat(_15622), _18699, ((_18712 == 0.0f) || _18709) ? 0.0f : _18713))));
                }
                _18732 = uint(asfloat(_18729));
                _18733 = _18728;
            }
            else
            {
                _18732 = uint(asfloat(_18621));
                _18733 = _18620;
            }
            uint _18742 = 1u + _429;
            uint _18753 = _18742 + _543;
            uint _18754 = 63u & _18742;
            float4 _18755 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15655 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_545, _18753), 0u));
            uint _18781 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_368 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_545, _18753), 0u)).y);
            float _18787 = asfloat((6.103515625e-05f <= asfloat(_18733)) ? _18733 : 0u);
            float _18788 = _18019 + _18787;
            float _18791 = 0.5f + float(_18753);
            float _18792 = _18755.x + _15779;
            float _18793 = _15781 - heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15573 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_545, _18753), 0u)).x;
            float _18797 = _15734 * _18792;
            float _18801 = 1.0f / _18793;
            float _18803 = _18755.y + _18791;
            float _18805 = mad(_15726, (_15824 || (_18792 == 0.0f)) ? 0.0f : _18797, -0.5f);
            float _18808 = _15738 * _18803;
            uint _18812 = uint(_18805);
            float _18814 = _15817 + heap_tex2darray(min(asuint(asfloat(_54.Load<uint>((_326 >> 2u) * 4 + 0))), 999999u)).Load(int4(uint3(_15695, _18754, 0u), 0u)).x;
            float _18815 = _15716 * _18801;
            float _18818 = (_15850 || (_18801 == 0.0f)) ? 0.0f : _18815;
            float _18819 = mad(_15730, (_15841 || (_18803 == 0.0f)) ? 0.0f : _18808, -0.5f);
            float _18822 = frac(_18814);
            float _18824 = (_18822 >= 1.0f) ? 0.999999940395355224609375f : _18822;
            float _18828 = (-0.0f) - _18818;
            float _18829 = ((1u == (3u & _18781)) || ((2u == (7u & _18781)) || (1u == (1u & (_18781 >> 6u))))) ? _18828 : _18818;
            uint _18830 = uint(_18819);
            uint _19357;
            uint _19358;
            uint _19359;
            if ((_15787 > _18812) || (_15794 < _18812))
            {
                _19357 = _15428;
                _19358 = 1065353216u;
                _19359 = 0u;
            }
            else
            {
                uint _18832 = _142 + 1u;
                float _18837 = frac(_18805);
                float _18839 = (_18837 >= 1.0f) ? 0.999999940395355224609375f : _18837;
                uint _18840 = (_141 << 2u) & 4u;
                float _18841 = frac(_18819);
                float _18843 = (_18841 >= 1.0f) ? 0.999999940395355224609375f : _18841;
                float _18844 = 1.0f / float(_18832 & 255u);
                float _18846 = 1.0f - _18839;
                float _18848 = 4294966784.0f * _18844;
                uint _18852 = WaveReadLaneFirst(uint((_18844 == 0.0f) ? 0.0f : _18848));
                uint _18864 = uint((uint64_t(_18812) * uint64_t(_18852 + uint((uint64_t(_18852) * uint64_t((~_142) * _18852)) >> 32ull))) >> 32ull);
                uint _18866 = _18812 - (_18864 * _18832);
                bool _18868 = _18832 <= _18866;
                uint _18871 = _18868 ? (1u + _18864) : _18864;
                uint _18876 = _15799 + _18812;
                uint _18881 = _15804 + _18830;
                float _18887 = 1.0f - _18843;
                float _18888 = mad(_18846, _18843, _18887);
                float _18889 = mad(_18843, _18839, _18888);
                bool _18892 = (0.0f < _18889) || (0.0f > _18889);
                float _18893 = _18887 * _18846;
                uint _18899 = _18892 ? asuint(((_18887 == 0.0f) || (_18846 == 0.0f)) ? 0.0f : _18893) : asuint(_18846);
                float _18900 = _18889 * _18824;
                uint _18907 = _18892 ? 0u : 4294967295u;
                float _18908 = asfloat(_18892 ? asuint(((_18889 == 0.0f) || (_18824 == 0.0f)) ? 0.0f : _18900) : asuint(_18824));
                bool _18910 = _18908 > asfloat(_18899);
                bool _18912 = _18892 && _18910;
                uint _18921 = _18912 ? ((_18892 && (_18910 && (_18908 > _18887))) ? (_18912 ? ((_18892 && (_18910 && (_18908 > _18888))) ? 3u : 2u) : _18907) : 1u) : _18907;
                uint _18922 = 1u & _18921;
                uint _18923 = _18922 + ((_18840 ^ 7u) & ((_18832 <= (_18868 ? (_18866 - _18832) : _18866)) ? (1u + _18871) : _18871));
                uint _18924 = _18921 >> 1u;
                uint _18927 = _18924 + (7u & _18830);
                bool _18930 = int(7u) < int(_18927);
                uint _18936 = _18930 ? (_18927 + (_18930 ? ((_18930 ? uint(int(_18927) >> int(31u)) : _18923) >> 29u) : _18923)) : _18923;
                uint _18938 = _18930 ? (4294967288u & _18936) : _18899;
                uint _18942 = _18930 ? (_18927 - _18938) : _18927;
                uint _18962;
                uint _18963;
                if (_18930)
                {
                    _18962 = _18942;
                    _18963 = _18930 ? uint(int(_18936) >> int(3u)) : _18923;
                }
                else
                {
                    bool _18943 = int(0u) > int(_18942);
                    uint _18945 = _18943 ? (1u + _18942) : _18942;
                    uint _18951 = _18943 ? (_18945 + (_18943 ? ((_18943 ? uint(int(_18945) >> int(31u)) : 0u) >> 29u) : 0u)) : 0u;
                    _18962 = _18943 ? (7u + (_18943 ? (_18945 - (_18943 ? (4294967288u & _18951) : _18938)) : _18942)) : _18942;
                    _18963 = _18943 ? (4294967295u + (_18943 ? uint(int(_18951) >> int(3u)) : 0u)) : 0u;
                }
                uint _18976 = ((7u < _18923) ? (_18923 >> 3u) : 0u) + uint(int(_18876 + (uint(int(_18876) >> int(31u)) >> 29u)) >> int(3u));
                uint _18977 = _18963 + uint(int(_18881 + (uint(int(_18881) >> int(31u)) >> 29u)) >> int(3u));
                uint _18981 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 320u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_18976, _18977), 0u)).x);
                uint _19091;
                uint _19092;
                if (4294967295u != _18981)
                {
                    float _18995 = 1.0f / 255.0f;
                    float _19000 = float(_18981);
                    float _19001 = _19000 * _18995;
                    uint _24231;
                    uint _24232;
                    if (255u < _18981)
                    {
                        uint4 _19019 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_126 >> 2u) * 4 + 0))), 5u));
                        uint _19020 = _19019.x;
                        float _19025 = 1.0f / float(_19020);
                        float _19026 = 4294966784.0f * _19025;
                        uint _19030 = WaveReadLaneFirst(uint((_19025 == 0.0f) ? 0.0f : _19026));
                        uint _19031 = 4294967040u + _18981;
                        uint _19043 = uint((uint64_t(_19031) * uint64_t(_19030 + uint((uint64_t(_19030) * uint64_t((-_19020) * _19030)) >> 32ull))) >> 32ull);
                        uint _19046 = _19031 - (_19043 * _19020);
                        bool _19047 = _19020 <= _19046;
                        uint _19049 = _19047 ? (1u + _19043) : _19043;
                        uint _19053 = (_19020 <= (_19047 ? (_19046 - _19020) : _19046)) ? (1u + _19049) : _19049;
                        uint _19075 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 224u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2((((_18840 ^ 4u) + 4u) * (_19031 - (_19053 * _19020))) + (7u & _18923), (_19053 << 3u) + _18962), 0u)).x);
                        float _19080 = float((_19075 >> 2u) & 255u);
                        float _19081 = 0.01587301678955554962158203125f * _19080;
                        float _19083 = (_19080 == 0.0f) ? 0.0f : _19081;
                        float _19087 = _19083 * _19083;
                        _24231 = asuint((_19083 == 0.0f) ? 0.0f : _19087);
                        _24232 = asuint(float((_19075 & 3u) & 255u));
                    }
                    else
                    {
                        _24231 = asuint(((_19000 == 0.0f) || (_18995 == 0.0f)) ? 0.0f : _19001);
                        _24232 = asuint(float(asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 352u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_18976, _18977), 0u)).x)));
                    }
                    _19091 = _24231;
                    _19092 = _24232;
                }
                else
                {
                    _19091 = _15428;
                    _19092 = 0u;
                }
                bool _19095 = 4u != _412;
                float _19100 = 0.5f + float(int(uint(int(_18805)) + _18922));
                float _19101 = 0.5f + float(int(uint(int(_18819)) + _18924));
                float _19102 = _15734 * _19100;
                float _19105 = (_15824 || (_19100 == 0.0f)) ? 0.0f : _19102;
                float _19106 = _15738 * _19101;
                float _19109 = (_15841 || (_19101 == 0.0f)) ? 0.0f : _19106;
                float _19110 = mad(_19105, 2.0f, -1.0f);
                bool _19114 = abs(_19110) < 1.0f;
                bool _19116 = abs(mad(_19109, 2.0f, -1.0f)) < 1.0f;
                uint _19117 = _19095 ? 4294967295u : 0u;
                uint _19349;
                uint _19350;
                uint _19351;
                uint _19352;
                if (_19114 ? (!_19116) : true)
                {
                    _19349 = _19117;
                    _19350 = _15428;
                    _19351 = 1065353216u;
                    _19352 = 0u;
                }
                else
                {
                    float _19132 = _15712 + _15712;
                    float _19133 = 1.0f / _15730;
                    float _19134 = _15779 + _15779;
                    float _19136 = asfloat(_19092);
                    float _19138 = abs(_18829);
                    float _19139 = _19138 * _19132;
                    float _19143 = ((_19138 == 0.0f) || (_19132 == 0.0f)) ? 0.0f : _19139;
                    float _19144 = mad(_19134, _15734, -1.0f);
                    float _19145 = _19143 * _19133;
                    float _19149 = ((_19143 == 0.0f) || (_19133 == 0.0f)) ? 0.0f : _19145;
                    float _19150 = _18791 + _18791;
                    uint _19161 = min(asuint(asfloat(_54.Load<uint>((_344 >> 2u) * 4 + 0))), 999999u);
                    float _19199 = (-0.0f) - _19150;
                    float _19200 = mad(_19199, _15738, 1.0f);
                    uint _19216 = asuint(asfloat(_54.Load<uint>((min((((_119 + 5824u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                    uint4 _19220 = asuint(table_cbv(_19216, 0u));
                    uint4 _19226 = asuint(table_cbv(_19216, 1u));
                    uint4 _19232 = asuint(table_cbv(_19216, 2u));
                    uint4 _19238 = asuint(table_cbv(_19216, 3u));
                    float _19242 = 1.0f - mad(_15738, _19101, _19109);
                    float _19253 = mad(asfloat(_19220.x), _19110, mad(asfloat(_19220.y), _19242, asfloat(_19220.z)));
                    float _19255 = mad(asfloat(_19226.x), _19110, mad(asfloat(_19226.y), _19242, asfloat(_19226.z)));
                    float _19257 = mad(asfloat(_19232.x), _19110, mad(asfloat(_19232.y), _19242, asfloat(_19232.z)));
                    float _19258 = abs(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 256u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).SampleLevel(_75, float2(_19105, _19109), 0.0f).x);
                    float _19259 = _19253 * _19258;
                    bool _19261 = _19258 == 0.0f;
                    float _19264 = _19255 * _19258;
                    float _19268 = _19257 * _19258;
                    float _19272 = (-0.0f) - (((_19253 == 0.0f) || _19261) ? 0.0f : _19259);
                    float _19274 = (-0.0f) - (((_19255 == 0.0f) || _19261) ? 0.0f : _19264);
                    float _19276 = (-0.0f) - (((_19257 == 0.0f) || _19261) ? 0.0f : _19268);
                    float _19279 = asfloat(_19238.x) + mad(mad(asfloat(heap_srv_raw(_19161).Load<uint>(shifted(_19161, (_453 >> 2u) * 4 + 0))), _19144, mad(_19200, asfloat(heap_srv_raw(_19161).Load<uint>(shifted(_19161, (_459 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_19161).Load<uint>(shifted(_19161, (_465 >> 2u) * 4 + 0))))), _19138, _19272);
                    float _19281 = asfloat(_19238.y) + mad(mad(asfloat(heap_srv_raw(_19161).Load<uint>(shifted(_19161, (_471 >> 2u) * 4 + 0))), _19144, mad(_19200, asfloat(heap_srv_raw(_19161).Load<uint>(shifted(_19161, (_477 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_19161).Load<uint>(shifted(_19161, (_483 >> 2u) * 4 + 0))))), _19138, _19274);
                    float _19283 = asfloat(_19238.z) + mad(mad(asfloat(heap_srv_raw(_19161).Load<uint>(shifted(_19161, (_495 >> 2u) * 4 + 0))), _19144, mad(_19200, asfloat(heap_srv_raw(_19161).Load<uint>(shifted(_19161, (_501 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_19161).Load<uint>(shifted(_19161, (_507 >> 2u) * 4 + 0))))), _19138, _19276);
                    float _19284 = _19281 * _15814;
                    bool _19285 = _19281 == 0.0f;
                    float _19289 = _19281 * _19281;
                    float _19293 = mad(_19283, _15838, mad(_19279, _15811, (_19285 || (_15814 == 0.0f)) ? 0.0f : _19284));
                    float _19298 = (-0.0f) - _19293;
                    float _19300 = asfloat((_19114 && (_19116 && (0.0f > _18829))) ? 1086324736u : 1108344832u);
                    float _19301 = _19149 * _19300;
                    bool _19307 = sqrt(mad(_19298, _19293, mad(_19283, _19283, mad(_19279, _19279, _19285 ? 0.0f : _19289)))) < (((_19149 == 0.0f) || (_19300 == 0.0f)) ? 0.0f : _19301);
                    uint _19310 = uint(_19114 && (_19116 && _19307));
                    uint _19314 = (_19114 && (_19116 && ((0.0f == _19136) && _19307))) ? 0u : _19310;
                    bool _19315 = 0u == _19314;
                    bool _19317 = _19114 && (_19116 && _19315);
                    uint _19318 = _19317 ? _15428 : _19091;
                    bool _19321 = _19095 ? false : (!_19315);
                    float _19322 = 1.0f + _19136;
                    uint _19324 = _19321 ? asuint(_19322) : _19310;
                    float _19326 = asfloat(_19091);
                    float _19327 = asfloat(_15428) - _19326;
                    uint _19333 = 1077936128u | _19324;
                    uint _19339 = _19321 ? asuint(((_19333 & 2147483647u) == 0u) ? asfloat(_19333) : min(3.0f, asfloat(_19324))) : (_19317 ? 1065353216u : _19092);
                    float _19341 = 1.0f / asfloat(_19339);
                    _19349 = _19321 ? 0u : _19117;
                    _19350 = _19321 ? asuint(mad(asfloat(_19321 ? asuint(_19341) : _19310), asfloat(_19321 ? asuint(_19327) : _19318), _19326)) : _19318;
                    _19351 = _19339;
                    _19352 = _19314;
                }
                _19357 = _19350;
                _19358 = _19351;
                _19359 = uint((0u == _19352) && (4294967295u == _19349));
            }
            bool _19362 = 0u != _19359;
            float _19363 = abs(_18829);
            float _19364 = 1.0f / _19363;
            uint _19469;
            uint _19470;
            if (0u != (_19362 ? ((_19362 && (0.0199999995529651641845703125f <= abs(asfloat(_19362 ? asuint(mad(_16414, asfloat(_19362 ? asuint(_19364) : 0u), 1.0f)) : 0u)))) ? _19359 : 0u) : 0u))
            {
                float _19378 = 1.0f / _16413;
                float _19379 = asfloat(_15631);
                float _19380 = 0.25f * _19379;
                bool _19381 = _19379 == 0.0f;
                float _19385 = 1.0f / abs(asfloat(_15645));
                float _19386 = asfloat(_15428);
                float _19390 = 1.0f / abs(asfloat(_15647));
                float _19391 = (-0.0f) - _19363;
                float _19393 = asfloat(_15644);
                float _19397 = 1.0f / abs(asfloat(_15646));
                bool _19400 = 0.02500000037252902984619140625f > abs(mad(_19391, _19378, 1.0f));
                float _19401 = asfloat(_15643);
                bool _19406 = 0.02500000037252902984619140625f > abs(mad(_19391, _19385, 1.0f));
                bool _19409 = 0.02500000037252902984619140625f > abs(mad(_19391, _19390, 1.0f));
                bool _19413 = 0.02500000037252902984619140625f > abs(mad(_19391, _19397, 1.0f));
                uint _19465;
                uint _19466;
                if (_19400 ? false : (_19406 ? false : (_19409 ? false : (!_19413))))
                {
                    _19465 = 0u;
                    _19466 = asuint(mad(0.25f, _19401, mad(0.25f, _19393, mad(0.25f, _19386, _19381 ? 0.0f : _19380))));
                }
                else
                {
                    float _19420 = asfloat(_19400 ? 1065353216u : 0u);
                    float _19421 = asfloat(_19406 ? 1065353216u : 0u);
                    float _19422 = _19420 + _19421;
                    float _19423 = asfloat(_19413 ? 1065353216u : 0u);
                    float _19424 = asfloat(_19409 ? 1065353216u : 0u);
                    float _19425 = _19423 + _19424;
                    float _19426 = _19422 + _19425;
                    float _19427 = 1.0f / _19426;
                    float _19428 = _19427 * _19421;
                    bool _19429 = _19427 == 0.0f;
                    float _19432 = (_19429 || (_19421 == 0.0f)) ? 0.0f : _19428;
                    float _19433 = _19427 * _19420;
                    float _19436 = (_19429 || (_19420 == 0.0f)) ? 0.0f : _19433;
                    float _19437 = _19427 * _19424;
                    float _19440 = (_19429 || (_19424 == 0.0f)) ? 0.0f : _19437;
                    float _19441 = _19427 * _19423;
                    float _19444 = (_19429 || (_19423 == 0.0f)) ? 0.0f : _19441;
                    float _19445 = _19379 * _19432;
                    bool _19446 = _19432 == 0.0f;
                    float _19449 = asfloat(_15633);
                    float _19450 = _19449 * _19432;
                    _19465 = asuint(mad(asfloat(_15637), _19444, mad(asfloat(_15642), _19440, mad(asfloat(_15622), _19436, ((_19449 == 0.0f) || _19446) ? 0.0f : _19450))));
                    _19466 = asuint(mad(_19401, _19444, mad(_19393, _19440, mad(_19386, _19436, (_19381 || _19446) ? 0.0f : _19445))));
                }
                _19469 = uint(asfloat(_19465));
                _19470 = _19466;
            }
            else
            {
                _19469 = uint(asfloat(_19358));
                _19470 = _19357;
            }
            float _19490 = asfloat((6.103515625e-05f <= asfloat(_19470)) ? _19470 : 0u);
            float4 _19492 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15655 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_16540, _18753), 0u));
            uint _19518 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_368 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_16540, _18753), 0u)).y);
            float _19522 = _18788 + _19490;
            float _19525 = _19492.x + _16546;
            float _19526 = _15781 - heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15573 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_16540, _18753), 0u)).x;
            float _19530 = _15734 * _19525;
            float _19534 = 1.0f / _19526;
            float _19535 = _19492.y + _18791;
            float _19538 = mad(_15726, (_15824 || (_19525 == 0.0f)) ? 0.0f : _19530, -0.5f);
            float _19540 = _15738 * _19535;
            uint _19544 = uint(_19538);
            float _19546 = _15817 + heap_tex2darray(min(asuint(asfloat(_54.Load<uint>((_326 >> 2u) * 4 + 0))), 999999u)).Load(int4(uint3(_16541, _18754, 0u), 0u)).x;
            float _19547 = mad(_15730, (_15841 || (_19535 == 0.0f)) ? 0.0f : _19540, -0.5f);
            float _19548 = _15716 * _19534;
            float _19551 = (_15850 || (_19534 == 0.0f)) ? 0.0f : _19548;
            float _19554 = frac(_19546);
            float _19556 = (_19554 >= 1.0f) ? 0.999999940395355224609375f : _19554;
            float _19560 = (-0.0f) - _19551;
            float _19561 = ((1u == (3u & _19518)) || ((2u == (7u & _19518)) || (1u == (1u & (_19518 >> 6u))))) ? _19560 : _19551;
            uint _19562 = uint(_19547);
            uint _20090;
            uint _20091;
            uint _20092;
            if ((_15787 > _19544) || (_15794 < _19544))
            {
                _20090 = _15428;
                _20091 = 1065353216u;
                _20092 = 0u;
            }
            else
            {
                uint _19564 = _142 + 1u;
                float _19569 = frac(_19538);
                float _19571 = (_19569 >= 1.0f) ? 0.999999940395355224609375f : _19569;
                uint _19572 = (_141 << 2u) & 4u;
                float _19573 = frac(_19547);
                float _19575 = (_19573 >= 1.0f) ? 0.999999940395355224609375f : _19573;
                float _19576 = 1.0f / float(_19564 & 255u);
                float _19578 = 1.0f - _19571;
                float _19580 = 4294966784.0f * _19576;
                uint _19584 = WaveReadLaneFirst(uint((_19576 == 0.0f) ? 0.0f : _19580));
                uint _19596 = uint((uint64_t(_19544) * uint64_t(_19584 + uint((uint64_t(_19584) * uint64_t((~_142) * _19584)) >> 32ull))) >> 32ull);
                uint _19598 = _19544 - (_19596 * _19564);
                bool _19600 = _19564 <= _19598;
                uint _19603 = _19600 ? (1u + _19596) : _19596;
                uint _19608 = _15799 + _19544;
                uint _19613 = _15804 + _19562;
                float _19619 = 1.0f - _19575;
                float _19620 = mad(_19578, _19575, _19619);
                float _19621 = mad(_19575, _19571, _19620);
                bool _19624 = (0.0f < _19621) || (0.0f > _19621);
                float _19625 = _19619 * _19578;
                uint _19631 = _19624 ? asuint(((_19619 == 0.0f) || (_19578 == 0.0f)) ? 0.0f : _19625) : asuint(_19578);
                float _19632 = _19621 * _19556;
                uint _19639 = _19624 ? 0u : 4294967295u;
                float _19640 = asfloat(_19624 ? asuint(((_19621 == 0.0f) || (_19556 == 0.0f)) ? 0.0f : _19632) : asuint(_19556));
                bool _19642 = _19640 > asfloat(_19631);
                bool _19644 = _19624 && _19642;
                uint _19653 = _19644 ? ((_19624 && (_19642 && (_19640 > _19619))) ? (_19644 ? ((_19624 && (_19642 && (_19640 > _19620))) ? 3u : 2u) : _19639) : 1u) : _19639;
                uint _19654 = 1u & _19653;
                uint _19655 = _19654 + ((_19572 ^ 7u) & ((_19564 <= (_19600 ? (_19598 - _19564) : _19598)) ? (1u + _19603) : _19603));
                uint _19656 = _19653 >> 1u;
                uint _19659 = _19656 + (7u & _19562);
                bool _19662 = int(7u) < int(_19659);
                uint _19668 = _19662 ? (_19659 + (_19662 ? ((_19662 ? uint(int(_19659) >> int(31u)) : _19655) >> 29u) : _19655)) : _19655;
                uint _19670 = _19662 ? (4294967288u & _19668) : _19631;
                uint _19674 = _19662 ? (_19659 - _19670) : _19659;
                uint _19694;
                uint _19695;
                if (_19662)
                {
                    _19694 = _19674;
                    _19695 = _19662 ? uint(int(_19668) >> int(3u)) : _19655;
                }
                else
                {
                    bool _19675 = int(0u) > int(_19674);
                    uint _19677 = _19675 ? (1u + _19674) : _19674;
                    uint _19683 = _19675 ? (_19677 + (_19675 ? ((_19675 ? uint(int(_19677) >> int(31u)) : 0u) >> 29u) : 0u)) : 0u;
                    _19694 = _19675 ? (7u + (_19675 ? (_19677 - (_19675 ? (4294967288u & _19683) : _19670)) : _19674)) : _19674;
                    _19695 = _19675 ? (4294967295u + (_19675 ? uint(int(_19683) >> int(3u)) : 0u)) : 0u;
                }
                uint _19708 = ((7u < _19655) ? (_19655 >> 3u) : 0u) + uint(int(_19608 + (uint(int(_19608) >> int(31u)) >> 29u)) >> int(3u));
                uint _19709 = _19695 + uint(int(_19613 + (uint(int(_19613) >> int(31u)) >> 29u)) >> int(3u));
                uint _19713 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 320u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_19708, _19709), 0u)).x);
                uint _19823;
                uint _19824;
                if (4294967295u != _19713)
                {
                    float _19727 = 1.0f / 255.0f;
                    float _19732 = float(_19713);
                    float _19733 = _19732 * _19727;
                    uint _24229;
                    uint _24230;
                    if (255u < _19713)
                    {
                        uint4 _19751 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_126 >> 2u) * 4 + 0))), 5u));
                        uint _19752 = _19751.x;
                        float _19757 = 1.0f / float(_19752);
                        float _19758 = 4294966784.0f * _19757;
                        uint _19762 = WaveReadLaneFirst(uint((_19757 == 0.0f) ? 0.0f : _19758));
                        uint _19763 = 4294967040u + _19713;
                        uint _19775 = uint((uint64_t(_19763) * uint64_t(_19762 + uint((uint64_t(_19762) * uint64_t((-_19752) * _19762)) >> 32ull))) >> 32ull);
                        uint _19778 = _19763 - (_19775 * _19752);
                        bool _19779 = _19752 <= _19778;
                        uint _19781 = _19779 ? (1u + _19775) : _19775;
                        uint _19785 = (_19752 <= (_19779 ? (_19778 - _19752) : _19778)) ? (1u + _19781) : _19781;
                        uint _19807 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 224u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2((((_19572 ^ 4u) + 4u) * (_19763 - (_19785 * _19752))) + (7u & _19655), (_19785 << 3u) + _19694), 0u)).x);
                        float _19812 = float((_19807 >> 2u) & 255u);
                        float _19813 = 0.01587301678955554962158203125f * _19812;
                        float _19815 = (_19812 == 0.0f) ? 0.0f : _19813;
                        float _19819 = _19815 * _19815;
                        _24229 = asuint((_19815 == 0.0f) ? 0.0f : _19819);
                        _24230 = asuint(float((_19807 & 3u) & 255u));
                    }
                    else
                    {
                        _24229 = asuint(((_19732 == 0.0f) || (_19727 == 0.0f)) ? 0.0f : _19733);
                        _24230 = asuint(float(asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 352u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_19708, _19709), 0u)).x)));
                    }
                    _19823 = _24229;
                    _19824 = _24230;
                }
                else
                {
                    _19823 = _15428;
                    _19824 = 0u;
                }
                bool _19827 = 5u != _412;
                float _19832 = 0.5f + float(int(uint(int(_19538)) + _19654));
                float _19833 = 0.5f + float(int(uint(int(_19547)) + _19656));
                float _19834 = _15734 * _19832;
                float _19837 = (_15824 || (_19832 == 0.0f)) ? 0.0f : _19834;
                float _19838 = _15738 * _19833;
                float _19841 = (_15841 || (_19833 == 0.0f)) ? 0.0f : _19838;
                float _19842 = mad(_19837, 2.0f, -1.0f);
                bool _19846 = abs(_19842) < 1.0f;
                bool _19848 = abs(mad(_19841, 2.0f, -1.0f)) < 1.0f;
                uint _19849 = _19827 ? 4294967295u : 0u;
                uint _20082;
                uint _20083;
                uint _20084;
                uint _20085;
                if (_19846 ? (!_19848) : true)
                {
                    _20082 = _19849;
                    _20083 = _15428;
                    _20084 = 1065353216u;
                    _20085 = 0u;
                }
                else
                {
                    float _19864 = _15712 + _15712;
                    float _19865 = _18791 + _18791;
                    float _19866 = _16546 + _16546;
                    float _19868 = asfloat(_19824);
                    float _19870 = abs(_19561);
                    float _19871 = _19870 * _19864;
                    float _19875 = ((_19870 == 0.0f) || (_19864 == 0.0f)) ? 0.0f : _19871;
                    float _19876 = (-0.0f) - _19865;
                    float _19877 = mad(_19876, _15738, 1.0f);
                    float _19878 = mad(_19866, _15734, -1.0f);
                    uint _19889 = min(asuint(asfloat(_54.Load<uint>((_344 >> 2u) * 4 + 0))), 999999u);
                    float _19927 = 1.0f / _15730;
                    float _19928 = _19875 * _19927;
                    float _19932 = ((_19875 == 0.0f) || (_19927 == 0.0f)) ? 0.0f : _19928;
                    uint _19948 = asuint(asfloat(_54.Load<uint>((min((((_119 + 5824u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                    uint4 _19952 = asuint(table_cbv(_19948, 0u));
                    uint4 _19958 = asuint(table_cbv(_19948, 1u));
                    uint4 _19964 = asuint(table_cbv(_19948, 2u));
                    uint4 _19970 = asuint(table_cbv(_19948, 3u));
                    float _19974 = 1.0f - mad(_15738, _19833, _19841);
                    float _19985 = mad(asfloat(_19952.x), _19842, mad(asfloat(_19952.y), _19974, asfloat(_19952.z)));
                    float _19987 = mad(asfloat(_19958.x), _19842, mad(asfloat(_19958.y), _19974, asfloat(_19958.z)));
                    float _19989 = mad(asfloat(_19964.x), _19842, mad(asfloat(_19964.y), _19974, asfloat(_19964.z)));
                    float _19990 = abs(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 256u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).SampleLevel(_75, float2(_19837, _19841), 0.0f).x);
                    float _19991 = _19985 * _19990;
                    bool _19993 = _19990 == 0.0f;
                    float _19996 = _19987 * _19990;
                    float _20000 = _19989 * _19990;
                    float _20004 = (-0.0f) - (((_19985 == 0.0f) || _19993) ? 0.0f : _19991);
                    float _20006 = (-0.0f) - (((_19987 == 0.0f) || _19993) ? 0.0f : _19996);
                    float _20008 = (-0.0f) - (((_19989 == 0.0f) || _19993) ? 0.0f : _20000);
                    float _20011 = asfloat(_19970.x) + mad(mad(asfloat(heap_srv_raw(_19889).Load<uint>(shifted(_19889, (_453 >> 2u) * 4 + 0))), _19878, mad(_19877, asfloat(heap_srv_raw(_19889).Load<uint>(shifted(_19889, (_459 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_19889).Load<uint>(shifted(_19889, (_465 >> 2u) * 4 + 0))))), _19870, _20004);
                    float _20013 = asfloat(_19970.y) + mad(mad(asfloat(heap_srv_raw(_19889).Load<uint>(shifted(_19889, (_471 >> 2u) * 4 + 0))), _19878, mad(_19877, asfloat(heap_srv_raw(_19889).Load<uint>(shifted(_19889, (_477 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_19889).Load<uint>(shifted(_19889, (_483 >> 2u) * 4 + 0))))), _19870, _20006);
                    float _20015 = asfloat(_19970.z) + mad(mad(asfloat(heap_srv_raw(_19889).Load<uint>(shifted(_19889, (_495 >> 2u) * 4 + 0))), _19878, mad(_19877, asfloat(heap_srv_raw(_19889).Load<uint>(shifted(_19889, (_501 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_19889).Load<uint>(shifted(_19889, (_507 >> 2u) * 4 + 0))))), _19870, _20008);
                    float _20016 = _20013 * _15814;
                    bool _20017 = _20013 == 0.0f;
                    float _20021 = _20013 * _20013;
                    float _20028 = asfloat((_19846 && (_19848 && (0.0f > _19561))) ? 1086324736u : 1108344832u);
                    float _20029 = _19932 * _20028;
                    float _20033 = ((_19932 == 0.0f) || (_20028 == 0.0f)) ? 0.0f : _20029;
                    float _20035 = mad(_20015, _15838, mad(_20011, _15811, (_20017 || (_15814 == 0.0f)) ? 0.0f : _20016));
                    float _20037 = (-0.0f) - _20035;
                    bool _20040 = sqrt(mad(_20037, _20035, mad(_20015, _20015, mad(_20011, _20011, _20017 ? 0.0f : _20021)))) < _20033;
                    uint _20043 = uint(_19846 && (_19848 && _20040));
                    uint _20047 = (_19846 && (_19848 && ((0.0f == _19868) && _20040))) ? 0u : _20043;
                    bool _20048 = 0u == _20047;
                    bool _20050 = _19846 && (_19848 && _20048);
                    bool _20054 = _19827 ? false : (!_20048);
                    float _20055 = 1.0f + _19868;
                    uint _20057 = _20054 ? asuint(_20055) : _20043;
                    float _20059 = asfloat(_19823);
                    float _20060 = asfloat(_15428) - _20059;
                    uint _20066 = 1077936128u | _20057;
                    uint _20072 = _20054 ? asuint(((_20066 & 2147483647u) == 0u) ? asfloat(_20066) : min(3.0f, asfloat(_20057))) : (_20050 ? 1065353216u : _19824);
                    float _20074 = 1.0f / asfloat(_20072);
                    _20082 = _20054 ? 0u : _19849;
                    _20083 = _20054 ? asuint(mad(asfloat(_20054 ? asuint(_20074) : _20043), asfloat(_20054 ? asuint(_20060) : asuint(_20033)), _20059)) : (_20050 ? _15428 : _19823);
                    _20084 = _20072;
                    _20085 = _20047;
                }
                _20090 = _20083;
                _20091 = _20084;
                _20092 = uint((0u == _20085) && (4294967295u == _20082));
            }
            bool _20095 = 0u != _20092;
            float _20096 = abs(_19561);
            float _20097 = 1.0f / _20096;
            uint _20202;
            uint _20203;
            if (0u != (_20095 ? ((_20095 && (0.0199999995529651641845703125f <= abs(asfloat(_20095 ? asuint(mad(_16414, asfloat(_20095 ? asuint(_20097) : _20091), 1.0f)) : 0u)))) ? _20092 : 0u) : 0u))
            {
                float _20113 = 1.0f / abs(asfloat(_15645));
                float _20114 = asfloat(_15631);
                float _20115 = 0.25f * _20114;
                bool _20116 = _20114 == 0.0f;
                float _20118 = 1.0f / _16413;
                float _20119 = asfloat(_15428);
                float _20123 = 1.0f / abs(asfloat(_15647));
                float _20124 = (-0.0f) - _20096;
                float _20126 = asfloat(_15644);
                float _20130 = 1.0f / abs(asfloat(_15646));
                bool _20133 = 0.02500000037252902984619140625f > abs(mad(_20124, _20113, 1.0f));
                float _20134 = asfloat(_15643);
                bool _20139 = 0.02500000037252902984619140625f > abs(mad(_20124, _20118, 1.0f));
                bool _20142 = 0.02500000037252902984619140625f > abs(mad(_20124, _20123, 1.0f));
                bool _20146 = 0.02500000037252902984619140625f > abs(mad(_20124, _20130, 1.0f));
                uint _20198;
                uint _20199;
                if (_20133 ? false : (_20139 ? false : (_20142 ? false : (!_20146))))
                {
                    _20198 = 0u;
                    _20199 = asuint(mad(0.25f, _20134, mad(0.25f, _20126, mad(0.25f, _20119, _20116 ? 0.0f : _20115))));
                }
                else
                {
                    float _20153 = asfloat(_20139 ? 1065353216u : 0u);
                    float _20154 = asfloat(_20133 ? 1065353216u : 0u);
                    float _20155 = _20153 + _20154;
                    float _20156 = asfloat(_20146 ? 1065353216u : 0u);
                    float _20157 = asfloat(_20142 ? 1065353216u : 0u);
                    float _20158 = _20156 + _20157;
                    float _20159 = _20155 + _20158;
                    float _20160 = 1.0f / _20159;
                    float _20161 = _20160 * _20154;
                    bool _20162 = _20160 == 0.0f;
                    float _20165 = (_20162 || (_20154 == 0.0f)) ? 0.0f : _20161;
                    float _20166 = _20160 * _20153;
                    float _20169 = (_20162 || (_20153 == 0.0f)) ? 0.0f : _20166;
                    float _20170 = _20160 * _20157;
                    float _20173 = (_20162 || (_20157 == 0.0f)) ? 0.0f : _20170;
                    float _20174 = _20160 * _20156;
                    float _20177 = (_20162 || (_20156 == 0.0f)) ? 0.0f : _20174;
                    float _20178 = _20114 * _20165;
                    bool _20179 = _20165 == 0.0f;
                    float _20182 = asfloat(_15633);
                    float _20183 = _20182 * _20165;
                    _20198 = asuint(mad(asfloat(_15637), _20177, mad(asfloat(_15642), _20173, mad(asfloat(_15622), _20169, ((_20182 == 0.0f) || _20179) ? 0.0f : _20183))));
                    _20199 = asuint(mad(_20134, _20177, mad(_20126, _20173, mad(_20119, _20169, (_20116 || _20179) ? 0.0f : _20178))));
                }
                _20202 = uint(asfloat(_20198));
                _20203 = _20199;
            }
            else
            {
                _20202 = uint(asfloat(_20091));
                _20203 = _20090;
            }
            float4 _20222 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15655 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_17278, _18753), 0u));
            uint _20248 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_368 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_17278, _18753), 0u)).y);
            float _20253 = asfloat((6.103515625e-05f <= asfloat(_20203)) ? _20203 : 0u);
            float _20254 = _19522 + _20253;
            float _20258 = _20222.x + _17285;
            float _20259 = _15781 - heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15573 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_17278, _18753), 0u)).x;
            float _20263 = _15734 * _20258;
            float _20267 = _20222.y + _18791;
            float _20268 = 1.0f / _20259;
            float _20271 = mad(_15726, (_15824 || (_20258 == 0.0f)) ? 0.0f : _20263, -0.5f);
            float _20273 = _15738 * _20267;
            float _20277 = _15817 + heap_tex2darray(min(asuint(asfloat(_54.Load<uint>((_326 >> 2u) * 4 + 0))), 999999u)).Load(int4(uint3(_17279, _18754, 0u), 0u)).x;
            uint _20278 = uint(_20271);
            float _20280 = _15716 * _20268;
            float _20283 = (_15850 || (_20268 == 0.0f)) ? 0.0f : _20280;
            float _20284 = mad(_15730, (_15841 || (_20267 == 0.0f)) ? 0.0f : _20273, -0.5f);
            float _20285 = frac(_20277);
            float _20287 = (_20285 >= 1.0f) ? 0.999999940395355224609375f : _20285;
            uint _20291 = uint(_20284);
            float _20294 = (-0.0f) - _20283;
            float _20295 = ((1u == (3u & _20248)) || ((2u == (7u & _20248)) || (1u == (1u & (_20248 >> 6u))))) ? _20294 : _20283;
            uint _20823;
            uint _20824;
            uint _20825;
            uint _20826;
            if ((_15787 > _20278) || (_15794 < _20278))
            {
                _20823 = _15428;
                _20824 = 1065353216u;
                _20825 = _20291;
                _20826 = 0u;
            }
            else
            {
                uint _20297 = _142 + 1u;
                float _20302 = frac(_20271);
                float _20304 = (_20302 >= 1.0f) ? 0.999999940395355224609375f : _20302;
                uint _20305 = (_141 << 2u) & 4u;
                float _20306 = frac(_20284);
                float _20308 = (_20306 >= 1.0f) ? 0.999999940395355224609375f : _20306;
                float _20309 = 1.0f / float(_20297 & 255u);
                float _20311 = 1.0f - _20304;
                float _20313 = 4294966784.0f * _20309;
                uint _20317 = WaveReadLaneFirst(uint((_20309 == 0.0f) ? 0.0f : _20313));
                uint _20329 = uint((uint64_t(_20278) * uint64_t(_20317 + uint((uint64_t(_20317) * uint64_t((~_142) * _20317)) >> 32ull))) >> 32ull);
                uint _20331 = _20278 - (_20329 * _20297);
                bool _20333 = _20297 <= _20331;
                uint _20336 = _20333 ? (1u + _20329) : _20329;
                uint _20341 = _15799 + _20278;
                uint _20346 = _15804 + _20291;
                float _20352 = 1.0f - _20308;
                float _20353 = mad(_20311, _20308, _20352);
                float _20354 = mad(_20308, _20304, _20353);
                bool _20357 = (0.0f < _20354) || (0.0f > _20354);
                float _20358 = _20352 * _20311;
                uint _20364 = _20357 ? asuint(((_20352 == 0.0f) || (_20311 == 0.0f)) ? 0.0f : _20358) : asuint(_20311);
                float _20365 = _20354 * _20287;
                uint _20372 = _20357 ? 0u : 4294967295u;
                float _20373 = asfloat(_20357 ? asuint(((_20354 == 0.0f) || (_20287 == 0.0f)) ? 0.0f : _20365) : asuint(_20287));
                bool _20375 = _20373 > asfloat(_20364);
                bool _20377 = _20357 && _20375;
                uint _20386 = _20377 ? ((_20357 && (_20375 && (_20373 > _20352))) ? (_20377 ? ((_20357 && (_20375 && (_20373 > _20353))) ? 3u : 2u) : _20372) : 1u) : _20372;
                uint _20387 = 1u & _20386;
                uint _20388 = _20387 + ((_20305 ^ 7u) & ((_20297 <= (_20333 ? (_20331 - _20297) : _20331)) ? (1u + _20336) : _20336));
                uint _20389 = _20386 >> 1u;
                uint _20392 = _20389 + (7u & _20291);
                bool _20395 = int(7u) < int(_20392);
                uint _20401 = _20395 ? (_20392 + (_20395 ? ((_20395 ? uint(int(_20392) >> int(31u)) : _20388) >> 29u) : _20388)) : _20388;
                uint _20403 = _20395 ? (4294967288u & _20401) : _20364;
                uint _20407 = _20395 ? (_20392 - _20403) : _20392;
                uint _20427;
                uint _20428;
                if (_20395)
                {
                    _20427 = _20407;
                    _20428 = _20395 ? uint(int(_20401) >> int(3u)) : _20388;
                }
                else
                {
                    bool _20408 = int(0u) > int(_20407);
                    uint _20410 = _20408 ? (1u + _20407) : _20407;
                    uint _20416 = _20408 ? (_20410 + (_20408 ? ((_20408 ? uint(int(_20410) >> int(31u)) : 0u) >> 29u) : 0u)) : 0u;
                    _20427 = _20408 ? (7u + (_20408 ? (_20410 - (_20408 ? (4294967288u & _20416) : _20403)) : _20407)) : _20407;
                    _20428 = _20408 ? (4294967295u + (_20408 ? uint(int(_20416) >> int(3u)) : 0u)) : 0u;
                }
                uint _20441 = ((7u < _20388) ? (_20388 >> 3u) : 0u) + uint(int(_20341 + (uint(int(_20341) >> int(31u)) >> 29u)) >> int(3u));
                uint _20442 = _20428 + uint(int(_20346 + (uint(int(_20346) >> int(31u)) >> 29u)) >> int(3u));
                uint _20446 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 320u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_20441, _20442), 0u)).x);
                uint _20556;
                uint _20557;
                if (4294967295u != _20446)
                {
                    float _20460 = 1.0f / 255.0f;
                    float _20465 = float(_20446);
                    float _20466 = _20465 * _20460;
                    uint _24227;
                    uint _24228;
                    if (255u < _20446)
                    {
                        uint4 _20484 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_126 >> 2u) * 4 + 0))), 5u));
                        uint _20485 = _20484.x;
                        float _20490 = 1.0f / float(_20485);
                        float _20491 = 4294966784.0f * _20490;
                        uint _20495 = WaveReadLaneFirst(uint((_20490 == 0.0f) ? 0.0f : _20491));
                        uint _20496 = 4294967040u + _20446;
                        uint _20508 = uint((uint64_t(_20496) * uint64_t(_20495 + uint((uint64_t(_20495) * uint64_t((-_20485) * _20495)) >> 32ull))) >> 32ull);
                        uint _20510 = _20496 - (_20508 * _20485);
                        bool _20512 = _20485 <= _20510;
                        uint _20514 = _20512 ? (1u + _20508) : _20508;
                        uint _20518 = (_20485 <= (_20512 ? (_20510 - _20485) : _20510)) ? (1u + _20514) : _20514;
                        uint _20540 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 224u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2((((_20305 ^ 4u) + 4u) * (_20496 - (_20518 * _20485))) + (7u & _20388), (_20518 << 3u) + _20427), 0u)).x);
                        float _20545 = float((_20540 >> 2u) & 255u);
                        float _20546 = 0.01587301678955554962158203125f * _20545;
                        float _20548 = (_20545 == 0.0f) ? 0.0f : _20546;
                        float _20552 = _20548 * _20548;
                        _24227 = asuint((_20548 == 0.0f) ? 0.0f : _20552);
                        _24228 = asuint(float((_20540 & 3u) & 255u));
                    }
                    else
                    {
                        _24227 = asuint(((_20465 == 0.0f) || (_20460 == 0.0f)) ? 0.0f : _20466);
                        _24228 = asuint(float(asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 352u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_20441, _20442), 0u)).x)));
                    }
                    _20556 = _24227;
                    _20557 = _24228;
                }
                else
                {
                    _20556 = _15428;
                    _20557 = 0u;
                }
                bool _20560 = 6u != _412;
                float _20565 = 0.5f + float(int(uint(int(_20271)) + _20387));
                float _20566 = 0.5f + float(int(uint(int(_20284)) + _20389));
                float _20567 = _15734 * _20565;
                float _20570 = (_15824 || (_20565 == 0.0f)) ? 0.0f : _20567;
                float _20571 = _15738 * _20566;
                float _20574 = (_15841 || (_20566 == 0.0f)) ? 0.0f : _20571;
                float _20575 = mad(_20570, 2.0f, -1.0f);
                bool _20579 = abs(_20575) < 1.0f;
                bool _20581 = abs(mad(_20574, 2.0f, -1.0f)) < 1.0f;
                uint _20582 = _20560 ? 4294967295u : 0u;
                uint _20815;
                uint _20816;
                uint _20817;
                uint _20818;
                if (_20579 ? (!_20581) : true)
                {
                    _20815 = _20582;
                    _20816 = _15428;
                    _20817 = 1065353216u;
                    _20818 = 0u;
                }
                else
                {
                    float _20597 = _18791 + _18791;
                    float _20598 = _17285 + _17285;
                    float _20600 = asfloat(_20557);
                    float _20602 = (-0.0f) - _20597;
                    float _20603 = mad(_20602, _15738, 1.0f);
                    float _20604 = mad(_20598, _15734, -1.0f);
                    uint _20615 = min(asuint(asfloat(_54.Load<uint>((_344 >> 2u) * 4 + 0))), 999999u);
                    float _20653 = _15712 + _15712;
                    float _20654 = abs(_20295);
                    float _20655 = _20654 * _20653;
                    float _20659 = ((_20654 == 0.0f) || (_20653 == 0.0f)) ? 0.0f : _20655;
                    float _20660 = 1.0f / _15730;
                    float _20661 = _20659 * _20660;
                    float _20665 = ((_20659 == 0.0f) || (_20660 == 0.0f)) ? 0.0f : _20661;
                    uint _20681 = asuint(asfloat(_54.Load<uint>((min((((_119 + 5824u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                    uint4 _20685 = asuint(table_cbv(_20681, 0u));
                    uint4 _20691 = asuint(table_cbv(_20681, 1u));
                    uint4 _20697 = asuint(table_cbv(_20681, 2u));
                    uint4 _20703 = asuint(table_cbv(_20681, 3u));
                    float _20707 = 1.0f - mad(_15738, _20566, _20574);
                    float _20718 = mad(asfloat(_20685.x), _20575, mad(asfloat(_20685.y), _20707, asfloat(_20685.z)));
                    float _20720 = mad(asfloat(_20691.x), _20575, mad(asfloat(_20691.y), _20707, asfloat(_20691.z)));
                    float _20722 = mad(asfloat(_20697.x), _20575, mad(asfloat(_20697.y), _20707, asfloat(_20697.z)));
                    float _20723 = abs(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 256u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).SampleLevel(_75, float2(_20570, _20574), 0.0f).x);
                    float _20724 = _20718 * _20723;
                    bool _20726 = _20723 == 0.0f;
                    float _20729 = _20720 * _20723;
                    float _20733 = _20722 * _20723;
                    float _20737 = (-0.0f) - (((_20718 == 0.0f) || _20726) ? 0.0f : _20724);
                    float _20739 = (-0.0f) - (((_20720 == 0.0f) || _20726) ? 0.0f : _20729);
                    float _20741 = (-0.0f) - (((_20722 == 0.0f) || _20726) ? 0.0f : _20733);
                    float _20744 = asfloat(_20703.x) + mad(mad(asfloat(heap_srv_raw(_20615).Load<uint>(shifted(_20615, (_453 >> 2u) * 4 + 0))), _20604, mad(_20603, asfloat(heap_srv_raw(_20615).Load<uint>(shifted(_20615, (_459 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_20615).Load<uint>(shifted(_20615, (_465 >> 2u) * 4 + 0))))), _20654, _20737);
                    float _20746 = asfloat(_20703.y) + mad(mad(asfloat(heap_srv_raw(_20615).Load<uint>(shifted(_20615, (_471 >> 2u) * 4 + 0))), _20604, mad(_20603, asfloat(heap_srv_raw(_20615).Load<uint>(shifted(_20615, (_477 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_20615).Load<uint>(shifted(_20615, (_483 >> 2u) * 4 + 0))))), _20654, _20739);
                    float _20748 = asfloat(_20703.z) + mad(mad(asfloat(heap_srv_raw(_20615).Load<uint>(shifted(_20615, (_495 >> 2u) * 4 + 0))), _20604, mad(_20603, asfloat(heap_srv_raw(_20615).Load<uint>(shifted(_20615, (_501 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_20615).Load<uint>(shifted(_20615, (_507 >> 2u) * 4 + 0))))), _20654, _20741);
                    float _20749 = _20746 * _15814;
                    bool _20750 = _20746 == 0.0f;
                    float _20754 = _20746 * _20746;
                    float _20758 = mad(_20748, _15838, mad(_20744, _15811, (_20750 || (_15814 == 0.0f)) ? 0.0f : _20749));
                    float _20763 = (-0.0f) - _20758;
                    float _20765 = asfloat((_20579 && (_20581 && (0.0f > _20295))) ? 1086324736u : 1108344832u);
                    float _20766 = _20665 * _20765;
                    float _20770 = ((_20665 == 0.0f) || (_20765 == 0.0f)) ? 0.0f : _20766;
                    bool _20773 = sqrt(mad(_20763, _20758, mad(_20748, _20748, mad(_20744, _20744, _20750 ? 0.0f : _20754)))) < _20770;
                    uint _20776 = uint(_20579 && (_20581 && _20773));
                    uint _20780 = (_20579 && (_20581 && ((0.0f == _20600) && _20773))) ? 0u : _20776;
                    bool _20781 = 0u == _20780;
                    bool _20783 = _20579 && (_20581 && _20781);
                    uint _20784 = _20783 ? _15428 : _20556;
                    bool _20787 = _20560 ? false : (!_20781);
                    float _20788 = 1.0f + _20600;
                    uint _20790 = _20787 ? asuint(_20788) : _20776;
                    float _20792 = asfloat(_20556);
                    float _20793 = asfloat(_15428) - _20792;
                    uint _20799 = 1077936128u | _20790;
                    uint _20805 = _20787 ? asuint(((_20799 & 2147483647u) == 0u) ? asfloat(_20799) : min(3.0f, asfloat(_20790))) : (_20783 ? 1065353216u : _20557);
                    float _20807 = 1.0f / asfloat(_20805);
                    _20815 = _20787 ? 0u : _20582;
                    _20816 = _20787 ? asuint(mad(asfloat(_20787 ? asuint(_20807) : _20784), asfloat(_20787 ? asuint(_20793) : asuint(_20770)), _20792)) : _20784;
                    _20817 = _20805;
                    _20818 = _20780;
                }
                _20823 = _20816;
                _20824 = _20817;
                _20825 = _20818;
                _20826 = uint((0u == _20818) && (4294967295u == _20815));
            }
            bool _20829 = 0u != _20826;
            float _20830 = abs(_20295);
            float _20831 = 1.0f / _20830;
            uint _20936;
            uint _20937;
            uint _20938;
            if (0u != (_20829 ? ((_20829 && (0.0199999995529651641845703125f <= abs(asfloat(_20829 ? asuint(mad(_16414, asfloat(_20829 ? asuint(_20831) : 0u), 1.0f)) : 0u)))) ? _20826 : 0u) : 0u))
            {
                float _20847 = 1.0f / abs(asfloat(_15645));
                float _20848 = asfloat(_15631);
                float _20849 = 0.25f * _20848;
                bool _20850 = _20848 == 0.0f;
                float _20852 = 1.0f / _16413;
                float _20853 = asfloat(_15428);
                float _20857 = 1.0f / abs(asfloat(_15647));
                float _20858 = (-0.0f) - _20830;
                float _20860 = asfloat(_15644);
                float _20864 = 1.0f / abs(asfloat(_15646));
                bool _20867 = 0.02500000037252902984619140625f > abs(mad(_20858, _20847, 1.0f));
                float _20868 = asfloat(_15643);
                bool _20873 = 0.02500000037252902984619140625f > abs(mad(_20858, _20852, 1.0f));
                bool _20876 = 0.02500000037252902984619140625f > abs(mad(_20858, _20857, 1.0f));
                bool _20880 = 0.02500000037252902984619140625f > abs(mad(_20858, _20864, 1.0f));
                uint _20932;
                uint _20933;
                if (_20867 ? false : (_20873 ? false : (_20876 ? false : (!_20880))))
                {
                    _20932 = asuint(mad(0.25f, _20868, mad(0.25f, _20860, mad(0.25f, _20853, _20850 ? 0.0f : _20849))));
                    _20933 = 0u;
                }
                else
                {
                    float _20887 = asfloat(_20873 ? 1065353216u : 0u);
                    float _20888 = asfloat(_20867 ? 1065353216u : 0u);
                    float _20889 = _20887 + _20888;
                    float _20890 = asfloat(_20880 ? 1065353216u : 0u);
                    float _20891 = asfloat(_20876 ? 1065353216u : 0u);
                    float _20892 = _20890 + _20891;
                    float _20893 = _20889 + _20892;
                    float _20894 = 1.0f / _20893;
                    float _20895 = _20894 * _20888;
                    bool _20896 = _20894 == 0.0f;
                    float _20899 = (_20896 || (_20888 == 0.0f)) ? 0.0f : _20895;
                    float _20900 = _20894 * _20887;
                    float _20903 = (_20896 || (_20887 == 0.0f)) ? 0.0f : _20900;
                    float _20904 = _20894 * _20891;
                    float _20907 = (_20896 || (_20891 == 0.0f)) ? 0.0f : _20904;
                    float _20908 = _20894 * _20890;
                    float _20911 = (_20896 || (_20890 == 0.0f)) ? 0.0f : _20908;
                    float _20912 = _20848 * _20899;
                    bool _20913 = _20899 == 0.0f;
                    float _20916 = asfloat(_15633);
                    float _20917 = _20916 * _20899;
                    _20932 = asuint(mad(_20868, _20911, mad(_20860, _20907, mad(_20853, _20903, (_20850 || _20913) ? 0.0f : _20912))));
                    _20933 = asuint(mad(asfloat(_15637), _20911, mad(asfloat(_15642), _20907, mad(asfloat(_15622), _20903, ((_20916 == 0.0f) || _20913) ? 0.0f : _20917))));
                }
                _20936 = uint(asfloat(_20933));
                _20937 = _20932;
                _20938 = _20933;
            }
            else
            {
                _20936 = uint(asfloat(_20824));
                _20937 = _20823;
                _20938 = _20825;
            }
            float4 _20957 = heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15655 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_18015, _18753), 0u));
            uint _20983 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_368 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_18015, _18753), 0u)).y);
            float _20988 = asfloat((6.103515625e-05f <= asfloat(_20937)) ? _20937 : 0u);
            float _20989 = _20254 + _20988;
            float _20992 = _20957.x + _18053;
            float _20993 = _15781 - heap_tex2d(min(asuint(asfloat(_54.Load<uint>((_15573 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_18015, _18753), 0u)).x;
            float _20997 = _15734 * _20992;
            float _21001 = _20957.y + _18791;
            float _21002 = 1.0f / _20993;
            float _21005 = mad(_15726, (_15824 || (_20992 == 0.0f)) ? 0.0f : _20997, -0.5f);
            float _21007 = _15738 * _21001;
            uint _21012 = uint(_21005);
            float _21014 = _15716 * _21002;
            float _21017 = (_15850 || (_21002 == 0.0f)) ? 0.0f : _21014;
            float _21018 = _15817 + heap_tex2darray(min(asuint(asfloat(_54.Load<uint>((_326 >> 2u) * 4 + 0))), 999999u)).Load(int4(uint3(_18016, _18754, 0u), 0u)).x;
            float _21019 = mad(_15730, (_15841 || (_21001 == 0.0f)) ? 0.0f : _21007, -0.5f);
            float _21022 = frac(_21018);
            float _21024 = (_21022 >= 1.0f) ? 0.999999940395355224609375f : _21022;
            float _21027 = (-0.0f) - _21017;
            float _21028 = ((1u == (3u & _20983)) || ((2u == (7u & _20983)) || (1u == (1u & (_20983 >> 6u))))) ? _21027 : _21017;
            uint _21029 = uint(_21019);
            uint _21558;
            uint _21559;
            uint _21560;
            uint _21561;
            if ((_15787 > _21012) || (_15794 < _21012))
            {
                _21558 = _18054;
                _21559 = 1065353216u;
                _21560 = 0u;
                _21561 = _15428;
            }
            else
            {
                uint _21032 = _142 + 1u;
                uint _21036 = (_141 << 2u) & 4u;
                float _21037 = frac(_21005);
                float _21039 = (_21037 >= 1.0f) ? 0.999999940395355224609375f : _21037;
                float _21041 = frac(_21019);
                float _21043 = (_21041 >= 1.0f) ? 0.999999940395355224609375f : _21041;
                float _21044 = 1.0f / float(_21032 & 255u);
                float _21045 = 1.0f - _21039;
                float _21047 = 1.0f - _21043;
                float _21048 = mad(_21045, _21043, _21047);
                float _21049 = 4294966784.0f * _21044;
                float _21052 = mad(_21043, _21039, _21048);
                uint _21054 = WaveReadLaneFirst(uint((_21044 == 0.0f) ? 0.0f : _21049));
                uint _21066 = uint((uint64_t(_21012) * uint64_t(_21054 + uint((uint64_t(_21054) * uint64_t((~_142) * _21054)) >> 32ull))) >> 32ull);
                uint _21068 = _21012 - (_21066 * _21032);
                bool _21070 = _21032 <= _21068;
                uint _21073 = _21070 ? (1u + _21066) : _21066;
                uint _21078 = _15799 + _21012;
                uint _21083 = _15804 + _21029;
                bool _21091 = (0.0f < _21052) || (0.0f > _21052);
                float _21092 = _21047 * _21045;
                uint _21098 = _21091 ? asuint(((_21047 == 0.0f) || (_21045 == 0.0f)) ? 0.0f : _21092) : asuint(_21045);
                float _21099 = _21052 * _21024;
                uint _21106 = _21091 ? 0u : 4294967295u;
                float _21107 = asfloat(_21091 ? asuint(((_21052 == 0.0f) || (_21024 == 0.0f)) ? 0.0f : _21099) : _20938);
                bool _21109 = _21107 > asfloat(_21098);
                bool _21111 = _21091 && _21109;
                uint _21120 = _21111 ? ((_21091 && (_21109 && (_21107 > _21047))) ? (_21111 ? ((_21091 && (_21109 && (_21107 > _21048))) ? 3u : 2u) : _21106) : 1u) : _21106;
                uint _21121 = 1u & _21120;
                uint _21122 = _21120 >> 1u;
                uint _21123 = _21121 + ((_21036 ^ 7u) & ((_21032 <= (_21070 ? (_21068 - _21032) : _21068)) ? (1u + _21073) : _21073));
                uint _21124 = _21122 + (7u & _21029);
                uint _21125 = _21123 >> 3u;
                bool _21129 = int(7u) < int(_21124);
                uint _21135 = _21129 ? (_21124 + (_21129 ? ((_21129 ? uint(int(_21124) >> int(31u)) : _21123) >> 29u) : _21123)) : _21123;
                uint _21137 = _21129 ? (4294967288u & _21135) : _21098;
                uint _21141 = _21129 ? (_21124 - _21137) : _21124;
                uint _21161;
                uint _21162;
                if (_21129)
                {
                    _21161 = _21141;
                    _21162 = _21129 ? uint(int(_21135) >> int(3u)) : _21125;
                }
                else
                {
                    bool _21142 = int(0u) > int(_21141);
                    uint _21144 = _21142 ? (1u + _21141) : _21141;
                    uint _21150 = _21142 ? (_21144 + (_21142 ? ((_21142 ? uint(int(_21144) >> int(31u)) : _21135) >> 29u) : _21135)) : _21135;
                    _21161 = _21142 ? (7u + (_21142 ? (_21144 - (_21142 ? (4294967288u & _21150) : _21137)) : _21141)) : _21141;
                    _21162 = _21142 ? (4294967295u + (_21142 ? uint(int(_21150) >> int(3u)) : _21135)) : 0u;
                }
                uint _21175 = ((7u < _21123) ? _21125 : 0u) + uint(int(_21078 + (uint(int(_21078) >> int(31u)) >> 29u)) >> int(3u));
                uint _21176 = _21162 + uint(int(_21083 + (uint(int(_21083) >> int(31u)) >> 29u)) >> int(3u));
                uint _21180 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 320u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_21175, _21176), 0u)).x);
                uint _21290;
                uint _21291;
                if (4294967295u != _21180)
                {
                    float _21194 = 1.0f / 255.0f;
                    float _21195 = float(_21180);
                    float _21196 = _21195 * _21194;
                    uint _24225;
                    uint _24226;
                    if (255u < _21180)
                    {
                        uint4 _21218 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_126 >> 2u) * 4 + 0))), 5u));
                        uint _21219 = _21218.x;
                        uint _21220 = 4294967040u + _21180;
                        float _21225 = 1.0f / float(_21219);
                        float _21226 = 4294966784.0f * _21225;
                        uint _21230 = WaveReadLaneFirst(uint((_21225 == 0.0f) ? 0.0f : _21226));
                        uint _21242 = uint((uint64_t(_21220) * uint64_t(_21230 + uint((uint64_t(_21230) * uint64_t((-_21219) * _21230)) >> 32ull))) >> 32ull);
                        uint _21245 = _21220 - (_21242 * _21219);
                        bool _21246 = _21219 <= _21245;
                        uint _21248 = _21246 ? (1u + _21242) : _21242;
                        uint _21252 = (_21219 <= (_21246 ? (_21245 - _21219) : _21245)) ? (1u + _21248) : _21248;
                        uint _21274 = asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 224u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2((((_21036 ^ 4u) + 4u) * (_21220 - (_21252 * _21219))) + (7u & _21123), (_21252 << 3u) + _21161), 0u)).x);
                        float _21279 = float((_21274 >> 2u) & 255u);
                        float _21280 = 0.01587301678955554962158203125f * _21279;
                        float _21282 = (_21279 == 0.0f) ? 0.0f : _21280;
                        float _21286 = _21282 * _21282;
                        _24225 = asuint(float((_21274 & 3u) & 255u));
                        _24226 = asuint((_21282 == 0.0f) ? 0.0f : _21286);
                    }
                    else
                    {
                        _24225 = asuint(float(asuint(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 352u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_21175, _21176), 0u)).x)));
                        _24226 = asuint(((_21195 == 0.0f) || (_21194 == 0.0f)) ? 0.0f : _21196);
                    }
                    _21290 = _24225;
                    _21291 = _24226;
                }
                else
                {
                    _21290 = 0u;
                    _21291 = _15428;
                }
                bool _21294 = 7u != _412;
                uint _21297 = _21294 ? 4294967295u : 0u;
                float _21300 = 0.5f + float(int(uint(int(_21005)) + _21121));
                float _21301 = 0.5f + float(int(uint(int(_21019)) + _21122));
                float _21302 = _15734 * _21300;
                float _21305 = (_15824 || (_21300 == 0.0f)) ? 0.0f : _21302;
                float _21306 = _15738 * _21301;
                float _21309 = (_15841 || (_21301 == 0.0f)) ? 0.0f : _21306;
                float _21310 = mad(_21305, 2.0f, -1.0f);
                bool _21314 = abs(_21310) < 1.0f;
                bool _21316 = abs(mad(_21309, 2.0f, -1.0f)) < 1.0f;
                uint _21549;
                uint _21550;
                uint _21551;
                uint _21552;
                uint _21553;
                if (_21314 ? (!_21316) : true)
                {
                    _21549 = _21297;
                    _21550 = _18054;
                    _21551 = 1065353216u;
                    _21552 = 0u;
                    _21553 = _15428;
                }
                else
                {
                    float _21331 = _18791 + _18791;
                    float _21332 = _18053 + _18053;
                    float _21333 = _15712 + _15712;
                    float _21334 = 1.0f / _15730;
                    float _21336 = (-0.0f) - _21331;
                    float _21337 = mad(_21336, _15738, 1.0f);
                    float _21338 = mad(_21332, _15734, -1.0f);
                    float _21339 = abs(_21028);
                    float _21340 = _21339 * _21333;
                    float _21344 = ((_21339 == 0.0f) || (_21333 == 0.0f)) ? 0.0f : _21340;
                    float _21345 = asfloat(_21290);
                    float _21347 = _21344 * _21334;
                    float _21351 = ((_21344 == 0.0f) || (_21334 == 0.0f)) ? 0.0f : _21347;
                    uint _21362 = min(asuint(asfloat(_54.Load<uint>((_344 >> 2u) * 4 + 0))), 999999u);
                    uint _21415 = asuint(asfloat(_54.Load<uint>((min((((_119 + 5824u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                    uint4 _21419 = asuint(table_cbv(_21415, 0u));
                    uint4 _21425 = asuint(table_cbv(_21415, 1u));
                    uint4 _21431 = asuint(table_cbv(_21415, 2u));
                    uint4 _21437 = asuint(table_cbv(_21415, 3u));
                    float _21441 = 1.0f - mad(_15738, _21301, _21309);
                    float _21452 = mad(asfloat(_21419.x), _21310, mad(asfloat(_21419.y), _21441, asfloat(_21419.z)));
                    float _21454 = mad(asfloat(_21425.x), _21310, mad(asfloat(_21425.y), _21441, asfloat(_21425.z)));
                    float _21456 = mad(asfloat(_21431.x), _21310, mad(asfloat(_21431.y), _21441, asfloat(_21431.z)));
                    float _21457 = abs(heap_tex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 256u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).SampleLevel(_75, float2(_21305, _21309), 0.0f).x);
                    float _21458 = _21452 * _21457;
                    bool _21460 = _21457 == 0.0f;
                    float _21463 = _21454 * _21457;
                    float _21467 = _21456 * _21457;
                    float _21471 = (-0.0f) - (((_21452 == 0.0f) || _21460) ? 0.0f : _21458);
                    float _21473 = (-0.0f) - (((_21454 == 0.0f) || _21460) ? 0.0f : _21463);
                    float _21475 = (-0.0f) - (((_21456 == 0.0f) || _21460) ? 0.0f : _21467);
                    float _21478 = asfloat(_21437.x) + mad(mad(asfloat(heap_srv_raw(_21362).Load<uint>(shifted(_21362, (_453 >> 2u) * 4 + 0))), _21338, mad(_21337, asfloat(heap_srv_raw(_21362).Load<uint>(shifted(_21362, (_459 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_21362).Load<uint>(shifted(_21362, (_465 >> 2u) * 4 + 0))))), _21339, _21471);
                    float _21480 = asfloat(_21437.y) + mad(mad(asfloat(heap_srv_raw(_21362).Load<uint>(shifted(_21362, (_471 >> 2u) * 4 + 0))), _21338, mad(_21337, asfloat(heap_srv_raw(_21362).Load<uint>(shifted(_21362, (_477 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_21362).Load<uint>(shifted(_21362, (_483 >> 2u) * 4 + 0))))), _21339, _21473);
                    float _21482 = asfloat(_21437.z) + mad(mad(asfloat(heap_srv_raw(_21362).Load<uint>(shifted(_21362, (_495 >> 2u) * 4 + 0))), _21338, mad(_21337, asfloat(heap_srv_raw(_21362).Load<uint>(shifted(_21362, (_501 >> 2u) * 4 + 0))), asfloat(heap_srv_raw(_21362).Load<uint>(shifted(_21362, (_507 >> 2u) * 4 + 0))))), _21339, _21475);
                    float _21483 = _21480 * _15814;
                    bool _21484 = _21480 == 0.0f;
                    float _21489 = _21480 * _21480;
                    float _21491 = mad(_21482, _15838, mad(_21478, _15811, (_21484 || (_15814 == 0.0f)) ? 0.0f : _21483));
                    float _21497 = (-0.0f) - _21491;
                    float _21499 = asfloat((_21314 && (_21316 && (0.0f > _21028))) ? 1086324736u : 1108344832u);
                    float _21500 = _21351 * _21499;
                    float _21504 = ((_21351 == 0.0f) || (_21499 == 0.0f)) ? 0.0f : _21500;
                    bool _21507 = sqrt(mad(_21497, _21491, mad(_21482, _21482, mad(_21478, _21478, _21484 ? 0.0f : _21489)))) < _21504;
                    uint _21510 = uint(_21314 && (_21316 && _21507));
                    uint _21514 = (_21314 && (_21316 && ((0.0f == _21345) && _21507))) ? 0u : _21510;
                    bool _21515 = 0u == _21514;
                    bool _21517 = _21314 && (_21316 && _21515);
                    bool _21521 = _21294 ? false : (!_21515);
                    float _21522 = 1.0f + _21345;
                    uint _21524 = _21521 ? asuint(_21522) : _21297;
                    float _21526 = asfloat(_21291);
                    float _21527 = asfloat(_15428) - _21526;
                    uint _21532 = 1077936128u | _21524;
                    uint _21538 = _21521 ? asuint(((_21532 & 2147483647u) == 0u) ? asfloat(_21532) : min(3.0f, asfloat(_21524))) : (_21517 ? 1065353216u : _21290);
                    float _21540 = 1.0f / asfloat(_21538);
                    _21549 = _21521 ? 0u : _21297;
                    _21550 = asuint(_21504);
                    _21551 = _21538;
                    _21552 = _21514;
                    _21553 = _21521 ? asuint(mad(asfloat(_21521 ? asuint(_21540) : _21297), asfloat(_21521 ? asuint(_21527) : _21510), _21526)) : (_21517 ? _15428 : _21291);
                }
                _21558 = _21550;
                _21559 = _21551;
                _21560 = ((0u == _21552) && (4294967295u == _21549)) ? 4294967295u : 0u;
                _21561 = _21553;
            }
            bool _21562 = 4294967295u == _21560;
            float _21566 = abs(_21028);
            float _21567 = 1.0f / _21566;
            uint _21668;
            uint _21669;
            if (0u != (_21562 ? ((_21562 && (0.0199999995529651641845703125f <= abs(asfloat(_21562 ? asuint(mad(_16414, asfloat(_21562 ? asuint(_21567) : asuint(_15838)), 1.0f)) : _21558)))) ? uint(_21562) : 0u) : 0u))
            {
                float _21583 = 1.0f / abs(asfloat(_15645));
                float _21584 = asfloat(_15631);
                float _21585 = 0.25f * _21584;
                bool _21586 = _21584 == 0.0f;
                float _21588 = 1.0f / _16413;
                float _21589 = asfloat(_15428);
                float _21593 = 1.0f / abs(asfloat(_15646));
                float _21594 = (-0.0f) - _21566;
                float _21596 = asfloat(_15644);
                float _21600 = 1.0f / abs(asfloat(_15647));
                bool _21603 = 0.02500000037252902984619140625f > abs(mad(_21594, _21583, 1.0f));
                float _21604 = asfloat(_15643);
                bool _21609 = 0.02500000037252902984619140625f > abs(mad(_21594, _21588, 1.0f));
                bool _21613 = 0.02500000037252902984619140625f > abs(mad(_21594, _21593, 1.0f));
                bool _21615 = 0.02500000037252902984619140625f > abs(mad(_21594, _21600, 1.0f));
                uint _24223;
                uint _24224;
                if (_21603 ? false : (_21609 ? false : (_21613 ? false : (!_21615))))
                {
                    _24223 = 0u;
                    _24224 = asuint(mad(0.25f, _21604, mad(0.25f, _21596, mad(0.25f, _21589, _21586 ? 0.0f : _21585))));
                }
                else
                {
                    float _21623 = asfloat(_21609 ? 1065353216u : 0u);
                    float _21624 = asfloat(_21603 ? 1065353216u : 0u);
                    float _21625 = _21623 + _21624;
                    float _21626 = asfloat(_21613 ? 1065353216u : 0u);
                    float _21627 = asfloat(_21615 ? 1065353216u : 0u);
                    float _21628 = _21626 + _21627;
                    float _21629 = _21625 + _21628;
                    float _21630 = 1.0f / _21629;
                    float _21631 = _21630 * _21624;
                    bool _21632 = _21630 == 0.0f;
                    float _21635 = (_21632 || (_21624 == 0.0f)) ? 0.0f : _21631;
                    float _21636 = _21630 * _21623;
                    float _21639 = (_21632 || (_21623 == 0.0f)) ? 0.0f : _21636;
                    float _21640 = _21630 * _21627;
                    float _21643 = (_21632 || (_21627 == 0.0f)) ? 0.0f : _21640;
                    float _21644 = _21630 * _21626;
                    float _21647 = (_21632 || (_21626 == 0.0f)) ? 0.0f : _21644;
                    float _21648 = asfloat(_15633);
                    float _21649 = _21648 * _21635;
                    bool _21651 = _21635 == 0.0f;
                    float _21654 = _21584 * _21635;
                    _24223 = uint(mad(asfloat(_15637), _21647, mad(asfloat(_15642), _21643, mad(asfloat(_15622), _21639, ((_21648 == 0.0f) || _21651) ? 0.0f : _21649))));
                    _24224 = asuint(mad(_21604, _21647, mad(_21596, _21643, mad(_21589, _21639, (_21586 || _21651) ? 0.0f : _21654))));
                }
                _21668 = _24223;
                _21669 = _24224;
            }
            else
            {
                _21668 = uint(asfloat(_21559));
                _21669 = _21561;
            }
            float _21673 = asfloat((6.103515625e-05f <= asfloat(_21669)) ? _21669 : 0u);
            float _21675 = _20989 + _21673;
            _22179 = _21668;
            _22180 = uint(mad(_18787, 255.0f, 0.5f));
            _22181 = uint(mad(_18018, 255.0f, 0.5f));
            _22182 = _16518;
            _22183 = uint(mad(_16544, 255.0f, 0.5f));
            _22184 = _17257;
            _22185 = uint(mad(_17282, 255.0f, 0.5f));
            _22186 = asuint(mad(_21673, _21673, mad(_20988, _20988, mad(_20253, _20253, mad(_19490, _19490, mad(_18787, _18787, mad(_18018, _18018, mad(_17282, _17282, (_16544 == 0.0f) ? 0.0f : _16547))))))));
            _22187 = uint(mad(_21673, 255.0f, 0.5f));
            _22188 = asuint(_21675);
            _22189 = uint(mad(_20988, 255.0f, 0.5f));
            _22190 = _17994;
            _22191 = _18732;
            _22192 = _19469;
            _22193 = uint(mad(_19490, 255.0f, 0.5f));
            _22194 = _20202;
            _22195 = _20936;
            _22196 = uint(mad(_20253, 255.0f, 0.5f));
        }
        uint _22198 = (_22183 < _22185) ? _22183 : _22185;
        uint _22200 = (_22198 < _22181) ? _22198 : _22181;
        uint _22202 = (_22180 < _22193) ? _22180 : _22193;
        uint _22204 = (_22202 < _22196) ? _22202 : _22196;
        uint _22206 = (_22183 > _22185) ? _22183 : _22185;
        uint _22208 = (_22206 > _22181) ? _22206 : _22181;
        uint _22210 = (_22180 > _22193) ? _22180 : _22193;
        uint _22212 = (_22210 > _22196) ? _22210 : _22196;
        uint _22213 = _237 << 2u;
        uint _22215 = (_22182 > _22184) ? _22182 : _22184;
        uint _22217 = (_22215 > _22190) ? _22215 : _22190;
        uint _22219 = (_22200 < _22204) ? _22200 : _22204;
        uint _22221 = (_22219 < _22189) ? _22219 : _22189;
        uint _22223 = (_22191 > _22192) ? _22191 : _22192;
        uint _22225 = (_22223 > _22194) ? _22223 : _22194;
        uint _22227 = (_22208 > _22212) ? _22208 : _22212;
        uint _22229 = (_22227 > _22189) ? _22227 : _22189;
        uint _22231 = (_22182 < _22184) ? _22182 : _22184;
        uint _22233 = (_22231 < _22190) ? _22231 : _22190;
        uint _22235 = (_22191 < _22192) ? _22191 : _22192;
        uint _22237 = (_22235 < _22194) ? _22235 : _22194;
        uint _22238 = 2048u + _22213;
        uint _22240 = 2080u + _22213;
        uint _22243 = (_22217 > _22225) ? _22217 : _22225;
        uint _22245 = (_22243 > _22195) ? _22243 : _22195;
        float _22246 = asfloat(_22186);
        float _22247 = 8388608.0f * _22246;
        uint _22254 = (_22233 < _22237) ? _22233 : _22237;
        uint _22256 = (_22254 < _22195) ? _22254 : _22195;
        float _22257 = asfloat(_22188);
        float _22258 = 8388608.0f * _22257;
        uint _22263 = _22240 >> 2u;
        _92[_22263] = 4294967295u;
        uint _22266 = (_22240 + 16u) >> 2u;
        _92[_22266] = 0u;
        uint _22268 = _22238 >> 2u;
        _92[_22268] = 0u;
        uint _22271 = (_22238 + 16u) >> 2u;
        _92[_22271] = 0u;
        uint _22273;
        InterlockedMin(_92[_22263], (_22221 < _22187) ? _22221 : _22187, _22273);
        uint _22277 = (_22213 + 2096u) >> 2u;
        uint _22279;
        InterlockedMax(_92[_22277], (_22229 > _22187) ? _22229 : _22187, _22279);
        uint _22285 = _92[_22263];
        uint _22286 = _92[_22266];
        _92[_22263] = 4294967295u;
        _92[_22266] = 0u;
        uint _22287;
        InterlockedAdd(_92[_22268], uint((_22246 == 0.0f) ? 0.0f : _22247), _22287);
        uint _22292;
        InterlockedAdd(_92[(_22213 + 2064u) >> 2u], uint((_22257 == 0.0f) ? 0.0f : _22258), _22292);
        uint _22293;
        InterlockedMin(_92[_22263], (_22256 < _22179) ? _22256 : _22179, _22293);
        uint _22294;
        InterlockedMax(_92[_22277], (_22245 > _22179) ? _22245 : _22179, _22294);
        uint _22295 = _92[_22268];
        uint _22297 = _92[_22263];
        uint _22298 = _92[_22266];
        float _22299 = 1.0f / _15515;
        float _22308 = _15524 * _22299;
        bool _22317 = _22285 == _22286;
        bool _22319 = _22297 == _22298;
        float _22320 = float(_92[_22271]);
        float _22322 = WaveActiveMin(asfloat((((-1000.0f) < _15517) || ((-1000.0f) > _15517)) ? asuint(((_15524 == 0.0f) || (_22299 == 0.0f)) ? 0.0f : _22308) : 1176256512u));
        uint4 _22328 = WaveActiveBallot(_22285 != _22286);
        bool _22333 = uint(countbits(_22328.x) != 0u) != 0u;
        uint _22334 = ((10000.0f < _22322) || (10000.0f > _22322)) ? asuint(_22322) : 0u;
        float _22350 = 1.0f / float((1u > _22297) ? 1u : _22297);
        float _22351 = asfloat(_15581 ? asuint((((1094713344u | _22334) & 2147483647u) == 0u) ? asfloat(1094713344u & _22334) : max(12.0f, asfloat(_22334))) : _22334);
        float _22352 = _22350 * _22351;
        uint _22358 = _22317 ? 0u : asuint(((_22350 == 0.0f) || (_22351 == 0.0f)) ? 0.0f : _22352);
        float _22359 = asfloat(_22358);
        float _22360 = min(_22359, 0.0f);
        uint _22369 = uint(((_22358 & 2147483647u) > 2139095040u) ? min(_22360, 64.0f) : max(_22360, min(max(_22359, 0.0f), 64.0f)));
        heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 512u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u))[uint2(_287, _286)] = asfloat(_22369).xxxx;
        uint4 _22390 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_126 >> 2u) * 4 + 0))), 5u));
        uint _22391 = _22390.y;
        uint tile_entry = 0u;
        if (0u == _382)
        {
            uint _22397 = min((((_118 + 384u) >> 5u) << 2u), 2147483584u);
            float _22398 = 1.86264514923095703125e-09f * _22320;
            float _22401 = (_22320 == 0.0f) ? 0.0f : _22398;
            float _22402 = _22401 * _22401;
            float _22405 = (-0.0f) - ((_22401 == 0.0f) ? 0.0f : _22402);
            uint _22420;
            if (_22319)
            {
                _22420 = asuint(heap_rwbuf_float(min(asuint(asfloat(_54.Load<uint>((_22397 >> 2u) * 4 + 0))), 999999u))[min(3u, 134217727u)].xxxx.x);
            }
            else
            {
                _22420 = 0u;
            }
            bool _22423 = 1u == (1u & (_304 >> 4u));
            uint _22431;
            uint _22432;
            uint _22433;
            uint _22434;
            if (_22333)
            {
                _22431 = _22369 << 24u;
                _22432 = (_274 << 16u) | _275;
                _22433 = 16760832u & (_286 << 14u);
                _22434 = 16383u & _287;
            }
            else
            {
                _22431 = 0u;
                _22432 = 0u;
                _22433 = 0u;
                _22434 = 0u;
            }
            bool _22436 = mad(1.86264514923095703125e-09f, float(_22295), _22405) > asfloat(_22420);
            bool _22437 = !_22436;
            uint _22585;
            if (_22317 ? (_22319 || _22437) : _22437)
            {
                _22585 = 4294967295u;
            }
            else
            {
                bool _22448 = _22317 ? (_22319 ? false : _22436) : _22436;
                uint4 _22449 = WaveActiveBallot(_22448);
                uint _22450 = _22449.x;
                bool _22453 = !(firstbitlow(_22450) == countbits((WaveGetLaneIndex() >= 32u) ? 4294967295u : ((1u << (WaveGetLaneIndex() & 31u)) - 1u)));
                uint _22469;
                if (_22317 ? (_22319 || _22453) : _22453)
                {
                    _22469 = 0u;
                }
                else
                {
                    uint _24222;
                    if (_22317 && _22319)
                    {
                        _24222 = 0u;
                    }
                    else
                    {
                        uint _22468;
                        heap_uav_raw(min(asuint(asfloat(_54.Load<uint>((_22397 >> 2u) * 4 + 0))), 999999u)).InterlockedAdd(shifted(min(asuint(asfloat(_54.Load<uint>((_22397 >> 2u) * 4 + 0))), 999999u), (min(0u, 2147483584u) >> 2u) * 4 + 0), countbits(_22450), _22468);
                        _24222 = _22468;
                    }
                    _22469 = _24222;
                }
                uint4 _22470 = _22449; // larp#3958: reuse pre-branch ballot
                uint _22471 = _22470.x;
                uint _22473 = WaveReadLaneAt(_22469, firstbitlow(_22471));
                uint _22482 = _22473 + countbits(_22471 & ((WaveGetLaneIndex() >= 32u) ? 4294967295u : ((1u << (WaveGetLaneIndex() & 31u)) - 1u)));
                bool _22483 = _22391 > _22482;
                bool _22484 = !_22483;
                uint _24220;
                if (_22317 ? (_22319 || _22484) : _22484)
                {
                    _24220 = 4294967295u;
                }
                else
                {
                    bool _22487 = _22317 && _22319;
                    if (!_22487)
                    {
                        uint _22498;
                        heap_uav_raw(min(asuint(asfloat(_54.Load<uint>((_22397 >> 2u) * 4 + 0))), 999999u)).InterlockedMax(shifted(min(asuint(asfloat(_54.Load<uint>((_22397 >> 2u) * 4 + 0))), 999999u), (min(4u, 2147483584u) >> 2u) * 4 + 0), _22482, _22498);
                    }
                    bool _22500 = _22333 ? (!_22423) : true;
                    if (!(_15594 ? (_22317 ? (_22319 || _22500) : _22500) : true))
                    {
                        bool _22513 = _22333 && (_22423 && (_22436 && _22483));
                        bool _22516 = _15594 && (_22317 ? (_22319 ? false : _22513) : _22513);
                        uint4 _22517 = WaveActiveBallot(_22516);
                        uint _22518 = _22517.x;
                        bool _22521 = !(firstbitlow(_22518) == countbits((WaveGetLaneIndex() >= 32u) ? 4294967295u : ((1u << (WaveGetLaneIndex() & 31u)) - 1u)));
                        uint _22535;
                        if (_22317 ? (_22319 || _22521) : _22521)
                        {
                            _22535 = 0u;
                        }
                        else
                        {
                            uint _24221;
                            if (_22487)
                            {
                                _24221 = 0u;
                            }
                            else
                            {
                                uint _22534;
                                heap_uav_raw(min(asuint(asfloat(_54.Load<uint>((_22397 >> 2u) * 4 + 0))), 999999u)).InterlockedAdd(shifted(min(asuint(asfloat(_54.Load<uint>((_22397 >> 2u) * 4 + 0))), 999999u), (_453 >> 2u) * 4 + 0), countbits(_22518), _22534);
                                _24221 = _22534;
                            }
                            _22535 = _24221;
                        }
                        uint4 _22536 = _22517; // larp#3958: reuse pre-branch ballot
                        if (!_22487)
                        {
                            uint _22547 = min(asuint(asfloat(_54.Load<uint>((min((((_118 + 416u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
                            uint _22553 = min(asuint(asfloat(_54.Load<uint>((_260 >> 2u) * 4 + 0))), 999999u);
                            uint _22571 = min(((WaveReadLaneFirst(_22535) + countbits(_22536.x & ((WaveGetLaneIndex() >= 32u) ? 4294967295u : ((1u << (WaveGetLaneIndex() & 31u)) - 1u)))) * 12u), 2147483584u) >> 2u;
                            heap_uav_raw(_22547).Store<uint>(shifted(_22547, _22571 * 4 + 0), (_22433 | _22434) | _22431);
                            heap_uav_raw(_22547).Store<uint>(shifted(_22547, (_22571 + 1u) * 4 + 0), _22432);
                            heap_uav_raw(_22547).Store<uint>(shifted(_22547, (_22571 + 2u) * 4 + 0), 0u);
                            heap_rwtex2d_float(_22553)[uint2(_287, _286)] = asfloat(1u | asuint(heap_rwtex2d_float(_22553)[uint2(_287, _286)].xxxx.x)).x;
                        }
                    }
                    _24220 = _22482;
                }
                _22585 = _24220;
            }
            bool _22611 = 4294967295u != _22585;
            uint _22612 = 256u + _22585;
            uint _22614 = _22611 ? _22612 : _22183;
            heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 640u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u))[uint2(_287, _286)] = asfloat(_22614).xxxx;
            heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 544u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u))[uint2(_287, _286)] = asfloat(_22611 ? _22612 : _22182).xxxx;
            tile_entry = _22614;
            heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((min((((_118 + 480u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u))[uint2(_287, _286)] = asfloat(_239).xxxx;
        }
        uint _22644 = min((((_118 + 576u) >> 5u) << 2u), 2147483584u);
        uint _22649 = min((((_118 + 608u) >> 5u) << 2u), 2147483584u);
        uint atlas_entry = shadow_rays_tile_entry(tile_entry, _237 << 3u);
        uint _22994;
        uint _22654 = 0u;
        uint _22656 = 0u;
        uint _22659;
        bool _22663;
        bool _22667;
        uint _22692;
        bool _22694;
        for (;;)
        {
            bool _22658 = _22656 == 2u;
            _22659 = 4294967040u + atlas_entry;
            bool _22660 = _22656 == 3u;
            bool _22662 = _22656 == 4u;
            _22663 = 255u < atlas_entry;
            bool _22666 = _22656 == 5u;
            _22667 = _22391 > _22659;
            bool _22670 = _22656 == 6u;
            bool _22673 = _22656 == 7u;
            float _22678 = float(_22673 ? _22187 : (_22670 ? _22189 : (_22666 ? _22196 : (_22662 ? _22193 : (_22660 ? _22180 : (_22658 ? _22181 : _22183))))));
            float _22680 = 0.0039215688593685626983642578125f * _22678;
            float _22685 = 0.5f + float(_22673 ? _22179 : (_22670 ? _22195 : (_22666 ? _22194 : (_22662 ? _22192 : (_22660 ? _22191 : (_22658 ? _22190 : _22182))))));
            uint _22686 = uint(_22685);
            _22692 = (uint(mad(63.0f, sqrt((_22678 == 0.0f) ? 0.0f : _22680), 0.5f)) << 2u) | ((3u < _22686) ? 3u : _22686);
            _22694 = _22663 ? (!_22667) : true;
            if (!_22694)
            {
                uint4 _22707 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_126 >> 2u) * 4 + 0))), 5u));
                uint _22708 = _22707.x;
                float _22714 = 1.0f / float(_22708);
                float _22715 = 4294966784.0f * _22714;
                uint _22719 = WaveReadLaneFirst(uint((_22714 == 0.0f) ? 0.0f : _22715));
                uint _22731 = uint((uint64_t(_22659) * uint64_t(_22719 + uint((uint64_t(_22719) * uint64_t((-_22708) * _22719)) >> 32ull))) >> 32ull);
                uint _22734 = _22659 - (_22731 * _22708);
                bool _22737 = _22663 && (_22667 && (_22708 <= _22734));
                uint _22738 = _22737 ? (1u + _22731) : _22731;
                uint _22745 = (_22663 && (_22667 && (_22708 <= (_22737 ? (_22734 - _22708) : _22734)))) ? (1u + _22738) : _22738;
                uint _22749 = (_22745 << 3u) + ((_22656 >> 2u) + _429);
                uint _22751 = (((4u & (~(_141 << 2u))) + 4u) * (_22659 - (_22745 * _22708))) + _423;
                float _22752 = asfloat(_22692);
                heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((_22644 >> 2u) * 4 + 0))), 999999u))[uint2(_22751, _22749)] = _22752.xxxx;
                heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((_22649 >> 2u) * 4 + 0))), 999999u))[uint2(_22751, _22749)] = _22752.xxxx;
            }
            uint _22773 = _22656 + 1u;
            bool _22774 = _22773 == 2u;
            bool _22775 = _22773 == 3u;
            bool _22777 = _22773 == 4u;
            bool _22780 = _22773 == 5u;
            bool _22783 = _22773 == 6u;
            bool _22786 = _22773 == 7u;
            float _22791 = float(_22786 ? _22187 : (_22783 ? _22189 : (_22780 ? _22196 : (_22777 ? _22193 : (_22775 ? _22180 : (_22774 ? _22181 : _22185))))));
            float _22793 = 0.0039215688593685626983642578125f * _22791;
            float _22798 = 0.5f + float(_22786 ? _22179 : (_22783 ? _22195 : (_22780 ? _22194 : (_22777 ? _22192 : (_22775 ? _22191 : (_22774 ? _22190 : _22184))))));
            uint _22799 = uint(_22798);
            if (!_22694)
            {
                uint4 _22818 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_126 >> 2u) * 4 + 0))), 5u));
                uint _22819 = _22818.x;
                float _22825 = 1.0f / float(_22819);
                float _22826 = 4294966784.0f * _22825;
                uint _22830 = WaveReadLaneFirst(uint((_22825 == 0.0f) ? 0.0f : _22826));
                uint _22842 = uint((uint64_t(_22659) * uint64_t(_22830 + uint((uint64_t(_22830) * uint64_t((-_22819) * _22830)) >> 32ull))) >> 32ull);
                uint _22845 = _22659 - (_22842 * _22819);
                bool _22848 = _22663 && (_22667 && (_22819 <= _22845));
                uint _22849 = _22848 ? (1u + _22842) : _22842;
                uint _22856 = (_22663 && (_22667 && (_22819 <= (_22848 ? (_22845 - _22819) : _22845)))) ? (1u + _22849) : _22849;
                uint _22860 = (_22856 << 3u) + ((_22656 >> 2u) + _429);
                uint _22863 = ((((4u & (~(_141 << 2u))) + 4u) * (_22659 - (_22856 * _22819))) + _423) + 1u;
                float _22864 = asfloat((uint(mad(63.0f, sqrt((_22791 == 0.0f) ? 0.0f : _22793), 0.5f)) << 2u) | ((3u < _22799) ? 3u : _22799));
                heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((_22644 >> 2u) * 4 + 0))), 999999u))[uint2(_22863, _22860)] = _22864.xxxx;
                heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((_22649 >> 2u) * 4 + 0))), 999999u))[uint2(_22863, _22860)] = _22864.xxxx;
            }
            uint _22885 = _22773 + 1u;
            bool _22886 = _22885 == 3u;
            bool _22887 = _22885 == 4u;
            bool _22889 = _22885 == 5u;
            bool _22892 = _22885 == 6u;
            bool _22895 = _22885 == 7u;
            float _22901 = float(_22895 ? _22187 : (_22892 ? _22189 : (_22889 ? _22196 : (_22887 ? _22193 : (_22886 ? _22180 : _22181)))));
            float _22903 = 0.0039215688593685626983642578125f * _22901;
            float _22906 = 0.5f + float(_22895 ? _22179 : (_22892 ? _22195 : (_22889 ? _22194 : (_22887 ? _22192 : (_22886 ? _22191 : _22190)))));
            uint _22908 = uint(_22906);
            if (!_22694)
            {
                uint4 _22927 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_126 >> 2u) * 4 + 0))), 5u));
                uint _22928 = _22927.x;
                float _22934 = 1.0f / float(_22928);
                float _22935 = 4294966784.0f * _22934;
                uint _22939 = WaveReadLaneFirst(uint((_22934 == 0.0f) ? 0.0f : _22935));
                uint _22951 = uint((uint64_t(_22659) * uint64_t(_22939 + uint((uint64_t(_22939) * uint64_t((-_22928) * _22939)) >> 32ull))) >> 32ull);
                uint _22954 = _22659 - (_22951 * _22928);
                bool _22957 = _22663 && (_22667 && (_22928 <= _22954));
                uint _22958 = _22957 ? (1u + _22951) : _22951;
                uint _22965 = (_22663 && (_22667 && (_22928 <= (_22957 ? (_22954 - _22928) : _22954)))) ? (1u + _22958) : _22958;
                uint _22969 = (_22965 << 3u) + ((_22656 >> 2u) + _429);
                uint _22972 = ((((4u & (~(_141 << 2u))) + 4u) * (_22659 - (_22965 * _22928))) + _423) + 2u;
                float _22973 = asfloat((uint(mad(63.0f, sqrt((_22901 == 0.0f) ? 0.0f : _22903), 0.5f)) << 2u) | ((3u < _22908) ? 3u : _22908));
                heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((_22644 >> 2u) * 4 + 0))), 999999u))[uint2(_22972, _22969)] = _22973.xxxx;
                heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((_22649 >> 2u) * 4 + 0))), 999999u))[uint2(_22972, _22969)] = _22973.xxxx;
            }
            _22994 = _22885 + 1u;
            bool _22995 = _22994 == 3u;
            bool _22996 = _22994 == 4u;
            bool _22998 = _22994 == 5u;
            bool _23001 = _22994 == 6u;
            bool _23004 = _22994 == 7u;
            float _23010 = float(_23004 ? _22187 : (_23001 ? _22189 : (_22998 ? _22196 : (_22996 ? _22193 : (_22995 ? _22180 : _22181)))));
            float _23012 = 0.0039215688593685626983642578125f * _23010;
            float _23015 = 0.5f + float(_23004 ? _22179 : (_23001 ? _22195 : (_22998 ? _22194 : (_22996 ? _22192 : (_22995 ? _22191 : _22190)))));
            uint _23017 = uint(_23015);
            if (!_22694)
            {
                uint4 _23036 = asuint(table_cbv(asuint(asfloat(_54.Load<uint>((_126 >> 2u) * 4 + 0))), 5u));
                uint _23037 = _23036.x;
                float _23043 = 1.0f / float(_23037);
                float _23044 = 4294966784.0f * _23043;
                uint _23048 = WaveReadLaneFirst(uint((_23043 == 0.0f) ? 0.0f : _23044));
                uint _23060 = uint((uint64_t(_22659) * uint64_t(_23048 + uint((uint64_t(_23048) * uint64_t((-_23037) * _23048)) >> 32ull))) >> 32ull);
                uint _23063 = _22659 - (_23060 * _23037);
                bool _23066 = _22663 && (_22667 && (_23037 <= _23063));
                uint _23067 = _23066 ? (1u + _23060) : _23060;
                uint _23074 = (_22663 && (_22667 && (_23037 <= (_23066 ? (_23063 - _23037) : _23063)))) ? (1u + _23067) : _23067;
                uint _23078 = (_23074 << 3u) + ((_22656 >> 2u) + _429);
                uint _23081 = ((((4u & (~(_141 << 2u))) + 4u) * (_22659 - (_23074 * _23037))) + _423) + 3u;
                float _23082 = asfloat((uint(mad(63.0f, sqrt((_23010 == 0.0f) ? 0.0f : _23012), 0.5f)) << 2u) | ((3u < _23017) ? 3u : _23017));
                heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((_22644 >> 2u) * 4 + 0))), 999999u))[uint2(_23081, _23078)] = _23082.xxxx;
                heap_rwtex2d(min(asuint(asfloat(_54.Load<uint>((_22649 >> 2u) * 4 + 0))), 999999u))[uint2(_23081, _23078)] = _23082.xxxx;
            }
            uint _22657 = _22994 + 1u;
            uint _22655 = _22654 + 1u;
            if ((_22657 == 8u) || (_22655 >= 4096u))
            {
                break;
            }
            else
            {
                _22654 = _22655;
                _22656 = _22657;
                continue;
            }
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
