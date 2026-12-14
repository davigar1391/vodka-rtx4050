// dbdbf36298727135 (TraceShadowRays_FullAdaptive): the program with its four walks of the light's structure
// replaced by host ray queries. The program traces two shadow rays: trace 1, and trace 2, in waves where
// the lanes' trace-1 results differ, which tests the light's own geometry (the owner match) against trace 1's
// hit.
//
// Starting text: the translation of the program patched, decompiled with its walks left in. The patches:
// the heap view loads at 0x1DC0 and 0xA1F4 load the fixed view from the table at s[60:61] +0x60 (as 0x12E8
// does), not through structure memory; the owner-match wave branches at 0xAE80 and 0xD9A8, inside trace 2's
// bodies, are s_nop (the translator refuses their lane mask; both lie inside the walks, replaced whole).
// Changed from it:
// - each of the four copies of a trace (for each trace, the structure in the view-heap slot of light record
//   +0x60, and the pass's fixed view when that slot is 0) is a ray query of trace_shadow_rays.hlsli: the
//   console walk's flags (ACCEPT_FIRST_HIT_AND_END_SEARCH | CULL_BACK_FACING_TRIANGLES, the same code at
//   0x1E88 / 0x49D8 / 0xA2B0 / 0xCDD8) and mask 0xD5, with the program's body as its candidate body; the
//   bodies of both traces are the same code (cdiff of [0x1E88, 0x4918) and [0xA2B0, 0xCD28): registers and
//   scheduling only), and the same as the include's;
//   - trace 1 (sites 1 and 2): origin _3261.._3263, direction (_3107, _3101, _3103), t min _3306, t max
//     _3328, owner keys _2464 / _2465, LOD scale _3109; its outputs are the hit kind, t, I, J and the hit;
//   - trace 2 (sites 3 and 4): origin _20789.._20791, direction (_20608, _20610, _20612), t min _20832,
//     t max _20853, owner keys from record +0x24 and +0x6C (s35 0x9C84) / _20039, LOD scale _20614; its
//     outputs are t and the hit; it is entered with trace 1's hit kind (v14 is not reset at its entry,
//     0xA280-0xA2B0) and its matched path rejects a candidate past v29 (_20854) when that kind is a front
//     face (0xAEA4-0xAEC8, 0xD9CC-0xD9F0): shadow_rays_trace_at;
// - after X, the reads of the structure through the committed instance and triangle pointers (instance +52,
//   triangle +48, triangle +52 / +56) are the committed getters; the reads of instance +60 (the bottom
//   level's address) went with the addresses they fed;
// - the heap copies trace ResourceDescriptorHeap[slot], the fixed copies t248 (structure view 0, .views);
// - the descriptor-heap arrays are ResourceDescriptorHeap (README "Descriptors"); the structure memory
//   (t254), the fault list (u253) and user data 8 to 11 (the fixed view's address and the memory's slot)
//   are not read, so the interface (.interface) is user data 4 (slot 0), 5 (slot 1) and 7 (group base);
// - after each X, the walk's pass count (which X counts as a hit when > 0xFFFE; trace 1's fixed copy's, v35,
//   also enters a select of the vertex words after X, _17150, as the console's register does) is the
//   candidate loop's count, which stops at the walk's cap (the include's stop);
// - code that only fed what is gone is removed.
// The code after trace 2 (the tail) is the translation's, but for one lane test (below).
// Departures from the console code: the include's (the t range, the stop counting candidates where the walk
// counts node visits, each lane's own instance
// fields, owner match and stride), a heap slot past the title's area, which is not traced, and the hit kind,
// which the host gives as the committed triangle's front face (0xFE) or back face (0xFF).
// Departure from the translation: trace 2's test of record +0x6C bit 21 holds for every lane, as the
// console's s_cselect of EXEC makes it (0x885C-0x88AC); the translation tests lane L's bit of the bit's value.
// The walk's scratch registers that reach code after X keep their root-skip values (at the walk).
// Not established: that the console's hit kind 0xFE ((denominator > 0 ? 0xFE : 0xFF) ^ the instance's
// front-CCW bit) is the host's front face, which the dead test of trace 2 rests on (the convention of the
// other replacements that give a hit kind, 6d7f and 3adb).
//
// 7ae3094cbc131d25: the content hash of the patched program the starting text is the translation of.
// Departure from the console code (issue #2806): the shadow-mask atlas byte is the layer's layout,
// round(63 sqrt(v)) << 2 | min(class, 3), where the console's is min(class, 3) << 6 | round(63 sqrt(v)), in every
// store and read of it here; the tiled lighting reads the byte as a plain visibility (byte / 255), which the
// console's layout breaks into blocks. The other replacements of the same atlas and its two translated writers
// (e6ac855a4cddb16d and eb9a057a81d18c42, crates/larp-shader/src/emit/by_hash/code.rs) take the same layout.

static uint _141;
static bool _35296;

ByteAddressBuffer table_lists : register(t252, space1);
RaytracingAccelerationStructure scene0 : register(t248, space1); // structure view 0 (.views): the pass's fixed view
ByteAddressBuffer view_strides : register(t255, space1);
cbuffer _67_69 : register(b0, space0)
{
    float4 _69_m0[2] : packoffset(c0); // user data 0 to 7
};

SamplerState _72 : register(s0, space0);
SamplerState _73 : register(s1, space0);

// The views the code takes from the view heap by index, typed as the translation's handles.
Buffer<float4> heap_Buffer_float4(uint i) { Buffer<float4> r = ResourceDescriptorHeap[i]; return r; }
ByteAddressBuffer heap_ByteAddressBuffer(uint i) { ByteAddressBuffer r = ResourceDescriptorHeap[i]; return r; }
RWBuffer<float4> heap_RWBuffer_float4(uint i) { RWBuffer<float4> r = ResourceDescriptorHeap[i]; return r; }
RWByteAddressBuffer heap_RWByteAddressBuffer(uint i) { RWByteAddressBuffer r = ResourceDescriptorHeap[i]; return r; }
RWTexture2D<float4> heap_RWTexture2D_float4(uint i) { RWTexture2D<float4> r = ResourceDescriptorHeap[i]; return r; }
Texture2D<float4> heap_Texture2D_float4(uint i) { Texture2D<float4> r = ResourceDescriptorHeap[i]; return r; }
Texture2DArray<float4> heap_Texture2DArray_float4(uint i) { Texture2DArray<float4> r = ResourceDescriptorHeap[i]; return r; }

static uint3 gl_WorkGroupID;
static uint gl_LocalInvocationIndex;
struct SPIRV_Cross_Input
{
    uint3 gl_WorkGroupID : SV_GroupID;
    uint gl_LocalInvocationIndex : SV_GroupIndex;
};

// view_shifts (t253 space1), table_cbv and spvTextureSize come with the include.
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
    uint4 _90 = asuint(_69_m0[1u]);
    uint _95 = WaveReadLaneFirst(gl_LocalInvocationIndex);
    uint _100 = (_95 & 4294967264u) + WaveGetLaneIndex();
    uint _101 = _100 % 4u;
    uint _104 = (_100 / 4u) % 8u;
    uint _106 = _90.y;
    uint _110 = _90.x;
    uint _117 = min((((_110 + 5696u) >> 5u) << 2u), 2147483584u);
    uint _124 = asuint(asfloat(table_lists.Load<uint>((_117 >> 2u) * 4 + 0)));
    bool _128 = (_124 >> 31u) != 0u;
    uint _133 = min((_128 ? 606783u : _124), 999999u);
    uint _149 = asuint(asfloat(uint3(_141, _141, heap_ByteAddressBuffer(_133).Load<uint>(((min(((_128 ? (_124 << 4u) : 0u) + 128u), 2147483584u) >> 2u) + 2u) * 4 + 0))).z);
    uint _150 = 1u & _149;
    if (!(_150 == 1u))
    {
        uint _168 = asuint(asfloat(table_lists.Load<uint>((min((((_106 + 416u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
        uint _169 = min(_168, 999999u);
        uint _180 = asuint(asfloat(view_shifts.Load<uint>((min((min(_168, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
        uint _185 = min((((_106 + 672u) >> 5u) << 2u), 2147483584u);
        uint _199 = asuint(asfloat(table_lists.Load<uint>((_117 >> 2u) * 4 + 0)));
        bool _201 = (_199 >> 31u) != 0u;
        uint _205 = min((_201 ? 606783u : _199), 999999u);
        uint _210 = min(((_201 ? (_199 << 4u) : 0u) + 192u), 2147483584u) >> 2u;
        float2 _219 = asfloat(uint2(heap_ByteAddressBuffer(_205).Load<uint>(_210 * 4 + 0), heap_ByteAddressBuffer(_205).Load<uint>((_210 + 1u) * 4 + 0)));
        uint _222 = _101 >> 1u;
        uint _230 = (_104 & 4294967294u) | (_222 & 1u);
        uint _231 = (gl_WorkGroupID.x + _90.w) * 4u;
        uint _232 = _231 + _180;
        uint _238 = heap_RWByteAddressBuffer(_169).Load<uint>((min(((_232 < _180) ? _231 : _232), 2147483584u) >> 2u) * 4 + 0);
        uint _245 = min((((_110 + 864u) >> 5u) << 2u), 2147483584u);
        uint _250 = asuint(asfloat(table_lists.Load<uint>((_245 >> 2u) * 4 + 0)));
        uint _251 = min(_250, 999999u);
        uint _260 = asuint(asfloat(view_shifts.Load<uint>((min((min(_250, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
        uint _261 = WaveReadLaneFirst(asuint(asfloat(_238)));
        uint _264 = (_261 >> 22u) & 511u;
        uint _266 = _261 & 2047u;
        uint _268 = _264 << 9u;
        uint _272 = (_261 >> 11u) & 2047u;
        uint _273 = _268 | 84u;
        uint _284 = asuint(asfloat(table_lists.Load<uint>((min((((_106 + 64u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
        uint _285 = min(_284, 999999u);
        uint _294 = asuint(asfloat(view_shifts.Load<uint>((min((min(_284, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
        uint _295 = _273 + _260;
        uint _304 = _268 + _260;
        float _311 = asfloat(heap_ByteAddressBuffer(_251).Load<uint>((min(((_304 < _260) ? _268 : _304), 2147483584u) >> 2u) * 4 + 0));
        uint _312 = _268 + 4u;
        uint _313 = _312 + _260;
        float _320 = asfloat(heap_ByteAddressBuffer(_251).Load<uint>((min(((_313 < _260) ? _312 : _313), 2147483584u) >> 2u) * 4 + 0));
        uint _321 = _268 + 8u;
        uint _322 = _321 + _260;
        float _329 = asfloat(heap_ByteAddressBuffer(_251).Load<uint>((min(((_322 < _260) ? _321 : _322), 2147483584u) >> 2u) * 4 + 0));
        uint _330 = asuint(asfloat(heap_ByteAddressBuffer(_251).Load<uint>((min(((_295 < _260) ? _273 : _295), 2147483584u) >> 2u) * 4 + 0))) & 511u;
        uint _331 = _330 << 3u;
        uint _332 = _331 + _294;
        uint _340 = asuint(asfloat(heap_ByteAddressBuffer(_285).Load<uint>((min(((_332 < _294) ? _331 : _332), 2147483584u) >> 2u) * 4 + 0)));
        uint _341 = _331 + 4u;
        uint _342 = _341 + _294;
        uint _350 = asuint(asfloat(heap_ByteAddressBuffer(_285).Load<uint>((min(((_342 < _294) ? _341 : _342), 2147483584u) >> 2u) * 4 + 0)));
        uint _360 = uint(int(_340 + (uint(int(_340) >> int(31u)) >> 29u)) >> int(3u)) + _266;
        uint _361 = uint(int(_350 + (uint(int(_350) >> int(31u)) >> 29u)) >> int(3u)) + _272;
        float4 _362 = heap_RWTexture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((_185 >> 2u) * 4 + 0))), 999999u))[uint2(_360, _361)].xxxx;
        uint _366 = WaveReadLaneFirst(asuint(_362.x));
        uint _371 = (((_104 << 1u) & 2u) | (1u & _101)) + (2147483646u & _222);
        uint _374 = WaveReadLaneFirst(uint(_219.y));
        bool _377 = (1u & (_366 >> 1u)) == 1u;
        uint _378 = _377 ? 0u : _374;
        heap_RWTexture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((_185 >> 2u) * 4 + 0))), 999999u))[uint2(_360, _361)] = 0.0f.xxxx;
        uint _395 = min((((_110 + 4384u) >> 5u) << 2u), 2147483584u);
        uint _407 = 63u & _230;
        uint _409 = _371 << 1u;
        uint _413 = _266 << 3u;
        uint _415 = (_272 << 3u) + _230;
        uint _420 = min((((_110 + 2336u) >> 5u) << 2u), 2147483584u);
        uint _430 = _413 + _409;
        float _431 = float(_415);
        uint _439 = min((((_110 + 4672u) >> 5u) << 2u), 2147483584u);
        float _448 = 0.61803400516510009765625f * float((_378 & 63u) & 255u);
        float _450 = _448 + heap_Texture2DArray_float4(min(asuint(asfloat(table_lists.Load<uint>((_395 >> 2u) * 4 + 0))), 999999u)).Load(int4(uint3(63u & _371, _407, 0u), 0u)).x;
        float _451 = frac(_450);
        float _454 = (_451 >= 1.0f) ? 0.999999940395355224609375f : _451;
        float _456 = _454 + _454;
        uint _457 = uint(_456);
        uint _458 = _430 + _457;
        float4 _459 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((_439 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_458, _415), 0u));
        uint _468 = min((((_110 + 4000u) >> 5u) << 2u), 2147483584u);
        uint _481 = min((((_110 + 3968u) >> 5u) << 2u), 2147483584u);
        uint _497 = min((((_110 + 768u) >> 5u) << 2u), 2147483584u);
        uint _502 = asuint(asfloat(table_lists.Load<uint>((_497 >> 2u) * 4 + 0)));
        uint _503 = min(_502, 999999u);
        uint _512 = asuint(asfloat(view_shifts.Load<uint>((min((min(_502, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
        uint _517 = min((((_110 + 1728u) >> 5u) << 2u), 2147483584u);
        uint _530 = min((((_110 + 3008u) >> 5u) << 2u), 2147483584u);
        uint _543 = min((((_110 + 5056u) >> 5u) << 2u), 2147483584u);
        float _552 = float(_458);
        float _553 = 0.5f + _552;
        float4 _555 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((_468 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_458, _415), 0u));
        float _557 = _555.x;
        uint _558 = asuint(_557);
        float4 _565 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((_543 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_458, _415), 0u));
        float _567 = _565.x;
        uint _568 = asuint(_567);
        float _569 = _565.y;
        uint _570 = asuint(_569);
        float _571 = _565.z;
        uint _572 = asuint(_571);
        float _573 = _565.w;
        uint _574 = asuint(_573);
        float4 _575 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((_530 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_458, _415), 0u));
        uint _578 = asuint(_575.y);
        float _579 = _575.z;
        float _581 = _575.w;
        uint _582 = asuint(_581);
        uint _586 = asuint(heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((_517 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_458, _415), 0u)).y);
        uint _590 = min((((_106 + 192u) >> 5u) << 2u), 2147483584u);
        uint _595 = asuint(asfloat(table_lists.Load<uint>((_590 >> 2u) * 4 + 0)));
        uint _596 = min(_595, 999999u);
        uint _605 = asuint(asfloat(view_shifts.Load<uint>((min((min(_595, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
        uint _606 = 308u + _512;
        uint _615 = 40u + _605;
        float _623 = asfloat(heap_ByteAddressBuffer(_596).Load<uint>((min(((_615 < _605) ? 40u : _615), 2147483584u) >> 2u) * 4 + 0));
        uint _624 = 44u + _605;
        float _632 = asfloat(heap_ByteAddressBuffer(_596).Load<uint>((min(((_624 < _605) ? 44u : _624), 2147483584u) >> 2u) * 4 + 0));
        uint _633 = 48u + _605;
        float _641 = asfloat(heap_ByteAddressBuffer(_596).Load<uint>((min(((_633 < _605) ? 48u : _633), 2147483584u) >> 2u) * 4 + 0));
        uint _642 = 68u + _605;
        float _650 = asfloat(heap_ByteAddressBuffer(_596).Load<uint>((min(((_642 < _605) ? 68u : _642), 2147483584u) >> 2u) * 4 + 0));
        uint _651 = 72u + _605;
        float _659 = asfloat(heap_ByteAddressBuffer(_596).Load<uint>((min(((_651 < _605) ? 72u : _651), 2147483584u) >> 2u) * 4 + 0));
        uint _660 = 76u + _605;
        float _668 = asfloat(heap_ByteAddressBuffer(_596).Load<uint>((min(((_660 < _605) ? 76u : _660), 2147483584u) >> 2u) * 4 + 0));
        uint _669 = 80u + _605;
        float _677 = asfloat(heap_ByteAddressBuffer(_596).Load<uint>((min(((_669 < _605) ? 80u : _669), 2147483584u) >> 2u) * 4 + 0));
        uint _678 = 16u + _605;
        uint _687 = 20u + _605;
        uint _696 = 24u + _605;
        uint _705 = 28u + _605;
        uint _714 = 32u + _605;
        uint _723 = 36u + _605;
        float _732 = 255.0f * _459.y;
        float _734 = 255.0f * _459.z;
        float _735 = 255.0f * _459.w;
        float _736 = 255.0f * heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((_420 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_458, _415), 0u)).w;
        uint _739 = uint(_736);
        uint _741 = (uint(_734) << 8u) | uint(_732);
        float _750 = 255.0f * _555.z;
        float _755 = 255.0f * _555.w;
        float _756 = _557 * 2.0f;
        float _758 = _756 + (-1.0f);
        uint _760 = uint(_750);
        float _762 = 0.00024420025874860584735870361328125f * float(4095u & _741);
        float _766 = _758 * abs(_758);
        float _767 = 0.00024420025874860584735870361328125f * float((((uint(_735) << 16u) | _741) >> 12u) & 4095u);
        float _769 = _762 * 2.0f;
        float _770 = _769 + (-1.0f);
        float _771 = _767 * 2.0f;
        float _772 = _771 + (-1.0f);
        float _774 = 1.0f - abs(_770);
        float _777 = _774 - abs(_772);
        float _778 = _668 * _553;
        float _779 = (-0.0f) - _777;
        float _787 = clamp(((asuint(_779) & 2147483647u) == 0u) ? _779 : max(_779, _779), 0.0f, 1.0f);
        float _788 = _778 * 2.0f;
        float _789 = _788 + (-1.0f);
        float _790 = (-0.0f) - _787;
        float _793 = _772 + ((0.0f <= _772) ? _790 : _787);
        float _796 = 0.5f + _431;
        float _797 = _770 + ((0.0f <= _770) ? _790 : _787);
        float _798 = _793 * _793;
        float _799 = _677 * _796;
        float _800 = asfloat(heap_ByteAddressBuffer(_503).Load<uint>((min(((_606 < _512) ? 308u : _606), 2147483584u) >> 2u) * 4 + 0)) * 0.5f;
        float _803 = _797 * _797;
        float _804 = _803 + _798;
        float _805 = _799 * (-2.0f);
        float _807 = _805 + 1.0f;
        float _808 = 5.75904178619384765625f * _800;
        float _810 = _777 * _777;
        float _811 = _810 + _804;
        float _812 = _632 * _807;
        float _813 = asfloat(heap_ByteAddressBuffer(_596).Load<uint>((min(((_714 < _605) ? 32u : _714), 2147483584u) >> 2u) * 4 + 0)) * _807;
        float _814 = asfloat(heap_ByteAddressBuffer(_596).Load<uint>((min(((_687 < _605) ? 20u : _687), 2147483584u) >> 2u) * 4 + 0)) * _807;
        float _815 = rsqrt(_811);
        float _816 = _623 * _789;
        float _817 = _816 + _812;
        float _818 = asfloat(heap_ByteAddressBuffer(_596).Load<uint>((min(((_705 < _605) ? 28u : _705), 2147483584u) >> 2u) * 4 + 0)) * _789;
        float _819 = _818 + _813;
        float _820 = asfloat(heap_ByteAddressBuffer(_596).Load<uint>((min(((_678 < _605) ? 16u : _678), 2147483584u) >> 2u) * 4 + 0)) * _789;
        float _821 = _820 + _814;
        uint _822 = 31u & _739;
        float _824 = _641 + _817;
        float _825 = asfloat(heap_ByteAddressBuffer(_596).Load<uint>((min(((_723 < _605) ? 36u : _723), 2147483584u) >> 2u) * 4 + 0)) + _819;
        float _826 = asfloat(heap_ByteAddressBuffer(_596).Load<uint>((min(((_696 < _605) ? 24u : _696), 2147483584u) >> 2u) * 4 + 0)) + _821;
        uint _828 = (uint(_755) << 8u) | _760;
        float _829 = _766 * _808;
        uint _830 = asuint(_829);
        float _831 = _777 * _815;
        uint _832 = asuint(_831);
        float _833 = _793 * _815;
        uint _834 = asuint(_833);
        float _835 = _797 * _815;
        uint _836 = asuint(_835);
        uint _894;
        if (0u != _822)
        {
            uint _36533;
            if (1u != _822)
            {
                uint _36532;
                if (2u != _822)
                {
                    uint _36531;
                    if (3u != _822)
                    {
                        uint _36530;
                        if (4u != _822)
                        {
                            uint _36529;
                            if (5u != _822)
                            {
                                uint _36528;
                                if (6u != _822)
                                {
                                    uint _36527;
                                    if (7u != _822)
                                    {
                                        uint _36526;
                                        if (8u != _822)
                                        {
                                            uint _36525;
                                            if (9u != _822)
                                            {
                                                uint _36524;
                                                if (10u != _822)
                                                {
                                                    uint _36523;
                                                    if (11u != _822)
                                                    {
                                                        uint _36522;
                                                        if (12u != _822)
                                                        {
                                                            uint _36521;
                                                            if (28u != _822)
                                                            {
                                                                uint _36520;
                                                                if (29u != _822)
                                                                {
                                                                    uint _36519;
                                                                    if (13u != _822)
                                                                    {
                                                                        uint _36518;
                                                                        if (14u != _822)
                                                                        {
                                                                            uint _36517;
                                                                            if (15u != _822)
                                                                            {
                                                                                uint _36516;
                                                                                if (16u != _822)
                                                                                {
                                                                                    uint _36515;
                                                                                    if (17u != _822)
                                                                                    {
                                                                                        uint _36514;
                                                                                        if (18u != _822)
                                                                                        {
                                                                                            uint _36513;
                                                                                            if (19u != _822)
                                                                                            {
                                                                                                uint _36512;
                                                                                                if (20u != _822)
                                                                                                {
                                                                                                    uint _36511;
                                                                                                    if (21u != _822)
                                                                                                    {
                                                                                                        uint _36510;
                                                                                                        if (22u != _822)
                                                                                                        {
                                                                                                            uint _36509;
                                                                                                            if (23u != _822)
                                                                                                            {
                                                                                                                bool _873 = 24u != _822;
                                                                                                                bool _877 = 25u != _822;
                                                                                                                bool _881 = _873 && _877;
                                                                                                                _36509 = _881 ? ((_873 && (_877 && (26u != _822))) ? (_881 ? ((_873 && (_877 && (27u == _822))) ? 135184u : 0u) : asuint(_793)) : 135168u) : (_873 ? 33280u : 32832u);
                                                                                                            }
                                                                                                            else
                                                                                                            {
                                                                                                                _36509 = 576u;
                                                                                                            }
                                                                                                            _36510 = _36509;
                                                                                                        }
                                                                                                        else
                                                                                                        {
                                                                                                            _36510 = 1570u;
                                                                                                        }
                                                                                                        _36511 = _36510;
                                                                                                    }
                                                                                                    else
                                                                                                    {
                                                                                                        _36511 = 1058u;
                                                                                                    }
                                                                                                    _36512 = _36511;
                                                                                                }
                                                                                                else
                                                                                                {
                                                                                                    _36512 = 10u;
                                                                                                }
                                                                                                _36513 = _36512;
                                                                                            }
                                                                                            else
                                                                                            {
                                                                                                _36513 = 44u;
                                                                                            }
                                                                                            _36514 = _36513;
                                                                                        }
                                                                                        else
                                                                                        {
                                                                                            _36514 = 12u;
                                                                                        }
                                                                                        _36515 = _36514;
                                                                                    }
                                                                                    else
                                                                                    {
                                                                                        _36515 = 4097u;
                                                                                    }
                                                                                    _36516 = _36515;
                                                                                }
                                                                                else
                                                                                {
                                                                                    _36516 = 3u;
                                                                                }
                                                                                _36517 = _36516;
                                                                            }
                                                                            else
                                                                            {
                                                                                _36517 = 98305u;
                                                                            }
                                                                            _36518 = _36517;
                                                                        }
                                                                        else
                                                                        {
                                                                            _36518 = 32769u;
                                                                        }
                                                                        _36519 = _36518;
                                                                    }
                                                                    else
                                                                    {
                                                                        _36519 = 5u;
                                                                    }
                                                                    _36520 = _36519;
                                                                }
                                                                else
                                                                {
                                                                    _36520 = 8224u;
                                                                }
                                                                _36521 = _36520;
                                                            }
                                                            else
                                                            {
                                                                _36521 = 262144u;
                                                            }
                                                            _36522 = _36521;
                                                        }
                                                        else
                                                        {
                                                            _36522 = 98304u;
                                                        }
                                                        _36523 = _36522;
                                                    }
                                                    else
                                                    {
                                                        _36523 = 32768u;
                                                    }
                                                    _36524 = _36523;
                                                }
                                                else
                                                {
                                                    _36524 = 16384u;
                                                }
                                                _36525 = _36524;
                                            }
                                            else
                                            {
                                                _36525 = 512u;
                                            }
                                            _36526 = _36525;
                                        }
                                        else
                                        {
                                            _36526 = 4096u;
                                        }
                                        _36527 = _36526;
                                    }
                                    else
                                    {
                                        _36527 = 8u;
                                    }
                                    _36528 = _36527;
                                }
                                else
                                {
                                    _36528 = 128u;
                                }
                                _36529 = _36528;
                            }
                            else
                            {
                                _36529 = 16u;
                            }
                            _36530 = _36529;
                        }
                        else
                        {
                            _36530 = 64u;
                        }
                        _36531 = _36530;
                    }
                    else
                    {
                        _36531 = 2u;
                    }
                    _36532 = _36531;
                }
                else
                {
                    _36532 = 4u;
                }
                _36533 = _36532;
            }
            else
            {
                _36533 = 1u;
            }
            _894 = _36533;
        }
        else
        {
            _894 = 0u;
        }
        float _908 = float(int(_458));
        float _909 = _650 + (-1.0f);
        float _910 = _659 + (-1.0f);
        float _911 = float(int(_415));
        uint _917 = min(asuint(asfloat(table_lists.Load<uint>((_481 >> 2u) * 4 + 0))), 999999u);
        float _920 = 0.5f + _908;
        uint _922 = uint(int(_910));
        uint _923 = uint(int(_909));
        float _924 = 0.5f + _911;
        float _925 = _668 * _920;
        uint _926 = (_908 == _909) ? 4294967295u : 1u;
        uint _930 = (int(_415) < int(0u)) ? _415 : 0u;
        uint _932 = (int(_415) > int(0u)) ? _415 : 0u;
        uint _934 = (int(_932) < int(_922)) ? _932 : _922;
        float _937 = _677 * _924;
        float _938 = _925 * 2.0f;
        float _939 = _938 + (-1.0f);
        uint _940 = _926 + _458;
        uint _941 = (_911 == _910) ? 4294967295u : 1u;
        uint _946 = asuint(asfloat(table_lists.Load<uint>((_117 >> 2u) * 4 + 0)));
        bool _948 = (_946 >> 31u) != 0u;
        uint _952 = min((_948 ? 606783u : _946), 999999u);
        uint _963 = asuint(asfloat(uint2(_141, heap_ByteAddressBuffer(_952).Load<uint>(((min(((_948 ? (_946 << 4u) : 0u) + 80u), 2147483584u) >> 2u) + 1u) * 4 + 0))).y);
        uint _968 = min((((_110 + 3488u) >> 5u) << 2u), 2147483584u);
        uint _978 = (int(_940) < int(0u)) ? _940 : 0u;
        uint _980 = (int(_940) > int(0u)) ? _940 : 0u;
        uint _982 = (int(_980) < int(_923)) ? _980 : _923;
        uint _985 = _941 + _415;
        uint _987 = (int(_458) < int(0u)) ? _458 : 0u;
        uint _989 = (int(_458) > int(0u)) ? _458 : 0u;
        uint _991 = (int(_989) < int(_923)) ? _989 : _923;
        float _994 = _937 * (-2.0f);
        float _995 = _994 + 1.0f;
        float _996 = (-0.0f) - _668;
        float _997 = _996 * 0.0f;
        float _998 = _997 + _939;
        uint _1001 = (int(_985) < int(0u)) ? _985 : 0u;
        uint _1003 = (int(_985) > int(0u)) ? _985 : 0u;
        uint _1005 = (int(_1003) < int(_922)) ? _1003 : _922;
        float _1011 = 0.0f * _677;
        float _1012 = _1011 + _995;
        float4 _1016 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((_968 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_458, _415), 0u));
        float _1021 = _1016.w;
        uint _1027 = asuint(asfloat(table_lists.Load<uint>((_590 >> 2u) * 4 + 0)));
        uint _1028 = min(_1027, 999999u);
        uint _1037 = asuint(asfloat(view_shifts.Load<uint>((min((min(_1027, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
        uint _1038 = 8u + _1037;
        float _1045 = asfloat(heap_ByteAddressBuffer(_1028).Load<uint>((min(((_1038 < _1037) ? 8u : _1038), 2147483584u) >> 2u) * 4 + 0));
        uint _1046 = 12u + _1037;
        uint _1054 = 16u + _1037;
        float _1061 = asfloat(heap_ByteAddressBuffer(_1028).Load<uint>((min(((_1054 < _1037) ? 16u : _1054), 2147483584u) >> 2u) * 4 + 0));
        uint _1062 = 20u + _1037;
        float _1069 = asfloat(heap_ByteAddressBuffer(_1028).Load<uint>((min(((_1062 < _1037) ? 20u : _1062), 2147483584u) >> 2u) * 4 + 0));
        uint _1070 = 24u + _1037;
        float _1077 = asfloat(heap_ByteAddressBuffer(_1028).Load<uint>((min(((_1070 < _1037) ? 24u : _1070), 2147483584u) >> 2u) * 4 + 0));
        uint _1078 = 28u + _1037;
        float _1085 = asfloat(heap_ByteAddressBuffer(_1028).Load<uint>((min(((_1078 < _1037) ? 28u : _1078), 2147483584u) >> 2u) * 4 + 0));
        uint _1086 = 32u + _1037;
        float _1093 = asfloat(heap_ByteAddressBuffer(_1028).Load<uint>((min(((_1086 < _1037) ? 32u : _1086), 2147483584u) >> 2u) * 4 + 0));
        uint _1094 = 36u + _1037;
        float _1101 = asfloat(heap_ByteAddressBuffer(_1028).Load<uint>((min(((_1094 < _1037) ? 36u : _1094), 2147483584u) >> 2u) * 4 + 0));
        float _1102 = float(int(_941));
        float _1103 = float(int(_926));
        float _1104 = _1102 + _1102;
        float _1105 = _1103 + _1103;
        float _1106 = (-0.0f) - _1104;
        float _1107 = _677 * _1106;
        float _1108 = _1107 + _995;
        float _1109 = _668 * _1105;
        float _1110 = _1109 + _939;
        float _1111 = _632 * _1108;
        float _1112 = asfloat(heap_ByteAddressBuffer(_1028).Load<uint>((min(((_1046 < _1037) ? 12u : _1046), 2147483584u) >> 2u) * 4 + 0)) + 1.0f;
        float _1113 = _1069 * _1108;
        float _1114 = _1093 * _1108;
        float _1115 = _1069 * _1012;
        float _1116 = _1093 * _1012;
        float _1118 = _1112 - asfloat(2147483647u & asuint(heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((_481 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_458, _415), 0u)).x));
        float _1119 = _632 * _1012;
        float _1120 = _1061 * _998;
        float _1121 = _1120 + _1113;
        float _1122 = _1061 * _1110;
        float _1123 = _1122 + _1115;
        float _1124 = _1085 * _1110;
        float _1125 = _1124 + _1116;
        float _1126 = 1.0f / _1118;
        float _1127 = _623 * _1110;
        float _1128 = _1127 + _1119;
        float _1129 = _623 * _998;
        float _1130 = _1129 + _1111;
        float _1131 = _1077 + _1121;
        float _1132 = _1085 * _998;
        float _1133 = _1132 + _1114;
        float _1134 = _1077 + _1123;
        float _1135 = _641 + _1128;
        float _1136 = _1101 + _1125;
        float _1137 = _641 + _1130;
        float _1139 = _1045 * _1126;
        uint _1140 = asuint(_1139);
        float _1142 = _1112 - abs(heap_Texture2D_float4(_917).Load(int3(uint2((int(_978) > int(_982)) ? _978 : _982, (int(_930) > int(_934)) ? _930 : _934), 0u)).x);
        float _1144 = _1112 - abs(heap_Texture2D_float4(_917).Load(int3(uint2((int(_987) > int(_991)) ? _987 : _991, (int(_1001) > int(_1005)) ? _1001 : _1005), 0u)).x);
        float _1145 = _1101 + _1133;
        float _1146 = 1.0f / _1144;
        float _1147 = 255.0f * _1016.x;
        float _1148 = 255.0f * _1016.y;
        float _1149 = 1.0f / _1142;
        float _1150 = 255.0f * _1016.z;
        float _1151 = _826 * _1139;
        float _1152 = _1151 + 0.0f;
        float _1155 = _824 * _1139;
        float _1156 = _1155 + 0.0f;
        uint _1159 = (uint(_1148) << 8u) | uint(_1147);
        float _1160 = _1045 * _1146;
        float _1161 = _1045 * _1149;
        float _1162 = _825 * _1139;
        float _1163 = _1162 + 0.0f;
        float _1167 = (-0.0f) - _1156;
        float _1168 = _1161 * _1135;
        float _1169 = _1168 + _1167;
        float _1170 = (-0.0f) - _1152;
        float _1171 = _1160 * _1131;
        float _1172 = _1171 + _1170;
        float _1173 = _1160 * _1137;
        float _1174 = _1173 + _1167;
        float _1178 = _1161 * _1134;
        float _1179 = _1178 + _1170;
        float _1180 = (-0.0f) - _1163;
        float _1181 = _1161 * _1136;
        float _1182 = _1181 + _1180;
        float _1183 = _1169 * _1172;
        float _1185 = 0.00024420025874860584735870361328125f * float(4095u & _1159);
        float _1186 = _1160 * _1145;
        float _1187 = _1186 + _1180;
        float _1188 = _1182 * _1174;
        float _1189 = (-0.0f) - _1183;
        float _1190 = _1179 * _1174;
        float _1191 = _1190 + _1189;
        float _1192 = 0.00024420025874860584735870361328125f * float((((uint(_1150) << 16u) | _1159) >> 12u) & 4095u);
        float _1193 = _1185 * 2.0f;
        float _1194 = _1193 + (-1.0f);
        float _1195 = _1179 * _1187;
        float _1196 = (-0.0f) - _1188;
        float _1197 = _1169 * _1187;
        float _1198 = _1197 + _1196;
        float _1199 = _1191 * _1191;
        float _1200 = (-0.0f) - _1195;
        float _1201 = _1182 * _1172;
        float _1202 = _1201 + _1200;
        float _1203 = _1192 * 2.0f;
        float _1204 = _1203 + (-1.0f);
        float _1205 = _1198 * _1198;
        float _1206 = _1205 + _1199;
        float _1208 = 1.0f - abs(_1194);
        float _1210 = _1202 * _1202;
        float _1211 = _1210 + _1206;
        float _1213 = _1208 - abs(_1204);
        uint _1214 = asuint(_1213);
        float _1215 = rsqrt(_1211);
        float _1216 = (-0.0f) - _1213;
        float _1222 = clamp(((asuint(_1216) & 2147483647u) == 0u) ? _1216 : max(_1216, _1216), 0.0f, 1.0f);
        float _1223 = (-0.0f) - _1222;
        float _1226 = _1215 * _1191;
        float _1227 = _1215 * _1202;
        uint _1228 = (_926 != _941) ? 3212836864u : 1065353216u;
        float _1233 = _1204 + ((0.0f <= _1204) ? _1223 : _1222);
        float _1235 = _1215 * _1198;
        float _1236 = asfloat(_1228);
        float _1237 = _1236 * _1226;
        float _1238 = _1236 * _1227;
        float _1239 = _1194 + ((0.0f <= _1194) ? _1223 : _1222);
        float _1240 = _1233 * _1233;
        float _1241 = _1236 * _1235;
        float _1243 = _1237 * _1237;
        uint _1244 = 7u & _586;
        float _1245 = 1.0f - _1021;
        uint _1246 = asuint(_1245);
        float _1247 = _1239 * _1239;
        float _1248 = _1247 + _1240;
        float _1249 = _1241 * _1241;
        float _1250 = _1249 + _1243;
        bool _1251 = 4u == _1244;
        float _1252 = _1213 * _1213;
        float _1253 = _1252 + _1248;
        float _1254 = _1238 * _1238;
        float _1255 = _1254 + _1250;
        float _1256 = rsqrt(_1253);
        float _1257 = rsqrt(_1255);
        float _1258 = _1239 * _1256;
        uint _1259 = asuint(_1258);
        float _1260 = _1233 * _1256;
        uint _1261 = asuint(_1260);
        float _1262 = _1213 * _1256;
        float _1264 = _1257 * _1241;
        float _1265 = _1257 * _1237;
        float _1266 = _1257 * _1238;
        bool _1267 = 0u == (128u & _894);
        uint _2066;
        uint _2067;
        uint _2068;
        uint _2069;
        uint _2070;
        uint _2071;
        uint _2072;
        uint _2073;
        uint _2074;
        uint _2075;
        uint _2076;
        uint _2077;
        uint _2078;
        uint _2079;
        uint _2080;
        if (_1267)
        {
            uint _1268 = 9216u & _894;
            bool _1270 = 0u == _1268;
            uint _1460;
            uint _1461;
            uint _1462;
            uint _1463;
            uint _1464;
            if (_1270)
            {
                uint _1271 = 5u & _894;
                bool _1272 = 5u == _1271;
                uint _1273 = _1272 ? _894 : _1214;
                uint _1274 = _1272 ? 0u : _1268;
                uint _1275 = _1272 ? 0u : _1271;
                uint _36474;
                uint _36478;
                uint _36482;
                uint _36486;
                uint _36490;
                if (_1272)
                {
                    _36474 = _1275;
                    _36478 = _1275;
                    _36482 = _578;
                    _36486 = _1274;
                    _36490 = _1273;
                }
                else
                {
                    uint _1276 = 32769u & _894;
                    bool _1277 = 32769u == _1276;
                    uint _1278 = _1277 ? _894 : _1273;
                    uint _1279 = _1277 ? 0u : _1274;
                    uint _1280 = _1277 ? 0u : _1276;
                    uint _36473;
                    uint _36477;
                    uint _36481;
                    uint _36485;
                    uint _36489;
                    if (_1277)
                    {
                        _36473 = _1280;
                        _36477 = _1280;
                        _36481 = _578;
                        _36485 = _1279;
                        _36489 = _1278;
                    }
                    else
                    {
                        uint _1281 = 3u & _894;
                        bool _1282 = 3u == _1281;
                        uint _1283 = _1282 ? _894 : _1278;
                        uint _1284 = _1282 ? 0u : _1279;
                        uint _1285 = _1282 ? 0u : _1281;
                        uint _36472;
                        uint _36476;
                        uint _36480;
                        uint _36484;
                        uint _36488;
                        if (_1282)
                        {
                            _36472 = _1285;
                            _36476 = _1285;
                            _36480 = _578;
                            _36484 = _1284;
                            _36488 = _1283;
                        }
                        else
                        {
                            uint _1286 = 4097u & _894;
                            bool _1287 = 4097u == _1286;
                            uint _1288 = _1287 ? _894 : _1283;
                            uint _1289 = _1287 ? 0u : _1284;
                            uint _1290 = _1287 ? 0u : _1286;
                            uint _36471;
                            uint _36475;
                            uint _36479;
                            uint _36483;
                            uint _36487;
                            if (_1287)
                            {
                                _36471 = _1290;
                                _36475 = _1290;
                                _36479 = _578;
                                _36483 = _1289;
                                _36487 = _1288;
                            }
                            else
                            {
                                bool _1292 = 12u == (12u & _894);
                                uint _1360;
                                uint _1361;
                                uint _1362;
                                if (_1292)
                                {
                                    bool _1294 = 0u == (32u & _894);
                                    uint _1295 = _1294 ? 0u : _1289;
                                    uint _1355;
                                    uint _1356;
                                    if (_1294)
                                    {
                                        _1355 = _578;
                                        _1356 = _1295;
                                    }
                                    else
                                    {
                                        float _1296 = 255.0f * _571;
                                        float _1297 = 255.0f * _573;
                                        uint _1299 = uint(_1297);
                                        bool _1302 = 32767u < ((_1299 << 8u) + uint(_1296));
                                        uint _1329;
                                        if (_1302)
                                        {
                                            uint _1308 = asuint(asfloat(table_lists.Load<uint>((_497 >> 2u) * 4 + 0)));
                                            uint _1309 = min(_1308, 999999u);
                                            uint _1318 = asuint(asfloat(view_shifts.Load<uint>((min((min(_1308, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                            uint _1319 = 1504u + _1318;
                                            _1329 = asuint(asfloat(heap_ByteAddressBuffer(_1309).Load<uint>((min(((_1319 < _1318) ? 1504u : _1319), 2147483584u) >> 2u) * 4 + 0)));
                                        }
                                        else
                                        {
                                            _1329 = _1295;
                                        }
                                        uint _36507;
                                        uint _36508;
                                        if (_1302)
                                        {
                                            _36507 = _1299;
                                            _36508 = _1329;
                                        }
                                        else
                                        {
                                            uint _1334 = asuint(asfloat(table_lists.Load<uint>((_497 >> 2u) * 4 + 0)));
                                            uint _1335 = min(_1334, 999999u);
                                            uint _1344 = asuint(asfloat(view_shifts.Load<uint>((min((min(_1334, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                            uint _1345 = 1508u + _1344;
                                            _36507 = _1299;
                                            _36508 = asuint(asfloat(heap_ByteAddressBuffer(_1335).Load<uint>((min(((_1345 < _1344) ? 1508u : _1345), 2147483584u) >> 2u) * 4 + 0)));
                                        }
                                        _1355 = _36507;
                                        _1356 = _36508;
                                    }
                                    _1360 = _1355;
                                    _1361 = _1356;
                                    _1362 = (0.0f < _581) ? (16u | _894) : _894;
                                }
                                else
                                {
                                    _1360 = _578;
                                    _1361 = _1289;
                                    _1362 = _1288;
                                }
                                uint _1452;
                                uint _1453;
                                uint _1454;
                                uint _1455;
                                if (_1292)
                                {
                                    _1452 = _582;
                                    _1453 = _1360;
                                    _1454 = _1361;
                                    _1455 = _1362;
                                }
                                else
                                {
                                    uint _1363 = 10u & _894;
                                    bool _1364 = 10u == _1363;
                                    uint _1365 = 16u | _894;
                                    bool _1367 = 0.0f < _581;
                                    uint _36491;
                                    uint _36492;
                                    uint _36494;
                                    if (_1364)
                                    {
                                        _36491 = _582;
                                        _36492 = _1360;
                                        _36494 = _1364 ? ((_1364 && _1367) ? (_1364 ? _1365 : _1363) : _894) : _1362;
                                    }
                                    else
                                    {
                                        uint _1371 = 32832u & _894;
                                        uint _1446;
                                        uint _1447;
                                        uint _1448;
                                        if (32832u != _1371)
                                        {
                                            uint _1373 = 4096u & _894;
                                            bool _1374 = 0u == _1373;
                                            uint _1420;
                                            uint _1421;
                                            uint _1422;
                                            if (_1374)
                                            {
                                                uint _1375 = 16u & _894;
                                                bool _1376 = 0u == _1375;
                                                uint _1396;
                                                uint _1397;
                                                uint _1398;
                                                if (_1376)
                                                {
                                                    uint _1377 = 16896u & _894;
                                                    uint _36504;
                                                    uint _36505;
                                                    uint _36506;
                                                    if (0u == _1377)
                                                    {
                                                        uint _1380 = 1u & _894;
                                                        bool _1381 = 0u == _1380;
                                                        uint _1383 = _1381 ? _1365 : _1377;
                                                        bool _1385 = _1381 && ((0u != _894) && _1367);
                                                        bool _1390 = !_1381;
                                                        _36504 = _1390 ? 0u : (_1381 ? (_1385 ? _582 : 0u) : _1380);
                                                        _36505 = _1383;
                                                        _36506 = _1390 ? _894 : (_1381 ? (_1385 ? _1383 : _894) : _894);
                                                    }
                                                    else
                                                    {
                                                        _36504 = 0u;
                                                        _36505 = _1377;
                                                        _36506 = _894;
                                                    }
                                                    _1396 = _36504;
                                                    _1397 = _36505;
                                                    _1398 = _36506;
                                                }
                                                else
                                                {
                                                    _1396 = _1375;
                                                    _1397 = _1371;
                                                    _1398 = _894;
                                                }
                                                uint _36501;
                                                uint _36502;
                                                uint _36503;
                                                if (_1376)
                                                {
                                                    _36501 = _1396;
                                                    _36502 = _1397;
                                                    _36503 = _1398;
                                                }
                                                else
                                                {
                                                    bool _1399 = 27u == _822;
                                                    float _1400 = 255.0f * _581;
                                                    float _1414 = 0.066666670143604278564453125f * asfloat(_1399 ? asuint(float((_1399 ? (((_1399 ? uint(asfloat(_1399 ? asuint(_1400) : _1396)) : _1396) >> 4u) & 15u) : _1396) & 255u)) : _1396);
                                                    _36501 = _1399 ? asuint(_1414) : _582;
                                                    _36502 = _1397;
                                                    _36503 = _894;
                                                }
                                                _1420 = _36501;
                                                _1421 = _36502;
                                                _1422 = _36503;
                                            }
                                            else
                                            {
                                                _1420 = _1373;
                                                _1421 = _1371;
                                                _1422 = _894;
                                            }
                                            uint _36496;
                                            uint _36498;
                                            uint _36500;
                                            if (_1374)
                                            {
                                                _36496 = _1420;
                                                _36498 = _1421;
                                                _36500 = _1422;
                                            }
                                            else
                                            {
                                                uint _36495;
                                                uint _36497;
                                                uint _36499;
                                                if (1u == (1u & (_894 >> 17u)))
                                                {
                                                    float _1426 = 255.0f * _581;
                                                    uint _1431 = 1u & (_894 >> 4u);
                                                    bool _1432 = 1u == _1431;
                                                    float _1441 = 0.066666670143604278564453125f * asfloat(_1432 ? asuint(float((_1432 ? ((uint((_581 == 0.0f) ? 0.0f : _1426) >> 4u) & 15u) : 0u) & 255u)) : 0u);
                                                    _36495 = _1432 ? asuint(_1441) : 0u;
                                                    _36497 = _1431;
                                                    _36499 = _894;
                                                }
                                                else
                                                {
                                                    _36495 = 0u;
                                                    _36497 = _1421;
                                                    _36499 = _894;
                                                }
                                                _36496 = _36495;
                                                _36498 = _36497;
                                                _36500 = _36499;
                                            }
                                            _1446 = _36496;
                                            _1447 = _36498;
                                            _1448 = _36500;
                                        }
                                        else
                                        {
                                            _1446 = 0u;
                                            _1447 = _1371;
                                            _1448 = _894;
                                        }
                                        _36491 = _1446;
                                        _36492 = _1447;
                                        _36494 = _1448;
                                    }
                                    _1452 = _36491;
                                    _1453 = _36492;
                                    _1454 = 0u;
                                    _1455 = _36494;
                                }
                                _36471 = _1452;
                                _36475 = _1452;
                                _36479 = _1453;
                                _36483 = _1454;
                                _36487 = _1455;
                            }
                            _36472 = _36471;
                            _36476 = _36475;
                            _36480 = _36479;
                            _36484 = _36483;
                            _36488 = _36487;
                        }
                        _36473 = _36472;
                        _36477 = _36476;
                        _36481 = _36480;
                        _36485 = _36484;
                        _36489 = _36488;
                    }
                    _36474 = _36473;
                    _36478 = _36477;
                    _36482 = _36481;
                    _36486 = _36485;
                    _36490 = _36489;
                }
                _1460 = _36474;
                _1461 = _36478;
                _1462 = _36482;
                _1463 = _36486;
                _1464 = _36490;
            }
            else
            {
                _1460 = asuint(_1262);
                _1461 = _582;
                _1462 = _578;
                _1463 = _1268;
                _1464 = _1214;
            }
            uint _36416;
            uint _36417;
            uint _36419;
            uint _36421;
            uint _36422;
            uint _36423;
            uint _36424;
            uint _36425;
            uint _36427;
            uint _36428;
            uint _36429;
            uint _36430;
            if (_1270)
            {
                _36416 = _568;
                _36417 = _570;
                _36419 = _574;
                _36421 = _830;
                _36422 = _832;
                _36423 = _760;
                _36424 = _836;
                _36425 = _1461;
                _36427 = _582;
                _36428 = _1463;
                _36429 = _1464;
                _36430 = _834;
            }
            else
            {
                float _1478 = _650 * _431;
                float _1479 = _1478 + _552;
                uint _1480 = uint(_1479);
                uint _1489 = (1u << (_1480 & 31u)) & asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_110 + 416u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(min((_1480 >> 5u), 134217727u)).x);
                uint _1490 = 8192u & _894;
                bool _1492 = 0u != _1489;
                bool _1493 = 0u == _1490;
                uint _1933;
                uint _1934;
                uint _1935;
                uint _1936;
                uint _1937;
                uint _1938;
                uint _1939;
                uint _1940;
                uint _1941;
                uint _1942;
                uint _1943;
                uint _1944;
                uint _1945;
                uint _1946;
                uint _1947;
                if (_1493)
                {
                    uint _36444;
                    uint _36445;
                    uint _36446;
                    uint _36447;
                    uint _36449;
                    uint _36450;
                    uint _36451;
                    uint _36452;
                    uint _36453;
                    uint _36454;
                    uint _36455;
                    uint _36456;
                    uint _36457;
                    uint _36458;
                    if (1u == (1u & (_894 >> 10u)))
                    {
                        uint _1501 = asuint(asfloat(table_lists.Load<uint>((_497 >> 2u) * 4 + 0)));
                        uint _1502 = min(_1501, 999999u);
                        uint _1511 = asuint(asfloat(view_shifts.Load<uint>((min((min(_1501, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                        float _1512 = 255.0f * _569;
                        float _1513 = 255.0f * _567;
                        float _1514 = 255.0f * _557;
                        uint _1515 = uint(_1512);
                        uint _1524 = ((_1515 << 8u) & 1792u) | uint(_1513);
                        uint _1526 = 1500u + _1511;
                        uint _1536 = (0u == (8u & _1515)) ? _572 : 0u;
                        bool _1537 = 2047u != _1524;
                        uint _1737;
                        uint _1738;
                        uint _1739;
                        uint _1740;
                        uint _1741;
                        uint _1742;
                        uint _1743;
                        uint _1744;
                        uint _1745;
                        uint _1746;
                        uint _1747;
                        uint _1748;
                        if (_1537)
                        {
                            uint _1547 = asuint(asfloat(table_lists.Load<uint>((min((((_110 + 992u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                            uint _1548 = min(_1547, 999999u);
                            uint _1557 = asuint(asfloat(view_shifts.Load<uint>((min((min(_1547, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                            uint _1558 = _1524 * 32u;
                            uint _1559 = _1558 + _1557;
                            uint _1563 = min(((_1559 < _1557) ? _1558 : _1559), 2147483584u) >> 2u;
                            float3 _1573 = asfloat(uint3(heap_ByteAddressBuffer(_1548).Load<uint>(_1563 * 4 + 0), heap_ByteAddressBuffer(_1548).Load<uint>((_1563 + 1u) * 4 + 0), heap_ByteAddressBuffer(_1548).Load<uint>((_1563 + 2u) * 4 + 0)));
                            float _1574 = _1573.x;
                            float _1575 = _1573.y;
                            float _1576 = _1573.z;
                            uint _1577 = _1558 + 12u;
                            uint _1578 = _1577 + _1557;
                            uint _1582 = min(((_1578 < _1557) ? _1577 : _1578), 2147483584u) >> 2u;
                            float3 _1592 = asfloat(uint3(heap_ByteAddressBuffer(_1548).Load<uint>(_1582 * 4 + 0), heap_ByteAddressBuffer(_1548).Load<uint>((_1582 + 1u) * 4 + 0), heap_ByteAddressBuffer(_1548).Load<uint>((_1582 + 2u) * 4 + 0)));
                            float _1593 = _1592.x;
                            uint _1594 = asuint(_1593);
                            float _1595 = _1592.y;
                            uint _1596 = asuint(_1595);
                            float _1597 = _1592.z;
                            uint _1598 = asuint(_1597);
                            float _1599 = _1575 * _1595;
                            float _1600 = _1574 * _1597;
                            float _1601 = _1574 * _1593;
                            float _1602 = _1601 + _1599;
                            float _1603 = _1576 * _1597;
                            float _1604 = _1603 + _1602;
                            float _1605 = (-0.0f) - _1595;
                            float _1606 = _1605 * _1604;
                            float _1607 = _1606 + _1575;
                            float _1608 = (-0.0f) - _1593;
                            float _1609 = _1608 * _1604;
                            float _1610 = _1609 + _1574;
                            float _1611 = (-0.0f) - _1597;
                            float _1612 = _1611 * _1604;
                            float _1613 = _1612 + _1576;
                            float _1614 = _1607 * _1607;
                            float _1615 = _1610 * _1610;
                            float _1616 = _1615 + _1614;
                            float _1617 = _1613 * _1613;
                            float _1618 = _1617 + _1616;
                            float _1619 = rsqrt(_1618);
                            float _1620 = _1610 * _1619;
                            uint _1621 = asuint(_1620);
                            float _1622 = _1607 * _1619;
                            uint _1623 = asuint(_1622);
                            float _1624 = _1613 * _1619;
                            uint _1625 = asuint(_1624);
                            float _1626 = _1576 * _1595;
                            float _1627 = (-0.0f) - _1600;
                            float _1628 = _1576 * _1593;
                            float _1629 = _1628 + _1627;
                            float _1630 = (-0.0f) - _1626;
                            float _1631 = _1575 * _1597;
                            float _1632 = _1631 + _1630;
                            float _1633 = _1629 * _1629;
                            float _1634 = _1575 * _1593;
                            float _1635 = _1632 * _1632;
                            float _1636 = _1635 + _1633;
                            float _1637 = (-0.0f) - _1634;
                            float _1638 = _1574 * _1595;
                            float _1639 = _1638 + _1637;
                            float _1640 = _1639 * _1639;
                            float _1641 = _1640 + _1636;
                            float _1642 = rsqrt(_1641);
                            float _1643 = _1642 * _1632;
                            uint _1644 = asuint(_1643);
                            float _1645 = _1642 * _1629;
                            uint _1646 = asuint(_1645);
                            float _1647 = _1642 * _1639;
                            uint _1648 = asuint(_1647);
                            uint _36459;
                            uint _36460;
                            uint _36461;
                            uint _36462;
                            uint _36463;
                            uint _36464;
                            uint _36465;
                            uint _36466;
                            uint _36467;
                            uint _36468;
                            uint _36469;
                            uint _36470;
                            if (1.0f > _571)
                            {
                                float _1650 = 1.0f - _571;
                                uint _1660 = asuint(asfloat(table_lists.Load<uint>((min((((_110 + 5568u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                bool _1662 = (_1660 >> 31u) != 0u;
                                uint _1666 = min((_1662 ? 606783u : _1660), 999999u);
                                uint _1670 = min(((_1662 ? (_1660 << 4u) : 0u) + 48u), 2147483584u) >> 2u;
                                float4 _1678 = asfloat(uint4(_141, _141, heap_ByteAddressBuffer(_1666).Load<uint>((_1670 + 2u) * 4 + 0), heap_ByteAddressBuffer(_1666).Load<uint>((_1670 + 3u) * 4 + 0)));
                                float _1679 = _1678.z;
                                float _1680 = _1678.w;
                                float _1695 = _1680 * asfloat(_1462);
                                float _1696 = _1680 * _579;
                                float4 _1700 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_110 + 1472u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).SampleLevel(_72, float2(_1695, _1696), 0.0f);
                                float _1704 = _1700.y * 2.0f;
                                float _1705 = _1704 + (-1.0f);
                                float _1706 = _1700.x * 2.0f;
                                float _1707 = _1706 + (-1.0f);
                                float _1708 = _1679 * _1705;
                                float _1709 = _1679 * _1707;
                                float _1710 = _1645 * _1708;
                                float _1711 = _1643 * _1708;
                                float _1712 = _1647 * _1708;
                                float _1713 = _1622 * _1709;
                                float _1714 = _1713 + _1710;
                                float _1715 = _1620 * _1709;
                                float _1716 = _1715 + _1711;
                                float _1717 = _1624 * _1709;
                                float _1718 = _1717 + _1712;
                                float _1719 = _1650 * _1714;
                                float _1720 = _1719 + _833;
                                float _1721 = _1650 * _1716;
                                float _1722 = _1721 + _835;
                                float _1723 = _1650 * _1718;
                                float _1724 = _1723 + _831;
                                float _1725 = _1720 * _1720;
                                float _1726 = _1722 * _1722;
                                float _1727 = _1726 + _1725;
                                float _1728 = _1724 * _1724;
                                float _1729 = _1728 + _1727;
                                float _1730 = rsqrt(_1729);
                                float _1731 = _1730 * _1722;
                                float _1733 = _1730 * _1720;
                                float _1735 = _1730 * _1724;
                                _36459 = _1648;
                                _36460 = _1625;
                                _36461 = _1621;
                                _36462 = _1623;
                                _36463 = asuint(_1735);
                                _36464 = _1594;
                                _36465 = _1596;
                                _36466 = _1598;
                                _36467 = _1644;
                                _36468 = _1646;
                                _36469 = asuint(_1733);
                                _36470 = asuint(_1731);
                            }
                            else
                            {
                                _36459 = _1648;
                                _36460 = _1625;
                                _36461 = _1621;
                                _36462 = _1623;
                                _36463 = _832;
                                _36464 = _1594;
                                _36465 = _1596;
                                _36466 = _1598;
                                _36467 = _1644;
                                _36468 = _1646;
                                _36469 = _834;
                                _36470 = _836;
                            }
                            _1737 = _36459;
                            _1738 = _36460;
                            _1739 = _36461;
                            _1740 = _36462;
                            _1741 = _36463;
                            _1742 = _36464;
                            _1743 = _36465;
                            _1744 = _36466;
                            _1745 = _36467;
                            _1746 = _36468;
                            _1747 = _36469;
                            _1748 = _36470;
                        }
                        else
                        {
                            _1737 = 0u;
                            _1738 = 0u;
                            _1739 = 1065353216u;
                            _1740 = 0u;
                            _1741 = _832;
                            _1742 = 0u;
                            _1743 = 0u;
                            _1744 = 1065353216u;
                            _1745 = 0u;
                            _1746 = 1065353216u;
                            _1747 = _834;
                            _1748 = _836;
                        }
                        float _1749 = asfloat(_1747);
                        float _1750 = _1260 - _1749;
                        float _1751 = asfloat(_1748);
                        float _1752 = _1258 - _1751;
                        float _1754 = asfloat(_1741);
                        float _1755 = asfloat(_1460) - _1754;
                        float _1756 = asfloat(_1536);
                        float _1759 = _1245 * _1750;
                        float _1760 = _1759 + _1749;
                        float _1761 = _1245 * _1752;
                        float _1762 = _1761 + _1751;
                        float _1763 = _1245 * _1755;
                        float _1764 = _1763 + _1754;
                        float _1765 = _1760 * _1760;
                        float _1766 = _1762 * _1762;
                        float _1767 = _1766 + _1765;
                        float _1768 = _1764 * _1764;
                        float _1769 = _1768 + _1767;
                        float _1770 = rsqrt(_1769);
                        float _1771 = _1762 * _1770;
                        float _1773 = _1760 * _1770;
                        float _1775 = _1764 * _1770;
                        uint _1913;
                        uint _1914;
                        uint _1915;
                        uint _1916;
                        uint _1917;
                        uint _1918;
                        if ((0.01960784383118152618408203125f < _1756) ? (!_1537) : true)
                        {
                            _1913 = _1536;
                            _1914 = _1740;
                            _1915 = 1u | _894;
                            _1916 = _836;
                            _1917 = _834;
                            _1918 = _832;
                        }
                        else
                        {
                            float _1781 = _579 * 2.0f;
                            float _1782 = _1781 + (-1.0f);
                            float _1784 = asfloat(_1462) * 2.0f;
                            float _1785 = _1784 + (-1.0f);
                            float _1789 = _1782 * asfloat(_1746);
                            float _1790 = _1782 * _1782;
                            float _1792 = _1782 * asfloat(_1745);
                            float _1794 = _1782 * asfloat(_1737);
                            float _1796 = _1785 * asfloat(_1740);
                            float _1797 = _1796 + _1789;
                            float _1798 = _1785 * _1785;
                            float _1799 = _1798 + _1790;
                            float _1801 = _1785 * asfloat(_1739);
                            float _1802 = _1801 + _1792;
                            float _1804 = _1785 * asfloat(_1738);
                            float _1805 = _1804 + _1794;
                            float _1806 = _1797 * _1797;
                            uint _1816 = asuint(asfloat(table_lists.Load<uint>((min((((_110 + 5568u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                            bool _1818 = (_1816 >> 31u) != 0u;
                            uint _1822 = min((_1818 ? 606783u : _1816), 999999u);
                            uint _1826 = min(((_1818 ? (_1816 << 4u) : 0u) + 80u), 2147483584u) >> 2u;
                            float3 _1836 = asfloat(uint3(heap_ByteAddressBuffer(_1822).Load<uint>(_1826 * 4 + 0), heap_ByteAddressBuffer(_1822).Load<uint>((_1826 + 1u) * 4 + 0), heap_ByteAddressBuffer(_1822).Load<uint>((_1826 + 2u) * 4 + 0)));
                            float _1838 = _1836.y;
                            float _1840 = _1802 * _1802;
                            float _1841 = _1840 + _1806;
                            float _1842 = _1805 * _1805;
                            float _1843 = _1842 + _1841;
                            float _1845 = sqrt(_1799) * _1836.x;
                            float _1847 = (-0.0f) - rsqrt(_1843);
                            float _1848 = asfloat(_1743);
                            float _1849 = (-0.0f) - _1848;
                            float _1850 = _1797 * _1847;
                            float _1851 = _1850 + _1849;
                            float _1852 = asfloat(_1742);
                            float _1853 = (-0.0f) - _1852;
                            float _1854 = _1802 * _1847;
                            float _1855 = _1854 + _1853;
                            float _1856 = asfloat(_1744);
                            float _1857 = (-0.0f) - _1856;
                            float _1858 = _1805 * _1847;
                            float _1859 = _1858 + _1857;
                            float _1861 = _1838 * _1851;
                            float _1862 = _1861 + _1848;
                            float _1863 = _1838 * _1855;
                            float _1864 = _1863 + _1852;
                            float _1865 = _1838 * _1859;
                            float _1866 = _1865 + _1856;
                            float _1867 = _1848 - _1862;
                            float _1868 = _1852 - _1864;
                            float _1869 = _1836.z * log2(clamp(_1845, 0.0f, 1.0f));
                            float _1870 = exp2(_1869);
                            float _1871 = _1867 * _1870;
                            float _1872 = _1871 + _1862;
                            float _1873 = _1856 - _1866;
                            float _1874 = _1868 * _1870;
                            float _1875 = _1874 + _1864;
                            float _1876 = _1872 * _1872;
                            float _1877 = _1873 * _1870;
                            float _1878 = _1877 + _1866;
                            float _1879 = _1875 * _1875;
                            float _1880 = _1879 + _1876;
                            float _1881 = _1878 * _1878;
                            float _1882 = _1881 + _1880;
                            float _1883 = rsqrt(_1882);
                            float _1884 = (-0.0f) - _833;
                            float _1885 = _1872 * _1883;
                            float _1886 = _1885 + _1884;
                            float _1887 = (-0.0f) - _835;
                            float _1888 = _1875 * _1883;
                            float _1889 = _1888 + _1887;
                            float _1891 = (-0.0f) - _831;
                            float _1892 = _1878 * _1883;
                            float _1893 = _1892 + _1891;
                            float _1894 = _1756 * _1886;
                            float _1895 = _1894 + _833;
                            float _1896 = _1756 * _1889;
                            float _1897 = _1896 + _835;
                            float _1898 = _1895 * _1895;
                            float _1899 = _1756 * _1893;
                            float _1900 = _1899 + _831;
                            float _1901 = _1897 * _1897;
                            float _1902 = _1901 + _1898;
                            float _1903 = _1900 * _1900;
                            float _1904 = _1903 + _1902;
                            float _1905 = rsqrt(_1904);
                            float _1907 = _1905 * _1897;
                            float _1909 = _1905 * _1895;
                            float _1911 = _1905 * _1900;
                            _1913 = asuint(_1905);
                            _1914 = asuint(_1889);
                            _1915 = 2053u | _894;
                            _1916 = asuint(_1907);
                            _1917 = asuint(_1909);
                            _1918 = asuint(_1911);
                        }
                        _36444 = _1913;
                        _36445 = asuint(_1775);
                        _36446 = 0u;
                        _36447 = _1738;
                        _36449 = asuint(asfloat(heap_ByteAddressBuffer(_1502).Load<uint>((min(((_1526 < _1511) ? 1500u : _1526), 2147483584u) >> 2u) * 4 + 0)));
                        _36450 = _1914;
                        _36451 = asuint(_1773);
                        _36452 = (uint(_1514) >> 6u) & 1u;
                        _36453 = _1915;
                        _36454 = _1246;
                        _36455 = _1916;
                        _36456 = _1917;
                        _36457 = _1918;
                        _36458 = asuint(_1771);
                    }
                    else
                    {
                        _36444 = _570;
                        _36445 = _1460;
                        _36446 = _830;
                        _36447 = _760;
                        _36449 = 0u;
                        _36450 = _558;
                        _36451 = _1261;
                        _36452 = 0u;
                        _36453 = _894;
                        _36454 = 0u;
                        _36455 = _836;
                        _36456 = _834;
                        _36457 = _832;
                        _36458 = _1259;
                    }
                    _1933 = _36444;
                    _1934 = _36445;
                    _1935 = _36446;
                    _1936 = _36447;
                    _1937 = 0u;
                    _1938 = _36449;
                    _1939 = _36450;
                    _1940 = _36451;
                    _1941 = _36452;
                    _1942 = _36453;
                    _1943 = _36454;
                    _1944 = _36455;
                    _1945 = _36456;
                    _1946 = _36457;
                    _1947 = _36458;
                }
                else
                {
                    _1933 = _570;
                    _1934 = _1460;
                    _1935 = _830;
                    _1936 = _760;
                    _1937 = _1490;
                    _1938 = _1463;
                    _1939 = _558;
                    _1940 = _1261;
                    _1941 = asuint(_1233);
                    _1942 = _1464;
                    _1943 = asuint(_1241);
                    _1944 = _1228;
                    _1945 = 0u;
                    _1946 = 0u;
                    _1947 = _1259;
                }
                uint _1998;
                uint _1999;
                uint _2000;
                uint _2001;
                uint _2002;
                uint _2003;
                uint _2004;
                uint _2005;
                uint _2006;
                uint _2007;
                uint _2008;
                uint _2009;
                uint _2010;
                if (_1493)
                {
                    _1998 = _1933;
                    _1999 = _1934;
                    _2000 = _1935;
                    _2001 = _1937;
                    _2002 = _1938;
                    _2003 = _1940;
                    _2004 = _1941;
                    _2005 = _1942;
                    _2006 = _1943;
                    _2007 = _1944;
                    _2008 = _1945;
                    _2009 = _1946;
                    _2010 = _1947;
                }
                else
                {
                    float _1948 = 255.0f * _567;
                    uint _1949 = 16u | _894;
                    uint _1950 = uint(_1948);
                    uint _1952 = 127u & _1950;
                    uint _1955 = (_1950 & 128u) | _1489;
                    bool _1956 = 0u != _1955;
                    float _1958 = 255.0f * asfloat(_1939);
                    uint _1963 = _1956 ? uint(asfloat(_1956 ? asuint(_1958) : _1955)) : _1955;
                    uint _1966 = _1956 ? ((_1963 >> 6u) & 1u) : 0u;
                    uint _36431;
                    uint _36432;
                    uint _36434;
                    uint _36435;
                    uint _36436;
                    uint _36437;
                    uint _36438;
                    uint _36439;
                    uint _36440;
                    uint _36441;
                    uint _36442;
                    uint _36443;
                    if (_1492)
                    {
                        float _1968 = asfloat(_1940) - _833;
                        float _1970 = asfloat(_1947) - _835;
                        float _1972 = asfloat(_1934) - _831;
                        float _1973 = asfloat(_1492 ? _1246 : 0u);
                        float _1974 = _1968 * _1973;
                        float _1975 = _1974 + _833;
                        float _1977 = _1970 * _1973;
                        float _1978 = _1977 + _835;
                        float _1979 = _1972 * _1973;
                        float _1980 = _1979 + _831;
                        float _1981 = _1975 * _1975;
                        float _1982 = _1978 * _1978;
                        float _1983 = _1982 + _1981;
                        float _1984 = _1980 * _1980;
                        float _1985 = _1984 + _1983;
                        float _1986 = rsqrt(_1985);
                        float _1987 = _1978 * _1986;
                        float _1989 = _1975 * _1986;
                        float _1991 = _1980 * _1986;
                        _36431 = asuint(_1975);
                        _36432 = asuint(_1991);
                        _36434 = _574;
                        _36435 = _1952;
                        _36436 = asuint(_1989);
                        _36437 = _1966;
                        _36438 = _1949;
                        _36439 = _1246;
                        _36440 = _836;
                        _36441 = _834;
                        _36442 = _832;
                        _36443 = asuint(_1987);
                    }
                    else
                    {
                        _36431 = _1963;
                        _36432 = _1934;
                        _36434 = _574;
                        _36435 = _1952;
                        _36436 = _1940;
                        _36437 = _1966;
                        _36438 = _1949;
                        _36439 = 0u;
                        _36440 = _836;
                        _36441 = _834;
                        _36442 = _832;
                        _36443 = _1947;
                    }
                    _1998 = _36431;
                    _1999 = _36432;
                    _2000 = 0u;
                    _2001 = _36434;
                    _2002 = _36435;
                    _2003 = _36436;
                    _2004 = _36437;
                    _2005 = _36438;
                    _2006 = _36439;
                    _2007 = _36440;
                    _2008 = _36441;
                    _2009 = _36442;
                    _2010 = _36443;
                }
                uint _2013 = (_2005 & 1024u) | _1489;
                uint _2048;
                uint _2049;
                uint _2050;
                uint _2051;
                uint _2052;
                uint _2053;
                if ((0u == _2004) || (0u == _2013))
                {
                    _2048 = _2013;
                    _2049 = _1998;
                    _2050 = _574;
                    _2051 = _2007;
                    _2052 = _2008;
                    _2053 = _2009;
                }
                else
                {
                    float _2018 = asfloat(_2008);
                    float _2019 = asfloat(_2003) - _2018;
                    float _2021 = asfloat(_2007);
                    float _2022 = asfloat(_2010) - _2021;
                    float _2023 = asfloat(_2006);
                    float _2024 = _2019 * _2023;
                    float _2025 = _2024 + _2018;
                    float _2027 = asfloat(_2009);
                    float _2028 = asfloat(_1999) - _2027;
                    float _2030 = _2022 * _2023;
                    float _2031 = _2030 + _2021;
                    float _2032 = _2025 * _2025;
                    float _2033 = _2028 * _2023;
                    float _2034 = _2033 + _2027;
                    float _2035 = _2031 * _2031;
                    float _2036 = _2035 + _2032;
                    float _2037 = _2034 * _2034;
                    float _2038 = _2037 + _2036;
                    float _2040 = rsqrt(_2038);
                    float _2042 = _2031 * _2040;
                    float _2044 = _2025 * _2040;
                    float _2046 = _2034 * _2040;
                    _2048 = asuint(_2028);
                    _2049 = asuint(_2038);
                    _2050 = asuint(_2040);
                    _2051 = asuint(_2042);
                    _2052 = asuint(_2044);
                    _2053 = asuint(_2046);
                }
                _36416 = _2048;
                _36417 = _2049;
                _36419 = _2050;
                _36421 = _2000;
                _36422 = _2053;
                _36423 = _1936;
                _36424 = _2051;
                _36425 = _2001;
                _36427 = _1489;
                _36428 = _2002;
                _36429 = _2005;
                _36430 = _2052;
            }
            _2066 = _36416;
            _2067 = _36417;
            _2068 = 0u;
            _2069 = _36419;
            _2070 = 1065353216u;
            _2071 = _36421;
            _2072 = _36422;
            _2073 = _36423;
            _2074 = _36424;
            _2075 = _36425;
            _2076 = 0u;
            _2077 = _36427;
            _2078 = _36428;
            _2079 = _36429;
            _2080 = _36430;
        }
        else
        {
            _2066 = _568;
            _2067 = _570;
            _2068 = _572;
            _2069 = _574;
            _2070 = asuint(_767);
            _2071 = _830;
            _2072 = _832;
            _2073 = _760;
            _2074 = _836;
            _2075 = _582;
            _2076 = asuint(_579);
            _2077 = _582;
            _2078 = asuint(_1021);
            _2079 = _894;
            _2080 = _834;
        }
        uint _2120;
        uint _2121;
        uint _2122;
        uint _2123;
        uint _2124;
        uint _2125;
        uint _2126;
        if (_1267)
        {
            _2120 = _2066;
            _2121 = _2067;
            _2122 = _2068;
            _2123 = _2070;
            _2124 = _2076;
            _2125 = _2077;
            _2126 = _2078;
        }
        else
        {
            float _2082 = asfloat(_2068) * 2.0f;
            float _2083 = _2082 + (-1.0f);
            float _2085 = asfloat(_2069) * 2.0f;
            float _2086 = _2085 + (-1.0f);
            float _2088 = 1.0f - abs(_2083);
            float _2091 = _2088 - abs(_2086);
            float _2093 = (-0.0f) - _2091;
            float _2099 = clamp(((asuint(_2093) & 2147483647u) == 0u) ? _2093 : max(_2093, _2093), 0.0f, 1.0f);
            float _2100 = (-0.0f) - _2099;
            float _2103 = _2086 + ((0.0f <= _2086) ? _2100 : _2099);
            float _2106 = _2083 + ((0.0f <= _2083) ? _2100 : _2099);
            float _2108 = _2103 * _2103;
            float _2109 = _2106 * _2106;
            float _2110 = _2109 + _2108;
            float _2111 = _2091 * _2091;
            float _2112 = _2111 + _2110;
            float _2113 = rsqrt(_2112);
            float _2114 = _2106 * _2113;
            float _2116 = _2103 * _2113;
            float _2118 = _2091 * _2113;
            _2120 = asuint(_2106);
            _2121 = asuint(_2103);
            _2122 = asuint(_2114);
            _2123 = asuint(_2118);
            _2124 = asuint(_2116);
            _2125 = asuint(_2091);
            _2126 = 0u;
        }
        bool _2128 = 5u == _1244;
        bool _2131 = _2128 || (0u == (128u & _2079));
        uint _17450;
        uint _17451;
        uint _17452;
        uint _17453;
        uint _17454;
        uint _17455;
        uint _17456;
        uint _17457;
        uint _17458;
        uint _17459;
        uint _17460;
        uint _17461;
        bool _35269;
        bool _36543;
        if ((_659 <= _431) || (_650 <= _552))
        {
            _17450 = _2120;
            _17451 = _2121;
            _17452 = _2122;
            _17453 = 0u;
            _17454 = 3296329728u;
            _17455 = 0u;
            _17456 = _2073;
            _17457 = 0u;
            _17458 = 0u;
            _17459 = 0u;
            _17460 = 0u;
            _17461 = 0u;
            _36543 = false;
            _35269 = true;
        }
        else
        {
            uint _2141 = asuint(asfloat(table_lists.Load<uint>((_245 >> 2u) * 4 + 0)));
            uint _2142 = min(_2141, 999999u);
            uint _2151 = asuint(asfloat(view_shifts.Load<uint>((min((min(_2141, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
            uint _2152 = _268 + 104u;
            float _2154 = _329 - _1155;
            float _2156 = _320 - _1162;
            float _2158 = _311 - _1151;
            uint _2160 = _2152 + _2151;
            uint _2169 = _2152 + 4u;
            uint _2170 = _2169 + _2151;
            uint _2178 = asuint(asfloat(heap_ByteAddressBuffer(_2142).Load<uint>((min(((_2170 < _2151) ? _2169 : _2170), 2147483584u) >> 2u) * 4 + 0)));
            uint _17424;
            uint _17425;
            uint _17426;
            uint _17427;
            uint _17428;
            uint _17429;
            uint _17430;
            uint _17431;
            uint _17432;
            uint _17433;
            uint _17434;
            bool _35271;
            bool _36542;
            if (((_2178 >> 21u) & 1u) == 0u)
            {
                _17424 = asuint(_2154);
                _17425 = asuint(_2156);
                _17426 = asuint(_2158);
                _17427 = 0u;
                _17428 = 3296329728u;
                _17429 = 1065353216u;
                _17430 = _2073;
                _17431 = 0u;
                _17432 = 0u;
                _17433 = 0u;
                _17434 = 0u;
                _36542 = false;
                _35271 = true;
            }
            else
            {
                uint _2186 = asuint(asfloat(table_lists.Load<uint>((_245 >> 2u) * 4 + 0)));
                uint _2187 = min(_2186, 999999u);
                uint _2196 = asuint(asfloat(view_shifts.Load<uint>((min((min(_2186, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                uint _2197 = _268 + 20u;
                uint _2198 = _2197 + _2196;
                uint _2206 = asuint(asfloat(heap_ByteAddressBuffer(_2187).Load<uint>((min(((_2198 < _2196) ? _2197 : _2198), 2147483584u) >> 2u) * 4 + 0)));
                uint _2207 = _2197 + 4u;
                uint _2208 = _2207 + _2196;
                uint _2216 = asuint(asfloat(heap_ByteAddressBuffer(_2187).Load<uint>((min(((_2208 < _2196) ? _2207 : _2208), 2147483584u) >> 2u) * 4 + 0)));
                uint _35786;
                uint _35793;
                uint _35800;
                uint _35807;
                uint _35814;
                uint _35821;
                uint _35828;
                uint _35835;
                uint _35842;
                uint _35849;
                uint _35856;
                bool _36541;
                bool _36562;
                if ((_2216 & 268435456u) == 0u)
                {
                    _35786 = 0u;
                    _35793 = 0u;
                    _35800 = 0u;
                    _35807 = 0u;
                    _35814 = 3296329728u;
                    _35821 = 1065353216u;
                    _35828 = _2073;
                    _35835 = 0u;
                    _35842 = 0u;
                    _35849 = 0u;
                    _35856 = 0u;
                    _36541 = false;
                    _36562 = true;
                }
                else
                {
                    uint _2229 = asuint(asfloat(table_lists.Load<uint>((min((((_110 + 320u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                    uint _2230 = min(_2229, 999999u);
                    uint _2239 = asuint(asfloat(view_shifts.Load<uint>((min((min(_2229, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                    uint _2244 = asuint(asfloat(table_lists.Load<uint>((_245 >> 2u) * 4 + 0)));
                    uint _2245 = min(_2244, 999999u);
                    uint _2254 = asuint(asfloat(view_shifts.Load<uint>((min((min(_2244, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                    uint _2255 = _268 + 32u;
                    uint _2256 = _268 + 96u;
                    uint _2258 = _268 + 140u;
                    float _2266 = 0.5f * _1139;
                    float _2269 = 0.004999999888241291046142578125f * _2266;
                    float _2271 = _2269 + 0.0f;
                    uint _2275 = _2255 + _2254;
                    uint _2283 = asuint(asfloat(heap_ByteAddressBuffer(_2245).Load<uint>((min(((_2275 < _2254) ? _2255 : _2275), 2147483584u) >> 2u) * 4 + 0)));
                    uint _2284 = _2255 + 4u;
                    uint _2285 = _2284 + _2254;
                    uint _2293 = asuint(asfloat(heap_ByteAddressBuffer(_2245).Load<uint>((min(((_2285 < _2254) ? _2284 : _2285), 2147483584u) >> 2u) * 4 + 0)));
                    uint _2294 = _2256 + _2254;
                    uint _2303 = _2258 + _2254;
                    uint _2325 = _268 + 128u;
                    uint _2342 = (_264 << 3u) | 4u;
                    uint _2343 = _2325 + _2254;
                    uint _2351 = asuint(asfloat(heap_ByteAddressBuffer(_2245).Load<uint>((min(((_2343 < _2254) ? _2325 : _2343), 2147483584u) >> 2u) * 4 + 0)));
                    uint _2355 = asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_110 + 1312u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(min(((((_378 << 13u) & 114688u) | (16256u & (uint(_796) << 7u))) | (127u & uint(_553))), 134217727u)).x);
                    uint _2356 = _2342 + _2239;
                    bool _2364 = 1u == (3u & _586);
                    uint _2365 = _2364 ? 0u : asuint(_2271);
                    float _2374 = 0.5f + float((_2355 >> 8u) & 255u);
                    float _2375 = 0.5f + float((_2355 >> 16u) & 255u);
                    float _2376 = 0.5f + float(_2355 & 255u);
                    float2 _2379 = spvUnpackHalf2x16(asuint(asfloat(heap_ByteAddressBuffer(_2142).Load<uint>((min(((_2160 < _2151) ? _2152 : _2160), 2147483584u) >> 2u) * 4 + 0))) & 65535u);
                    float _2380 = _2379.x;
                    float _2381 = 0.00390625f * _2374;
                    float _2383 = 0.00390625f * _2375;
                    float _2384 = 0.00390625f * _2376;
                    uint _2455;
                    if (65535u != _828)
                    {
                        uint _2395 = asuint(asfloat(table_lists.Load<uint>((min((((_110 + 1344u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                        uint _2396 = min(_2395, 999999u);
                        uint _2405 = asuint(asfloat(view_shifts.Load<uint>((min((min(_2395, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                        uint _2407 = (_828 * 48u) + 12u;
                        uint _2408 = _2407 + _2405;
                        uint _2426 = asuint(asfloat(table_lists.Load<uint>((min((((_110 + 224u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                        uint _2427 = min(_2426, 999999u);
                        uint _2436 = asuint(asfloat(view_shifts.Load<uint>((min((min(_2426, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                        uint _2439 = ((asuint(asfloat(heap_ByteAddressBuffer(_2396).Load<uint>((min(((_2408 < _2405) ? _2407 : _2408), 2147483584u) >> 2u) * 4 + 0))) >> 16u) * 32u) + 24u;
                        uint _2440 = _2439 + _2436;
                        float _2452 = 0.0039215688593685626983642578125f * float((asuint(asfloat(heap_ByteAddressBuffer(_2427).Load<uint>((min(((_2440 < _2436) ? _2439 : _2440), 2147483584u) >> 2u) * 4 + 0))) >> 24u) & 255u);
                        _2455 = asuint(_2452);
                    }
                    else
                    {
                        _2455 = 0u;
                    }
                    float _2457 = _1265 * asfloat(_2080);
                    float _2458 = asfloat(_2075);
                    float2 _2461 = spvUnpackHalf2x16(_2351 & 65535u);
                    float _2462 = _2461.x;
                    uint _2463 = asuint(_2462);
                    uint _2464 = ((_2293 << 5u) & 4292870144u) | (_2178 & 2097151u);
                    uint _2465 = ((((_2178 >> 23u) & 1u) != 0u) ? 2147483648u : 0u) | ((asuint(asfloat(heap_ByteAddressBuffer(_2245).Load<uint>((min(((_2303 < _2254) ? _2258 : _2303), 2147483584u) >> 2u) * 4 + 0))) >> 3u) & 2097151u);
                    float _2467 = _1264 * asfloat(_2074);
                    float _2468 = _2467 + _2457;
                    float2 _2470 = spvUnpackHalf2x16(_2293 & 65535u);
                    float _2471 = _2470.x;
                    float _2480 = (((1008981770u | _2463) & 2147483647u) == 0u) ? asfloat(1008981770u & _2463) : max(0.00999999977648258209228515625f, _2462);
                    float _2482 = _1266 * asfloat(_2072);
                    float _2483 = _2482 + _2468;
                    float _2484 = _2483 * _2483;
                    float _2487 = (-0.0f) - _2484;
                    float _2488 = _2487 * _2484;
                    float _2489 = _2488 + 1.0f;
                    float _2500 = asfloat(((0.0f < _2458) && ((0u == (3104u & _2079)) && (5u != _1244))) ? 1000593162u : 981668463u);
                    float _2501 = _2383 * _2500;
                    float _2502 = _2501 + _2500;
                    float _2503 = clamp(_2489, 0.0f, 1.0f) * _2502;
                    uint _2504 = asuint(_2503);
                    float _2512 = (((_2504 | _2365) & 2147483647u) == 0u) ? asfloat(_2504 & _2365) : max(_2503, asfloat(_2365));
                    float2 _2520 = spvUnpackHalf2x16((_2351 >> 16u) & 65535u);
                    float _2521 = _2520.x;
                    uint _2522 = asuint(_2521);
                    uint _2525 = 1028443341u | asuint(_2512);
                    float2 _2533 = spvUnpackHalf2x16((_2206 >> 16u) & 65535u);
                    float _2534 = _2533.x;
                    uint _2535 = asuint(_2534);
                    float _2538 = (((_2525 & 2147483647u) == 0u) ? asfloat(_2525) : min(0.0500000007450580596923828125f, _2512)) + asfloat(((1u == (1u & (_739 >> 7u))) ? _1251 : (_1251 && (75.0f < _1139))) ? 1042200658u : 0u);
                    uint _2539 = asuint(_2538);
                    float2 _2541 = spvUnpackHalf2x16(_2216 & 65535u);
                    float _2542 = _2541.x;
                    float2 _2544 = spvUnpackHalf2x16((_2283 >> 16u) & 65535u);
                    float _2545 = _2544.x;
                    float _2552 = (((1008981770u | _2522) & 2147483647u) == 0u) ? asfloat(1008981770u & _2522) : max(0.00999999977648258209228515625f, _2521);
                    uint _2553 = _2216 >> 30u;
                    float _2563 = (((_2539 | _2455) & 2147483647u) == 0u) ? asfloat(_2539 & _2455) : max(_2538, asfloat(_2455));
                    uint _2564 = asuint(_2563);
                    float _2565 = _2534 * _2534;
                    float2 _2567 = spvUnpackHalf2x16(_2206 & 65535u);
                    float _2568 = _2567.x;
                    float _2569 = asfloat(_2131 ? _2074 : _2122);
                    float _2570 = _2569 * _2563;
                    float _2571 = _2570 + _1152;
                    uint _2572 = asuint(_2571);
                    float _2573 = asfloat(_2131 ? _2080 : _2124);
                    float _2574 = _2573 * _2563;
                    float _2575 = _2574 + _1163;
                    uint _2576 = asuint(_2575);
                    float _2577 = _2568 * _2568;
                    float _2578 = _2577 + _2565;
                    float _2579 = asfloat(_2131 ? _2072 : _2123);
                    float _2580 = _2579 * _2563;
                    float _2581 = _2580 + _1156;
                    uint _2582 = asuint(_2581);
                    float _2583 = _2542 * _2542;
                    float _2584 = _2583 + _2578;
                    float _2585 = rsqrt(_2584);
                    float _2586 = _2545 * _2545;
                    float _2587 = _2568 * _2585;
                    float2 _2589 = spvUnpackHalf2x16(_2283 & 65535u);
                    float _2590 = _2589.x;
                    float _2591 = _2542 * _2585;
                    float _2592 = _2590 * _2590;
                    float _2593 = _2592 + _2586;
                    float _2594 = _2471 * _2471;
                    float _2595 = _2594 + _2593;
                    float _2596 = rsqrt(_2595);
                    float _2597 = _2471 * _2596;
                    float _2598 = _2545 * _2596;
                    float _2599 = _2590 * _2596;
                    float _2600 = _2534 * _2585;
                    float _2601 = _2587 * _2597;
                    float _2602 = _2591 * _2598;
                    float _2603 = _2600 * _2599;
                    float _2604 = (-0.0f) - _2601;
                    float _2605 = _2591 * _2599;
                    float _2606 = _2605 + _2604;
                    float _2607 = (-0.0f) - _2602;
                    float _2608 = _2600 * _2597;
                    float _2609 = _2608 + _2607;
                    float _2610 = (-0.0f) - _2603;
                    float _2611 = _2587 * _2598;
                    float _2612 = _2611 + _2610;
                    uint _3046;
                    uint _3047;
                    uint _3048;
                    if (_2553 != 0u)
                    {
                        uint _36409;
                        uint _36412;
                        uint _36415;
                        if (_2553 != 3u)
                        {
                            uint _36408;
                            uint _36411;
                            uint _36414;
                            if (_2553 != 1u)
                            {
                                uint _36407;
                                uint _36410;
                                uint _36413;
                                if (_2553 != 2u)
                                {
                                    _36407 = 0u;
                                    _36410 = 0u;
                                    _36413 = 0u;
                                }
                                else
                                {
                                    float _2891 = 0.5f * _2552;
                                    float _2892 = (-0.0f) - _2891;
                                    float _2893 = _2892 * _2600;
                                    float _2894 = _2893 + _320;
                                    float _2895 = _2892 * _2587;
                                    float _2896 = _2895 + _311;
                                    float _2897 = _2892 * _2591;
                                    float _2898 = _2897 + _329;
                                    float _2899 = _2894 - _2575;
                                    float _2901 = _2896 - _2571;
                                    float _2902 = _2898 - _2581;
                                    float _2903 = _2899 * _2899;
                                    float _2904 = _2600 * _2899;
                                    float _2905 = _2901 * _2901;
                                    float _2906 = _2905 + _2903;
                                    float _2907 = _2587 * _2901;
                                    float _2908 = _2907 + _2904;
                                    float _2909 = _2902 * _2902;
                                    float _2910 = _2909 + _2906;
                                    float _2911 = _2591 * _2902;
                                    float _2912 = _2911 + _2908;
                                    float _2913 = (-0.0f) - _2912;
                                    float _2914 = _2913 * _2912;
                                    float _2915 = _2914 + _2910;
                                    float _2916 = _2552 + _2912;
                                    float _2918 = rsqrt(_2915);
                                    float _2919 = _2916 * _2916;
                                    float _2920 = _2919 + _2915;
                                    float _2921 = _2912 * rsqrt(_2910);
                                    float _2923 = (-0.0f) - _2921;
                                    float _2924 = _2916 * rsqrt(_2920);
                                    float _2925 = _2924 + _2923;
                                    float _2926 = (-0.0f) - _2587;
                                    float _2927 = _2926 * _2912;
                                    float _2928 = _2927 + _2901;
                                    float _2929 = _2384 * _2925;
                                    float _2930 = _2929 + _2921;
                                    float _2931 = (-0.0f) - _2600;
                                    float _2932 = _2931 * _2912;
                                    float _2933 = _2932 + _2899;
                                    float _2934 = (-0.0f) - _2591;
                                    float _2935 = _2934 * _2912;
                                    float _2936 = _2935 + _2902;
                                    float _2937 = _2918 * _2928;
                                    float _2938 = (-0.0f) - _2930;
                                    float _2939 = _2938 * _2930;
                                    float _2940 = _2939 + 1.0f;
                                    float _2941 = _2918 * _2933;
                                    float _2942 = _2600 * _2930;
                                    float _2943 = _2587 * _2930;
                                    float _2944 = _2918 * _2936;
                                    float _2945 = sqrt(_2940);
                                    float _2946 = _2591 * _2930;
                                    float _2947 = _2941 * _2945;
                                    float _2948 = _2947 + _2942;
                                    float _2949 = _2937 * _2945;
                                    float _2950 = _2949 + _2943;
                                    float _2951 = _2944 * _2945;
                                    float _2952 = _2951 + _2946;
                                    float _2953 = _2948 * _2600;
                                    float _2954 = (-0.0f) - _2950;
                                    float _2955 = (-0.0f) - _2953;
                                    float _2956 = _2954 * _2587;
                                    float _2957 = _2956 + _2955;
                                    float _2958 = (-0.0f) - _2952;
                                    float _2959 = _2591 * _2958;
                                    float _2960 = _2959 + _2957;
                                    float _2961 = (-0.0f) - _2948;
                                    float _2962 = _2931 * _2960;
                                    float _2963 = _2962 + _2961;
                                    float _2964 = _2926 * _2960;
                                    float _2965 = _2964 + _2954;
                                    float _2966 = _2934 * _2960;
                                    float _2967 = _2966 + _2958;
                                    float _2968 = _2963 * _2963;
                                    float _2969 = _2965 * _2965;
                                    float _2970 = _2969 + _2968;
                                    float _2971 = _2967 * _2967;
                                    float _2972 = _2971 + _2970;
                                    float _2974 = rsqrt(_2972);
                                    float _2975 = _2974 * _2963;
                                    float _2976 = _2974 * _2965;
                                    float _2977 = _2974 * _2967;
                                    float _2978 = _2975 * _2948;
                                    float _2979 = _2976 * _2950;
                                    float _2980 = _2979 + _2978;
                                    float _2981 = _2977 * _2952;
                                    float _2982 = _2981 + _2980;
                                    bool _2984 = 9.9999997473787516355514526367188e-05f < abs(_2982);
                                    uint _3001;
                                    uint _3002;
                                    if (_2984)
                                    {
                                        float _2985 = _2480 * _2975;
                                        float _2986 = _2985 + _2899;
                                        float _2987 = _2480 * _2976;
                                        float _2988 = _2987 + _2901;
                                        float _2989 = _2480 * _2977;
                                        float _2990 = _2989 + _2902;
                                        float _2991 = _2986 * _2975;
                                        float _2992 = 1.0f / _2982;
                                        float _2993 = _2988 * _2976;
                                        float _2994 = _2993 + _2991;
                                        float _2995 = _2990 * _2977;
                                        float _2996 = _2995 + _2994;
                                        float _2997 = _2996 * _2992;
                                        _3001 = uint(!(0.0f <= _2997));
                                        _3002 = asuint(_2997);
                                    }
                                    else
                                    {
                                        _3001 = asuint(_2899);
                                        _3002 = asuint(_2972);
                                    }
                                    float _3007 = _2591 * _2950;
                                    float _3008 = _2600 * _2952;
                                    float _3009 = _2587 * _2948;
                                    float _3010 = _2381 * 2.0f;
                                    float _3011 = _3010 + (-1.0f);
                                    float _3012 = (-0.0f) - _3007;
                                    float _3013 = _2587 * _2952;
                                    float _3014 = _3013 + _3012;
                                    float _3015 = (-0.0f) - _3008;
                                    float _3016 = _2591 * _2948;
                                    float _3017 = _3016 + _3015;
                                    float _3018 = (-0.0f) - _3009;
                                    float _3019 = _2600 * _2950;
                                    float _3020 = _3019 + _3018;
                                    float _3021 = _3014 * _3014;
                                    float _3022 = _3017 * _3017;
                                    float _3023 = _3022 + _3021;
                                    float _3024 = _3020 * _3020;
                                    float _3025 = _3024 + _3023;
                                    float _3026 = rsqrt(_3025);
                                    float _3027 = _3017 * _3026;
                                    float _3028 = _3014 * _3026;
                                    float _3029 = _3020 * _3026;
                                    float _3030 = _3011 * _3027;
                                    float _3031 = _3011 * _3028;
                                    float _3032 = _3011 * _3029;
                                    float _3033 = _2480 * _3030;
                                    float _3034 = _2480 * _3031;
                                    float _3035 = _2480 * _3032;
                                    float _3036 = asfloat((0u != ((!_2984) ? 1u : _3001)) ? 3212836864u : _3002);
                                    float _3037 = _2950 * _3036;
                                    float _3038 = _3037 + _3033;
                                    float _3040 = _2948 * _3036;
                                    float _3041 = _3040 + _3034;
                                    float _3043 = _2952 * _3036;
                                    float _3044 = _3043 + _3035;
                                    _36407 = asuint(_3044);
                                    _36410 = asuint(_3041);
                                    _36413 = asuint(_3038);
                                }
                                _36408 = _36407;
                                _36411 = _36410;
                                _36414 = _36413;
                            }
                            else
                            {
                                float _2814 = _2384 * 2.0f;
                                float _2815 = _2814 + (-1.0f);
                                uint _2816 = asuint(_2815);
                                float _2817 = _2381 * 2.0f;
                                float _2818 = _2817 + (-1.0f);
                                bool _2822 = abs(_2815) > abs(_2818);
                                float _2823 = 1.0f / _2815;
                                float _2827 = _2818 * asfloat(_2822 ? asuint(_2823) : _2535);
                                uint _2829 = _2822 ? asuint(_2827) : asuint(_2818);
                                float _2830 = asfloat(_2829);
                                float _2831 = 0.785398185253143310546875f * _2830;
                                uint _2833 = _2822 ? asuint(_2831) : _2535;
                                bool _2834 = !_2822;
                                float _2835 = 1.0f / _2830;
                                float _2839 = _2815 * asfloat(_2834 ? asuint(_2835) : _2833);
                                float _2843 = asfloat(_2834 ? asuint(_2839) : _2816) * (-0.785398185253143310546875f);
                                float _2844 = _2843 + 1.57079637050628662109375f;
                                float _2848 = asfloat(_2834 ? asuint(_2844) : _2833);
                                float _2849 = 0.15915493667125701904296875f * _2848;
                                float _2851 = (-0.0f) - trunc(_2849);
                                float _2852 = _2848 * 0.15915493667125701904296875f;
                                float _2853 = _2852 + _2851;
                                float _2855 = _2853 - round(_2853);
                                float _2857 = (_2853 == 0.0f) ? _2853 : _2855;
                                float _2858 = _2857 * 6.283185482025146484375f;
                                float _2860 = abs(_2857);
                                float _2866 = asfloat(_2834 ? _2829 : _2816);
                                float _2867 = _2866 * ((_2860 == 0.5f) ? 0.0f : sin(_2858));
                                float _2868 = _2866 * ((_2860 == 0.25f) ? 0.0f : cos(_2858));
                                float _2869 = _2609 * _2867;
                                float _2870 = _2606 * _2867;
                                float _2871 = _2612 * _2867;
                                float _2872 = _2599 * _2868;
                                float _2873 = _2872 + _2869;
                                float _2874 = _2598 * _2868;
                                float _2875 = _2874 + _2870;
                                float _2876 = _2597 * _2868;
                                float _2877 = _2876 + _2871;
                                float _2878 = _2480 * _2873;
                                float _2879 = _2878 + _311;
                                float _2880 = _2480 * _2875;
                                float _2881 = _2880 + _320;
                                float _2882 = _2480 * _2877;
                                float _2883 = _2882 + _329;
                                float _2884 = _2879 - _2571;
                                float _2886 = _2881 - _2575;
                                float _2888 = _2883 - _2581;
                                _36408 = asuint(_2888);
                                _36411 = asuint(_2886);
                                _36414 = asuint(_2884);
                            }
                            _36409 = _36408;
                            _36412 = _36411;
                            _36415 = _36414;
                        }
                        else
                        {
                            float _2785 = _2384 * 2.0f;
                            float _2786 = _2785 + (-1.0f);
                            float _2787 = _2381 * 2.0f;
                            float _2788 = _2787 + (-1.0f);
                            float _2789 = _2786 * _2599;
                            float _2790 = _2786 * _2598;
                            float _2791 = _2786 * _2597;
                            float _2792 = _2788 * _2609;
                            float _2793 = _2788 * _2606;
                            float _2794 = _2480 * _2789;
                            float _2795 = _2794 + _311;
                            float _2796 = _2480 * _2790;
                            float _2797 = _2796 + _320;
                            float _2798 = _2788 * _2612;
                            float _2799 = _2480 * _2791;
                            float _2800 = _2799 + _329;
                            float _2801 = _2552 * _2792;
                            float _2802 = _2801 + _2795;
                            float _2803 = _2552 * _2793;
                            float _2804 = _2803 + _2797;
                            float _2805 = _2552 * _2798;
                            float _2806 = _2805 + _2800;
                            float _2807 = _2802 - _2571;
                            float _2809 = _2804 - _2575;
                            float _2811 = _2806 - _2581;
                            _36409 = asuint(_2811);
                            _36412 = asuint(_2809);
                            _36415 = asuint(_2807);
                        }
                        _3046 = _36409;
                        _3047 = _36412;
                        _3048 = _36415;
                    }
                    else
                    {
                        float _2613 = _320 - _2575;
                        float _2614 = _311 - _2571;
                        float _2615 = _329 - _2581;
                        float _2616 = _2480 * _2480;
                        float _2617 = _2613 * _2613;
                        float _2618 = _2614 * _2614;
                        float _2619 = _2618 + _2617;
                        float _2620 = _2615 * _2615;
                        float _2621 = _2620 + _2619;
                        uint _2622 = asuint(_2621);
                        float _2623 = sqrt(_2621);
                        float _2633 = 1.0f / ((((953267991u | _2622) & 2147483647u) == 0u) ? asfloat(953267991u & _2622) : max(9.9999997473787516355514526367188e-05f, _2621));
                        float _2634 = 1.0f / _2623;
                        float _2635 = _2615 * _2634;
                        float _2636 = _2614 * _2634;
                        float _2637 = _2613 * _2634;
                        bool _2639 = 0.9900000095367431640625f > abs(_2635);
                        float _2641 = (-0.0f) * _2636;
                        float _2644 = asfloat(_2639 ? 0u : 1065353216u);
                        float _2645 = _2635 * _2644;
                        float _2646 = asfloat(_2639 ? 1065353216u : 0u);
                        float _2647 = _2637 * _2646;
                        float _2648 = _2637 * _2644;
                        float _2649 = _2648 + _2641;
                        float _2650 = (-0.0f) - _2645;
                        float _2651 = _2636 * _2646;
                        float _2652 = _2651 + _2650;
                        float _2653 = (-0.0f) - _2647;
                        float _2654 = _2635 * 0.0f;
                        float _2655 = _2654 + _2653;
                        float _2656 = _2652 * _2652;
                        float _2657 = _2655 * _2655;
                        float _2658 = _2657 + _2656;
                        float _2659 = _2649 * _2649;
                        float _2660 = _2659 + _2658;
                        float _2661 = rsqrt(_2660);
                        float _2662 = _2616 * _2633;
                        float _2663 = sqrt(_2662);
                        float _2664 = _2381 * 2.0f;
                        float _2665 = _2664 + (-1.0f);
                        float _2667 = _2661 * _2655;
                        float _2668 = _2661 * _2649;
                        float _2669 = _2661 * _2652;
                        float _2670 = _2384 * 2.0f;
                        float _2671 = _2670 + (-1.0f);
                        uint _2672 = asuint(_2671);
                        float _2673 = _2637 * _2667;
                        float _2674 = _2636 * _2668;
                        uint _2675 = asuint(_2674);
                        float _2676 = _2635 * _2669;
                        float _2677 = (-0.0f) - _2673;
                        float _2678 = _2636 * _2669;
                        float _2679 = _2678 + _2677;
                        float _2680 = (-0.0f) - _2674;
                        float _2681 = _2635 * _2667;
                        float _2682 = _2681 + _2680;
                        float _2683 = (-0.0f) - _2676;
                        float _2684 = _2637 * _2668;
                        float _2685 = _2684 + _2683;
                        bool _2688 = abs(_2671) > abs(_2665);
                        float _2689 = 1.0f / _2671;
                        float _2693 = _2665 * asfloat(_2688 ? asuint(_2689) : _2675);
                        uint _2695 = _2688 ? asuint(_2693) : asuint(_2665);
                        float _2696 = asfloat(_2695);
                        float _2697 = 0.785398185253143310546875f * _2696;
                        uint _2700 = _2688 ? asuint(_2697) : _2675;
                        bool _2701 = !_2688;
                        float _2702 = 1.0f / _2696;
                        float _2706 = _2671 * asfloat(_2701 ? asuint(_2702) : _2700);
                        float _2710 = asfloat(_2701 ? asuint(_2706) : _2672) * (-0.785398185253143310546875f);
                        float _2712 = _2710 + 1.57079637050628662109375f;
                        float _2717 = asfloat(_2701 ? asuint(_2712) : _2700);
                        float _2718 = 0.15915493667125701904296875f * _2717;
                        float _2721 = (-0.0f) - trunc(_2718);
                        float _2722 = _2717 * 0.15915493667125701904296875f;
                        float _2723 = _2722 + _2721;
                        float _2725 = _2723 - round(_2723);
                        float _2727 = (_2723 == 0.0f) ? _2723 : _2725;
                        float _2728 = _2727 * 6.283185482025146484375f;
                        float _2731 = abs(_2727);
                        float _2738 = asfloat(_2701 ? _2695 : _2672);
                        float _2739 = _2738 * ((_2731 == 0.5f) ? 0.0f : sin(_2728));
                        float _2740 = _2738 * ((_2731 == 0.25f) ? 0.0f : cos(_2728));
                        float _2741 = _2663 * _2739;
                        float _2742 = _2663 * _2740;
                        float _2743 = _2741 * _2741;
                        float _2744 = _2742 * _2742;
                        float _2745 = _2744 + _2743;
                        float _2746 = 1.0f - _2745;
                        float _2747 = sqrt(_2746);
                        float _2748 = _2637 * _2747;
                        float _2749 = _2636 * _2747;
                        float _2750 = _2635 * _2747;
                        float _2751 = _2669 * _2742;
                        float _2752 = _2751 + _2748;
                        float _2753 = _2667 * _2742;
                        float _2754 = _2753 + _2749;
                        float _2755 = _2668 * _2742;
                        float _2756 = _2755 + _2750;
                        float _2757 = _2682 * _2741;
                        float _2758 = _2757 + _2752;
                        float _2759 = _2685 * _2741;
                        float _2760 = _2759 + _2754;
                        float _2761 = _2679 * _2741;
                        float _2762 = _2761 + _2756;
                        float _2763 = _2758 * _2637;
                        float _2764 = _2760 * _2636;
                        float _2765 = _2764 + _2763;
                        float _2766 = _2762 * _2635;
                        float _2767 = _2766 + _2765;
                        uint _2768 = asuint(_2767);
                        float _2776 = 1.0f / ((((953267991u | _2768) & 2147483647u) == 0u) ? asfloat(953267991u & _2768) : max(9.9999997473787516355514526367188e-05f, _2767));
                        float _2777 = _2623 * _2776;
                        float _2778 = _2760 * _2777;
                        float _2780 = _2758 * _2777;
                        float _2782 = _2762 * _2777;
                        _3046 = asuint(_2782);
                        _3047 = asuint(_2780);
                        _3048 = asuint(_2778);
                    }
                    float _3049 = _320 - _1163;
                    float _3050 = _311 - _1152;
                    float _3051 = _329 - _1156;
                    float _3052 = asfloat(_3047);
                    float _3053 = _3052 * _3052;
                    float _3055 = abs(asfloat(_2071));
                    uint _3058 = asuint(_3055) | asuint(_800);
                    float _3063 = _3049 * _3049;
                    float _3070 = (((_2463 | _2522) & 2147483647u) == 0u) ? asfloat(_2463 & _2522) : max(_2462, _2521);
                    uint _3072 = asuint(_3070);
                    float _3080 = asfloat(_3048);
                    float _3081 = _3080 * _3080;
                    float _3082 = _3081 + _3053;
                    float _3083 = 3.0f * (((_3058 & 2147483647u) == 0u) ? asfloat(_3058) : min(_3055, _800));
                    float _3086 = _3050 * _3050;
                    float _3087 = _3086 + _3063;
                    float _3089 = asfloat(_3046);
                    float _3090 = _3089 * _3089;
                    float _3091 = _3090 + _3082;
                    uint _3092 = asuint(_3091);
                    float _3093 = _3051 * _3051;
                    float _3094 = _3093 + _3087;
                    float _3095 = rsqrt(_3091);
                    float _3097 = sqrt(_3091);
                    float _3098 = 0.001000000047497451305389404296875f * _2383;
                    float _3100 = _3098 + 0.001000000047497451305389404296875f;
                    float _3101 = _3052 * _3095;
                    uint _3102 = asuint(_3101);
                    float _3103 = _3089 * _3095;
                    uint _3104 = asuint(_3103);
                    float _3105 = 1.0f / sqrt(_3094);
                    float _3107 = _3080 * _3095;
                    uint _3108 = asuint(_3107);
                    float _3109 = ((((_3072 | 953267991u) & 2147483647u) == 0u) ? asfloat(_3072 & 953267991u) : max(_3070, 9.9999997473787516355514526367188e-05f)) * _3105;
                    uint _3261;
                    uint _3262;
                    uint _3263;
                    uint _3264;
                    if (_2128 || (!(0.0f < _2458)))
                    {
                        _3261 = _2572;
                        _3262 = _2576;
                        _3263 = _2582;
                        _3264 = _2564;
                    }
                    else
                    {
                        float _3111 = _2573 * _3101;
                        float _3112 = _2569 * _3107;
                        float _3113 = _3112 + _3111;
                        float _3114 = _2579 * _3103;
                        float _3115 = _3114 + _3113;
                        uint _36400;
                        uint _36402;
                        uint _36404;
                        uint _36406;
                        if (0.0f > _3115)
                        {
                            uint _3183;
                            if (0u == _1244)
                            {
                                uint _3126 = asuint(asfloat(table_lists.Load<uint>((min((((_110 + 1344u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                uint _3127 = min(_3126, 999999u);
                                uint _3136 = asuint(asfloat(view_shifts.Load<uint>((min((min(_3126, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                uint _3138 = (_828 * 48u) + 12u;
                                uint _3139 = _3138 + _3136;
                                uint _3156 = asuint(asfloat(table_lists.Load<uint>((min((((_110 + 224u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                uint _3157 = min(_3156, 999999u);
                                uint _3166 = asuint(asfloat(view_shifts.Load<uint>((min((min(_3156, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                uint _3169 = ((asuint(asfloat(heap_ByteAddressBuffer(_3127).Load<uint>((min(((_3139 < _3136) ? _3138 : _3139), 2147483584u) >> 2u) * 4 + 0))) >> 16u) * 32u) + 24u;
                                uint _3170 = _3169 + _3166;
                                _3183 = (1u == (1u & (asuint(asfloat(heap_ByteAddressBuffer(_3157).Load<uint>((min(((_3170 < _3166) ? _3169 : _3170), 2147483584u) >> 2u) * 4 + 0))) >> 20u))) ? 4294967295u : 0u;
                            }
                            else
                            {
                                _3183 = 0u;
                            }
                            uint _36399;
                            uint _36401;
                            uint _36403;
                            uint _36405;
                            if (4294967295u == _3183)
                            {
                                _36399 = _2572;
                                _36401 = _2576;
                                _36403 = _2582;
                                _36405 = _2564;
                            }
                            else
                            {
                                uint _3245;
                                if (0u != _2126)
                                {
                                    uint _3198 = asuint(asfloat(table_lists.Load<uint>((min((((_110 + 1440u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                    uint _3199 = min(_3198, 999999u);
                                    uint _3208 = asuint(asfloat(view_shifts.Load<uint>((min((min(_3198, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                    float _3209 = 1.0f - _2458;
                                    uint _3211 = _2126 * 48u;
                                    uint _3212 = _3211 + 36u;
                                    uint _3213 = _3212 + _3208;
                                    uint _3221 = _3211 + 40u;
                                    uint _3222 = _3221 + _3208;
                                    float _3229 = asfloat(heap_ByteAddressBuffer(_3199).Load<uint>((min(((_3222 < _3208) ? _3221 : _3222), 2147483584u) >> 2u) * 4 + 0));
                                    uint _3230 = _3211 + 44u;
                                    uint _3231 = _3230 + _3208;
                                    float _3239 = asfloat(heap_ByteAddressBuffer(_3199).Load<uint>((min(((_3213 < _3208) ? _3212 : _3213), 2147483584u) >> 2u) * 4 + 0)) * log2(_3209);
                                    float _3240 = asfloat(heap_ByteAddressBuffer(_3199).Load<uint>((min(((_3231 < _3208) ? _3230 : _3231), 2147483584u) >> 2u) * 4 + 0)) - _3229;
                                    float _3242 = exp2(_3239) * _3240;
                                    float _3243 = _3242 + _3229;
                                    _3245 = asuint(_3243);
                                }
                                else
                                {
                                    _3245 = _2364 ? 1022739087u : 1036831949u;
                                }
                                float _3246 = (-0.0f) - _2569;
                                float _3247 = asfloat(_3245);
                                float _3248 = _3246 * _3247;
                                float _3249 = _3248 + _1152;
                                float _3251 = (-0.0f) - _2573;
                                float _3252 = _3251 * _3247;
                                float _3253 = _3252 + _1163;
                                float _3255 = (-0.0f) - _2579;
                                float _3256 = _3255 * _3247;
                                float _3257 = _3256 + _1156;
                                float _3259 = 0.0f - _3247;
                                _36399 = asuint(_3249);
                                _36401 = asuint(_3253);
                                _36403 = asuint(_3257);
                                _36405 = asuint(_3259);
                            }
                            _36400 = _36399;
                            _36402 = _36401;
                            _36404 = _36403;
                            _36406 = _36405;
                        }
                        else
                        {
                            _36400 = _2572;
                            _36402 = _2576;
                            _36404 = _2582;
                            _36406 = _2564;
                        }
                        _3261 = _36400;
                        _3262 = _36402;
                        _3263 = _36404;
                        _3264 = _36406;
                    }
                    float _3265 = _3097 - _2380;
                    float _3270 = _3265 - asfloat(heap_ByteAddressBuffer(_2230).Load<uint>((min(((_2356 < _2239) ? _2342 : _2356), 2147483584u) >> 2u) * 4 + 0));
                    uint _3301;
                    if ((_2216 & 3221225472u) != 1073741824u)
                    {
                        _3301 = 0u;
                    }
                    else
                    {
                        uint _3275 = asuint(asfloat(table_lists.Load<uint>((_245 >> 2u) * 4 + 0)));
                        uint _3276 = min(_3275, 999999u);
                        uint _3285 = asuint(asfloat(view_shifts.Load<uint>((min((min(_3275, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                        uint _3286 = _268 + 64u;
                        uint _3287 = _3286 + _3285;
                        float _3299 = 0.0039215688593685626983642578125f * float((asuint(asfloat(heap_ByteAddressBuffer(_3276).Load<uint>((min(((_3287 < _3285) ? _3286 : _3287), 2147483584u) >> 2u) * 4 + 0))) >> 24u) & 255u);
                        _3301 = asuint(_3299);
                    }
                    float _3302 = _3101 * _2573;
                    float _3304 = _3270 - asfloat(_3301);
                    float _3306 = _3100 + asfloat((6u != _822) ? asuint(_3083) : 0u);
                    uint _3307 = asuint(_3306);
                    float _3309 = _3107 * _2569;
                    float _3310 = _3309 + _3302;
                    float _3311 = _3097 - _3306;
                    float _3312 = _3103 * _2579;
                    float _3313 = _3312 + _3310;
                    float _3314 = _3311 - _2380;
                    float _3317 = (-0.0f) - asfloat(_3264);
                    float _3318 = abs(_3313) * _3317;
                    float _3319 = _3318 + _3304;
                    uint _3320 = asuint(_3319);
                    uint _3328 = asuint((((_3320 | _3307) & 2147483647u) == 0u) ? asfloat(_3320 & _3307) : max(_3319, _3306));
                    uint _17343;
                    uint _17344;
                    uint _17345;
                    uint _17346;
                    uint _17347;
                    uint _17348;
                    uint _17349;
                    uint _17350;
                    uint _17351;
                    uint _17352;
                    bool _35275;
                    uint _35784;
                    uint _35791;
                    uint _35798;
                    uint _35805;
                    uint _35812;
                    uint _35819;
                    uint _35826;
                    uint _35833;
                    uint _35840;
                    uint _35847;
                    uint _35854;
                    uint _35867;
                    uint _35878;
                    uint _35889;
                    uint _35900;
                    uint _35911;
                    uint _35922;
                    uint _35933;
                    bool _36540;
                    bool _36560;
                    bool _36573;
                    if ((asuint(asfloat(heap_ByteAddressBuffer(_2245).Load<uint>((min(((_2294 < _2254) ? _2256 : _2294), 2147483584u) >> 2u) * 4 + 0))) & 16777215u) == 0u)
                    {
                        // site 2: trace 1, the fixed copy (console view 0x12E8, used at 0x4918; root load 0x4958, root skip 0x7850,
                        // E 0x49D8, X 0x7868), replaced by a host ray query (trace_shadow_rays.hlsli) on the pass's fixed view, t248
                        // (structure view 0, .views); its result in the registers the code after X reads.
                        ShadowRaysPass _rp2;
                        _rp2.records = min(asuint(asfloat(table_lists.Load<uint>((min((((_110 + 640u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
                        _rp2.palette = min(asuint(asfloat(table_lists.Load<uint>((min((((_110 + 448u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
                        _rp2.key52 = _2464;
                        _rp2.key53 = _2465;
                        _rp2.lod_scale = _3109;
                        _rp2.zero_term = float3(asfloat(_3261), asfloat(_3262), asfloat(_3263));
                        ShadowRaysHit _rh2 = shadow_rays_trace(scene0, float3(asfloat(_3261), asfloat(_3262), asfloat(_3263)), _3306, float3(_3107, _3101, _3103), asfloat(_3328), _rp2, _72);
                        uint _16457 = _rh2.kind;         // hit kind (v14): 0 at E, the commit's kind
                        uint _16458 = asuint(_rh2.t);    // t, else t max
                        uint _16459 = asuint(_rh2.j);    // J
                        uint _16460 = asuint(_rh2.i);    // I
                        // The committed triangle and instance pointers: after X only tested (!= 0, the kind & 4) and used as the
                        // addresses of the structure reads, which are the committed getters below.
                        uint _16461 = _rh2.hit ? 1u : 0u;
                        uint _16462 = _rh2.hit ? 1u : 0u;
                        // The pass count, which X counts as a hit when > 0xFFFE: the candidate loop's
                        // (trace_shadow_rays.hlsli, shadow_rays_trace_at).
                        uint _16463 = _rh2.count;
                        // Registers the body writes and the walk carries between candidates: after X they reach only the initial
                        // values of trace 2's walks, which are gone; they keep the value the root skip leaves in them.
                        uint _16464 = 0u;
                        uint _16465 = 0u;
                        bool _35277 = true;   // the walk's normal exit
                        bool _36539 = false;  // the translator's loop guard: not tripped
                        uint _35783;
                        uint _35790;
                        uint _35797;
                        uint _35804;
                        uint _35811;
                        uint _35818;
                        uint _35825;
                        uint _35832;
                        uint _35839;
                        uint _35846;
                        uint _35853;
                        uint _35866;
                        uint _35877;
                        uint _35888;
                        uint _35899;
                        uint _35910;
                        uint _35921;
                        uint _35932;
                        uint _35943;
                        uint _35953;
                        uint _35963;
                        uint _35973;
                        uint _35983;
                        uint _35993;
                        uint _36003;
                        uint _36013;
                        uint _36023;
                        uint _36033;
                        bool _36559;
                        bool _36572;
                        bool _36583;
                        if (_35277)
                        {
                            bool _16469 = 0u != _16461;
                            bool _16471 = 65534u < _16463;
                            bool _16472 = 0u != (_16469 ? ((4u > (4u & _16461)) ? 1u : 2u) : 0u);
                            uint _35782;
                            uint _35789;
                            uint _35796;
                            uint _35803;
                            uint _35810;
                            uint _35817;
                            uint _35824;
                            uint _35831;
                            uint _35838;
                            uint _35845;
                            uint _35852;
                            uint _35865;
                            uint _35876;
                            uint _35887;
                            uint _35898;
                            uint _35909;
                            uint _35920;
                            uint _35931;
                            uint _35942;
                            uint _35952;
                            uint _35962;
                            uint _35972;
                            uint _35982;
                            uint _35992;
                            uint _36002;
                            uint _36012;
                            uint _36022;
                            uint _36032;
                            bool _36558;
                            bool _36571;
                            bool _36582;
                            if (_16471 ? false : (!_16472))
                            {
                                _35782 = _3046;
                                _35789 = _3047;
                                _35796 = _3048;
                                _35803 = _16457;
                                _35810 = 3296329728u;
                                _35817 = 1065353216u;
                                _35824 = _16460;
                                _35831 = 0u;
                                _35838 = 0u;
                                _35845 = _16464;
                                _35852 = _16465;
                                _35865 = _141;
                                _35876 = _141;
                                _35887 = _141;
                                _35898 = _141;
                                _35909 = _141;
                                _35920 = _141;
                                _35931 = _141;
                                _35942 = _141;
                                _35952 = _141;
                                _35962 = _141;
                                _35972 = _141;
                                _35982 = _141;
                                _35992 = _141;
                                _36002 = _141;
                                _36012 = _141;
                                _36022 = _141;
                                _36032 = _141;
                                _36558 = true;
                                _36571 = false;
                                _36582 = false;
                            }
                            else
                            {
                                bool _16490 = 0u != _16462;
                                uint _16526 = _rh2.contribution; // instance +52: CommittedInstanceContributionToHitGroupIndex
                                bool _16531 = _16490 ? (!_16469) : true;
                                bool _16533 = _16471 ? _16531 : (_16472 ? _16531 : true);
                                uint _16629;
                                if (_16533)
                                {
                                    _16629 = 0u;
                                }
                                else
                                {
                                    _16629 = _rh2.geometry; // triangle +48 >> 8 (instance +60 only its base): CommittedGeometryIndex
                                }
                                uint _16633 = min((((_110 + 640u) >> 5u) << 2u), 2147483584u);
                                uint _16638 = asuint(asfloat(table_lists.Load<uint>((_16633 >> 2u) * 4 + 0)));
                                uint _16639 = min(_16638, 999999u);
                                uint _16648 = asuint(asfloat(view_shifts.Load<uint>((min((min(_16638, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                uint _16654 = asuint(asfloat(table_lists.Load<uint>((_497 >> 2u) * 4 + 0)));
                                uint _16655 = min(_16654, 999999u);
                                uint _16664 = asuint(asfloat(view_shifts.Load<uint>((min((min(_16654, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                float _16666 = 0.0f + asfloat(_16458);
                                uint _16667 = asuint(_16666);
                                uint _16668 = (_16629 + (16383u & asuint(asfloat(_16526)))) * 116u;
                                uint _16669 = _16668 + 8u;
                                uint _16670 = _16669 + _16648;
                                uint _16679 = _16668 + _16648;
                                uint _16687 = asuint(asfloat(heap_ByteAddressBuffer(_16639).Load<uint>((min(((_16679 < _16648) ? _16668 : _16679), 2147483584u) >> 2u) * 4 + 0)));
                                uint _16688 = 1808u + _16664;
                                bool _16697 = asuint(asfloat(heap_ByteAddressBuffer(_16655).Load<uint>((min(((_16688 < _16664) ? 1808u : _16688), 2147483584u) >> 2u) * 4 + 0))) == asuint(asfloat(heap_ByteAddressBuffer(_16639).Load<uint>((min(((_16670 < _16648) ? _16669 : _16670), 2147483584u) >> 2u) * 4 + 0)));
                                bool _16698 = !_16697;
                                uint _35864;
                                uint _35875;
                                uint _35886;
                                uint _35897;
                                uint _35908;
                                uint _35919;
                                uint _35930;
                                uint _35941;
                                uint _35951;
                                uint _35961;
                                uint _35971;
                                uint _35981;
                                uint _35991;
                                uint _36001;
                                uint _36011;
                                uint _36021;
                                uint _36031;
                                bool _36570;
                                bool _36581;
                                if (_16471 ? _16698 : (_16472 ? _16698 : true))
                                {
                                    _35864 = _16457;
                                    _35875 = _16667;
                                    _35886 = _16687;
                                    _35897 = 0u;
                                    _35908 = _16460;
                                    _35919 = _16464;
                                    _35930 = _16465;
                                    _35941 = _141;
                                    _35951 = _141;
                                    _35961 = _141;
                                    _35971 = _141;
                                    _35981 = _141;
                                    _35991 = _141;
                                    _36001 = _141;
                                    _36011 = _141;
                                    _36021 = _141;
                                    _36031 = _141;
                                    _36570 = true;
                                    _36581 = false;
                                }
                                else
                                {
                                    uint _16705 = asuint(asfloat(table_lists.Load<uint>((_16633 >> 2u) * 4 + 0)));
                                    uint _16706 = min(_16705, 999999u);
                                    uint _16715 = asuint(asfloat(view_shifts.Load<uint>((min((min(_16705, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                    uint _16716 = _16668 + 88u;
                                    uint _16717 = _16716 + _16715;
                                    uint _16725 = asuint(asfloat(heap_ByteAddressBuffer(_16706).Load<uint>((min(((_16717 < _16715) ? _16716 : _16717), 2147483584u) >> 2u) * 4 + 0)));
                                    uint _16726 = _16668 + 4u;
                                    uint _16727 = _16726 + _16715;
                                    uint _16738 = _16725 >> 9u;
                                    uint _16739 = _16725 >> 18u;
                                    bool _16750 = _16697 && (1u == (1u & _16725));
                                    float _16754 = exp2(float(int((_16725 >> 27u) - 24u)));
                                    float _16758 = float(510u & _16725) * _16754;
                                    float _16759 = float(510u & _16738) * _16754;
                                    float _16760 = float(510u & _16739) * _16754;
                                    bool _16761 = _16697 && (1u == (1u & _16738));
                                    float _16767 = asfloat((_16471 ? _16750 : (_16472 && _16750)) ? 3212836864u : 1065353216u) * _16758;
                                    float _16769 = asfloat((_16471 ? _16761 : (_16472 && _16761)) ? 3212836864u : 1065353216u) * _16759;
                                    bool _16770 = _16697 && (1u == (1u & _16739));
                                    float _16775 = asfloat((_16471 ? _16770 : (_16472 && _16770)) ? 3212836864u : 1065353216u) * _16760;
                                    bool _16776 = 0u == (8u & asuint(asfloat(heap_ByteAddressBuffer(_16706).Load<uint>((min(((_16727 < _16715) ? _16726 : _16727), 2147483584u) >> 2u) * 4 + 0))));
                                    bool _16777 = !_16776;
                                    uint _35863;
                                    uint _35874;
                                    uint _35885;
                                    uint _35896;
                                    uint _35907;
                                    uint _35918;
                                    uint _35929;
                                    uint _35940;
                                    uint _35950;
                                    uint _35960;
                                    uint _35970;
                                    uint _35980;
                                    uint _35990;
                                    uint _36000;
                                    uint _36010;
                                    uint _36020;
                                    uint _36030;
                                    bool _36569;
                                    bool _36580;
                                    if (_16471 ? _16777 : (_16472 ? _16777 : true))
                                    {
                                        _35863 = _16457;
                                        _35874 = _16667;
                                        _35885 = _16687;
                                        _35896 = 1065353216u;
                                        _35907 = _16460;
                                        _35918 = _16464;
                                        _35929 = _16465;
                                        _35940 = _141;
                                        _35950 = _141;
                                        _35960 = _141;
                                        _35970 = _141;
                                        _35980 = _141;
                                        _35990 = _141;
                                        _36000 = _141;
                                        _36010 = _141;
                                        _36020 = _141;
                                        _36030 = _141;
                                        _36569 = true;
                                        _36580 = false;
                                    }
                                    else
                                    {
                                        uint _16784 = asuint(asfloat(table_lists.Load<uint>((_16633 >> 2u) * 4 + 0)));
                                        uint _16785 = min(_16784, 999999u);
                                        uint _16794 = asuint(asfloat(view_shifts.Load<uint>((min((min(_16784, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                        float _16795 = _16769 * _16769;
                                        float _16796 = _16767 * _16767;
                                        float _16797 = _16796 + _16795;
                                        float _16798 = _16775 * _16775;
                                        float _16799 = _16798 + _16797;
                                        uint _16803 = _16668 + 20u;
                                        uint _16804 = _16803 + _16794;
                                        uint _16812 = asuint(asfloat(heap_ByteAddressBuffer(_16785).Load<uint>((min(((_16804 < _16794) ? _16803 : _16804), 2147483584u) >> 2u) * 4 + 0)));
                                        bool _16813 = 0u != _16812;
                                        bool _16814 = !_16813;
                                        uint _35862;
                                        uint _35873;
                                        uint _35884;
                                        uint _35895;
                                        uint _35906;
                                        uint _35917;
                                        uint _35928;
                                        uint _35939;
                                        uint _35949;
                                        uint _35959;
                                        uint _35969;
                                        uint _35979;
                                        uint _35989;
                                        uint _35999;
                                        uint _36009;
                                        uint _36019;
                                        uint _36029;
                                        bool _36568;
                                        bool _36579;
                                        if (_16471 ? _16814 : (_16472 ? _16814 : true))
                                        {
                                            _35862 = _16457;
                                            _35873 = _16667;
                                            _35884 = _16687;
                                            _35895 = asuint(clamp(sqrt(_16799), 0.0f, 1.0f));
                                            _35906 = _16460;
                                            _35917 = _16464;
                                            _35928 = _16465;
                                            _35939 = _141;
                                            _35949 = _141;
                                            _35959 = _141;
                                            _35969 = _141;
                                            _35979 = _141;
                                            _35989 = _141;
                                            _35999 = _141;
                                            _36009 = _141;
                                            _36019 = _141;
                                            _36029 = _141;
                                            _36568 = true;
                                            _36579 = false;
                                        }
                                        else
                                        {
                                            float _16817 = asfloat(_16460);
                                            float _16818 = 1.0f - _16817;
                                            float _16820 = _16818 - asfloat(_16459);
                                            uint _16940;
                                            if (_16533)
                                            {
                                                _16940 = 4294967295u;
                                            }
                                            else
                                            {
                                                _16940 = _rh2.primitive; // triangle +52 / +56 by the pointer's kind: CommittedPrimitiveIndex
                                            }
                                            uint _16945 = asuint(asfloat(table_lists.Load<uint>((_16633 >> 2u) * 4 + 0)));
                                            uint _16946 = min(_16945, 999999u);
                                            uint _16955 = asuint(asfloat(view_shifts.Load<uint>((min((min(_16945, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                            uint _16956 = _16668 + 12u;
                                            uint _16957 = _16956 + _16955;
                                            uint _16966 = _16668 + 24u;
                                            uint _16967 = _16966 + _16955;
                                            uint _16975 = asuint(asfloat(heap_ByteAddressBuffer(_16946).Load<uint>((min(((_16967 < _16955) ? _16966 : _16967), 2147483584u) >> 2u) * 4 + 0)));
                                            uint _16976 = asuint(asfloat(heap_ByteAddressBuffer(_16946).Load<uint>((min(((_16957 < _16955) ? _16956 : _16957), 2147483584u) >> 2u) * 4 + 0))) << 5u;
                                            bool _16977 = int(0u) > int(_16975);
                                            bool _16978 = !_16977;
                                            uint _17147;
                                            uint _17148;
                                            uint _17149;
                                            uint _17150;
                                            if (_16471 ? _16978 : (_16472 ? _16978 : true))
                                            {
                                                _17147 = _16976;
                                                _17148 = _16975;
                                                _17149 = _16940;
                                                _17150 = _16463;
                                            }
                                            else
                                            {
                                                uint _16982 = min((_16976 >> 5u), 606782u);
                                                uint _16983 = min(_16982, 999999u);
                                                uint _16987 = min((min(_16982, 2097151u) << 2u), 2147483584u);
                                                uint _16994 = min(asuint(asfloat(view_shifts.Load<uint>((_16987 >> 2u) * 4 + 0))), 2147483584u) >> 2u;
                                                float2 _17001 = asfloat(uint2(heap_ByteAddressBuffer(NonUniformResourceIndex(_16983)).Load<uint>(_16994 * 4 + 0), heap_ByteAddressBuffer(NonUniformResourceIndex(_16983)).Load<uint>((_16994 + 1u) * 4 + 0)));
                                                uint _17008 = ((asuint(_17001.x) << 4u) & 2097136u) | 12u;
                                                uint _17010 = (_16940 << 2u) + _17008;
                                                uint _17015 = asuint(asfloat(view_shifts.Load<uint>((_16987 >> 2u) * 4 + 0)));
                                                uint _17016 = _17010 + _17015;
                                                uint _17024 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(_16983)).Load<uint>((min(((_17016 < _17015) ? _17010 : _17016), 2147483584u) >> 2u) * 4 + 0)));
                                                uint _17031 = asuint(asfloat(view_shifts.Load<uint>((_16987 >> 2u) * 4 + 0)));
                                                uint _17032 = 12u + (32752u & (_17024 >> 17u));
                                                uint _17033 = _17032 + _17031;
                                                uint _17037 = min(((_17033 < _17031) ? _17032 : _17033), 2147483584u) >> 2u;
                                                float2 _17044 = asfloat(uint2(heap_ByteAddressBuffer(NonUniformResourceIndex(_16983)).Load<uint>(_17037 * 4 + 0), heap_ByteAddressBuffer(NonUniformResourceIndex(_16983)).Load<uint>((_17037 + 1u) * 4 + 0)));
                                                uint _17057 = (_17008 + (asuint(_17001.y) << 2u)) + ((((asuint(_17044.x) << 2u) & 65536u) | (65535u & asuint(_17044.y))) << 1u);
                                                uint _17059 = _17057 + (254u & (_17024 << 1u));
                                                uint _17060 = 2147483644u & _17059;
                                                uint _17065 = asuint(asfloat(view_shifts.Load<uint>((_16987 >> 2u) * 4 + 0)));
                                                uint _17066 = _17060 + _17065;
                                                uint _17074 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(_16983)).Load<uint>((min(((_17066 < _17065) ? _17060 : _17066), 2147483584u) >> 2u) * 4 + 0)));
                                                uint _17081 = _17057 + (254u & (_17024 >> 6u));
                                                bool _17086 = _16697 && (_16776 && (_16813 && (_16977 && (1u == (1u & (_17059 >> 1u))))));
                                                uint _17090 = 2147483644u & _17081;
                                                uint _17095 = asuint(asfloat(view_shifts.Load<uint>((_16987 >> 2u) * 4 + 0)));
                                                uint _17096 = _17090 + _17095;
                                                uint _17104 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(_16983)).Load<uint>((min(((_17096 < _17095) ? _17090 : _17096), 2147483584u) >> 2u) * 4 + 0)));
                                                uint _17111 = _17057 + (254u & (_17024 >> 13u));
                                                uint _17113 = 2147483644u & _17111;
                                                bool _17117 = _16697 && (_16776 && (_16813 && (_16977 && (1u == (1u & (_17081 >> 1u))))));
                                                uint _17125 = asuint(asfloat(view_shifts.Load<uint>((_16987 >> 2u) * 4 + 0)));
                                                uint _17126 = _17113 + _17125;
                                                uint _17134 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(_16983)).Load<uint>((min(((_17126 < _17125) ? _17113 : _17126), 2147483584u) >> 2u) * 4 + 0)));
                                                uint _17138 = 1u & (_17111 >> 1u);
                                                bool _17143 = _16697 && (_16776 && (_16813 && (_16977 && (1u == _17138))));
                                                _17147 = _17138;
                                                _17148 = (_16471 ? _17086 : (_16472 && _17086)) ? (_17074 >> 16u) : (65535u & _17074);
                                                _17149 = (_16471 ? _17143 : (_16472 && _17143)) ? (_17134 >> 16u) : (65535u & _17134);
                                                _17150 = (_16471 ? _17117 : (_16472 && _17117)) ? (_17104 >> 16u) : (65535u & _17104);
                                            }
                                            uint _17176;
                                            uint _17177;
                                            uint _17178;
                                            if (_16471 ? _16977 : (_16472 ? _16977 : true))
                                            {
                                                _17176 = _17148;
                                                _17177 = _17149;
                                                _17178 = _17150;
                                            }
                                            else
                                            {
                                                uint _17156 = ((_17149 << 1u) + _17149) + (2147483647u & _17148);
                                                uint _17159 = min(min((_17147 >> 5u), 606782u), 999999u);
                                                _17176 = asuint(heap_Buffer_float4(NonUniformResourceIndex(_17159)).Load(min(_17156, 134217727u)).x);
                                                _17177 = asuint(heap_Buffer_float4(NonUniformResourceIndex(_17159)).Load(min((2u + _17156), 134217727u)).x);
                                                _17178 = asuint(heap_Buffer_float4(NonUniformResourceIndex(_17159)).Load(min((1u + _17156), 134217727u)).x);
                                            }
                                            uint _17183 = asuint(asfloat(table_lists.Load<uint>((_16633 >> 2u) * 4 + 0)));
                                            uint _17184 = min(_17183, 999999u);
                                            uint _17193 = asuint(asfloat(view_shifts.Load<uint>((min((min(_17183, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                            uint _17194 = _16668 + 28u;
                                            uint _17195 = _17194 + _17193;
                                            uint _17199 = min(((_17195 < _17193) ? _17194 : _17195), 2147483584u) >> 2u;
                                            float2 _17206 = asfloat(uint2(heap_ByteAddressBuffer(_17184).Load<uint>(_17199 * 4 + 0), heap_ByteAddressBuffer(_17184).Load<uint>((_17199 + 1u) * 4 + 0)));
                                            uint _17208 = asuint(_17206.x);
                                            uint _17210 = asuint(_17206.y);
                                            uint _17217 = min(min(((_16812 << 5u) >> 5u), 606782u), 999999u);
                                            uint _17223 = asuint(heap_Buffer_float4(NonUniformResourceIndex(_17217)).Load(min((1u + ((_17176 + _17208) * _17210)), 134217727u)).x);
                                            uint _17226 = _17223 >> 9u;
                                            uint _17227 = _17223 >> 18u;
                                            bool _17240 = _16697 && (_16776 && (_16813 && (1u == (1u & _17223))));
                                            float _17245 = exp2(float(int((_17223 >> 27u) - 24u)));
                                            bool _17251 = _16697 && (_16776 && (_16813 && (1u == (1u & _17226))));
                                            float _17256 = _17245 * float(510u & _17223);
                                            float _17257 = _17245 * float(510u & _17226);
                                            bool _17260 = _16697 && (_16776 && (_16813 && (1u == (1u & _17227))));
                                            float _17264 = _17245 * float(510u & _17227);
                                            float _17266 = _17256 * asfloat((_16471 ? _17240 : (_16472 && _17240)) ? 3212836864u : 1065353216u);
                                            float _17268 = asfloat((_16471 ? _17251 : (_16472 && _17251)) ? 3212836864u : 1065353216u) * _17257;
                                            float _17270 = asfloat((_16471 ? _17260 : (_16472 && _17260)) ? 3212836864u : 1065353216u) * _17264;
                                            float _17271 = _16820 * _17266;
                                            float _17272 = _17271 + 0.0f;
                                            float _17273 = _16820 * _17268;
                                            float _17274 = _17273 + 0.0f;
                                            float _17276 = _16820 * _17270;
                                            float _17277 = _17276 + 0.0f;
                                            uint _17281 = asuint(heap_Buffer_float4(NonUniformResourceIndex(_17217)).Load(min((1u + ((_17178 + _17208) * _17210)), 134217727u)).x);
                                            uint _17284 = _17281 >> 18u;
                                            uint _17285 = _17281 >> 9u;
                                            bool _17298 = _16697 && (_16776 && (_16813 && (1u == (1u & _17281))));
                                            float _17302 = exp2(float(int((_17281 >> 27u) - 24u)));
                                            bool _17309 = _16697 && (_16776 && (_16813 && (1u == (1u & _17285))));
                                            float _17314 = _17302 * float(510u & _17281);
                                            float _17315 = _17302 * float(510u & _17285);
                                            bool _17318 = _16697 && (_16776 && (_16813 && (1u == (1u & _17284))));
                                            float _17322 = _17302 * float(510u & _17284);
                                            float _17325 = _17314 * asfloat((_16471 ? _17298 : (_16472 && _17298)) ? 3212836864u : 1065353216u);
                                            float _17327 = asfloat((_16471 ? _17309 : (_16472 && _17309)) ? 3212836864u : 1065353216u) * _17315;
                                            float _17329 = asfloat((_16471 ? _17318 : (_16472 && _17318)) ? 3212836864u : 1065353216u) * _17322;
                                            float _17330 = _16817 * _17325;
                                            float _17331 = _17330 + _17272;
                                            float _17333 = _16817 * _17327;
                                            float _17334 = _17333 + _17274;
                                            float _17336 = _16817 * _17329;
                                            float _17337 = _17336 + _17277;
                                            _35862 = _141;
                                            _35873 = _141;
                                            _35884 = _141;
                                            _35895 = _141;
                                            _35906 = _141;
                                            _35917 = _141;
                                            _35928 = _141;
                                            _35939 = _16457;
                                            _35949 = _16667;
                                            _35959 = _16687;
                                            _35969 = asuint(_17331);
                                            _35979 = asuint(_17334);
                                            _35989 = asuint(heap_Buffer_float4(NonUniformResourceIndex(_17217)).Load(min((1u + ((_17177 + _17208) * _17210)), 134217727u)).x);
                                            _35999 = _16459;
                                            _36009 = asuint(_17337);
                                            _36019 = _16464;
                                            _36029 = _16465;
                                            _36568 = false;
                                            _36579 = true;
                                        }
                                        _35863 = _35862;
                                        _35874 = _35873;
                                        _35885 = _35884;
                                        _35896 = _35895;
                                        _35907 = _35906;
                                        _35918 = _35917;
                                        _35929 = _35928;
                                        _35940 = _35939;
                                        _35950 = _35949;
                                        _35960 = _35959;
                                        _35970 = _35969;
                                        _35980 = _35979;
                                        _35990 = _35989;
                                        _36000 = _35999;
                                        _36010 = _36009;
                                        _36020 = _36019;
                                        _36030 = _36029;
                                        _36569 = _36568;
                                        _36580 = _36579;
                                    }
                                    _35864 = _35863;
                                    _35875 = _35874;
                                    _35886 = _35885;
                                    _35897 = _35896;
                                    _35908 = _35907;
                                    _35919 = _35918;
                                    _35930 = _35929;
                                    _35941 = _35940;
                                    _35951 = _35950;
                                    _35961 = _35960;
                                    _35971 = _35970;
                                    _35981 = _35980;
                                    _35991 = _35990;
                                    _36001 = _36000;
                                    _36011 = _36010;
                                    _36021 = _36020;
                                    _36031 = _36030;
                                    _36570 = _36569;
                                    _36581 = _36580;
                                }
                                _35782 = _141;
                                _35789 = _141;
                                _35796 = _141;
                                _35803 = _141;
                                _35810 = _141;
                                _35817 = _141;
                                _35824 = _141;
                                _35831 = _141;
                                _35838 = _141;
                                _35845 = _141;
                                _35852 = _141;
                                _35865 = _35864;
                                _35876 = _35875;
                                _35887 = _35886;
                                _35898 = _35897;
                                _35909 = _35908;
                                _35920 = _35919;
                                _35931 = _35930;
                                _35942 = _35941;
                                _35952 = _35951;
                                _35962 = _35961;
                                _35972 = _35971;
                                _35982 = _35981;
                                _35992 = _35991;
                                _36002 = _36001;
                                _36012 = _36011;
                                _36022 = _36021;
                                _36032 = _36031;
                                _36558 = false;
                                _36571 = _36570;
                                _36582 = _36581;
                            }
                            _35783 = _35782;
                            _35790 = _35789;
                            _35797 = _35796;
                            _35804 = _35803;
                            _35811 = _35810;
                            _35818 = _35817;
                            _35825 = _35824;
                            _35832 = _35831;
                            _35839 = _35838;
                            _35846 = _35845;
                            _35853 = _35852;
                            _35866 = _35865;
                            _35877 = _35876;
                            _35888 = _35887;
                            _35899 = _35898;
                            _35910 = _35909;
                            _35921 = _35920;
                            _35932 = _35931;
                            _35943 = _35942;
                            _35953 = _35952;
                            _35963 = _35962;
                            _35973 = _35972;
                            _35983 = _35982;
                            _35993 = _35992;
                            _36003 = _36002;
                            _36013 = _36012;
                            _36023 = _36022;
                            _36033 = _36032;
                            _36559 = _36558;
                            _36572 = _36571;
                            _36583 = _36582;
                        }
                        else
                        {
                            _35783 = _141;
                            _35790 = _141;
                            _35797 = _141;
                            _35804 = _141;
                            _35811 = _141;
                            _35818 = _141;
                            _35825 = _141;
                            _35832 = _141;
                            _35839 = _141;
                            _35846 = _141;
                            _35853 = _141;
                            _35866 = _141;
                            _35877 = _141;
                            _35888 = _141;
                            _35899 = _141;
                            _35910 = _141;
                            _35921 = _141;
                            _35932 = _141;
                            _35943 = _141;
                            _35953 = _141;
                            _35963 = _141;
                            _35973 = _141;
                            _35983 = _141;
                            _35993 = _141;
                            _36003 = _141;
                            _36013 = _141;
                            _36023 = _141;
                            _36033 = _141;
                            _36559 = false;
                            _36572 = false;
                            _36583 = false;
                        }
                        _35784 = _35783;
                        _35791 = _35790;
                        _35798 = _35797;
                        _35805 = _35804;
                        _35812 = _35811;
                        _35819 = _35818;
                        _35826 = _35825;
                        _35833 = _35832;
                        _35840 = _35839;
                        _35847 = _35846;
                        _35854 = _35853;
                        _35867 = _35866;
                        _35878 = _35877;
                        _35889 = _35888;
                        _35900 = _35899;
                        _35911 = _35910;
                        _35922 = _35921;
                        _35933 = _35932;
                        _17343 = _35943;
                        _17344 = _35953;
                        _17345 = _35963;
                        _17346 = _35973;
                        _17347 = _35983;
                        _17348 = _35993;
                        _17349 = _36003;
                        _17350 = _36013;
                        _17351 = _36023;
                        _17352 = _36033;
                        _36540 = _36539;
                        _36560 = _36559;
                        _36573 = _36572;
                        _35275 = _36583;
                    }
                    else
                    {
                        // site 1: trace 1, the heap copy (console view 0x1DC0; root load 0x1E0C, root skip 0x7468, E 0x1E88, X 0x7480),
                        // replaced by a host ray query (trace_shadow_rays.hlsli) on the structure in the view-heap slot of light
                        // record +0x60 bits 0-23; title slot i is host slot i. Departure: a slot past the title's area (606782,
                        // where the translation clamps view slots) is not traced: the ray misses.
                        ShadowRaysPass _rp1;
                        _rp1.records = min(asuint(asfloat(table_lists.Load<uint>((min((((_110 + 640u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
                        _rp1.palette = min(asuint(asfloat(table_lists.Load<uint>((min((((_110 + 448u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
                        _rp1.key52 = _2464;
                        _rp1.key53 = _2465;
                        _rp1.lod_scale = _3109;
                        _rp1.zero_term = float3(asfloat(_3261), asfloat(_3262), asfloat(_3263));
                        uint _rs1 = asuint(asfloat(heap_ByteAddressBuffer(_2245).Load<uint>((min(((_2294 < _2254) ? _2256 : _2294), 2147483584u) >> 2u) * 4 + 0))) & 16777215u;
                        ShadowRaysHit _rh1 = shadow_rays_miss(asfloat(_3328));
                        if (shows_structure(_rs1))
                        {
                            RaytracingAccelerationStructure _rs1S = ResourceDescriptorHeap[_rs1];
                            _rh1 = shadow_rays_trace(_rs1S, float3(asfloat(_3261), asfloat(_3262), asfloat(_3263)), _3306, float3(_3107, _3101, _3103), asfloat(_3328), _rp1, _72);
                        }
                        uint _9473 = _rh1.kind;          // hit kind (v14): 0 at E, the commit's kind
                        uint _9474 = asuint(_rh1.t);     // t, else t max
                        uint _9475 = asuint(_rh1.j);     // J
                        uint _9476 = asuint(_rh1.i);     // I
                        // The committed triangle and instance pointers: after X only tested (!= 0, the kind & 4) and used as the
                        // addresses of the structure reads, which are the committed getters below.
                        uint _9477 = _rh1.hit ? 1u : 0u;
                        uint _9478 = _rh1.hit ? 1u : 0u;
                        // The pass count, which X counts as a hit when > 0xFFFE: the candidate loop's
                        // (trace_shadow_rays.hlsli, shadow_rays_trace_at).
                        uint _9479 = _rh1.count;
                        // A register the walk uses as scratch: after X it enters only a select whose result is not read on that
                        // path (the vertex index of a record with a typed index buffer); it keeps the root skip's value.
                        uint _9480 = _2125;
                        // Registers the body writes and the walk carries between candidates: after X they reach only the initial
                        // values of trace 2's walks, which are gone; they keep the value the root skip leaves in them.
                        uint _9481 = 0u;
                        uint _9482 = 0u;
                        bool _35299 = true;   // the walk's normal exit
                        bool _36536 = false;  // the translator's loop guard: not tripped
                        uint _35781;
                        uint _35788;
                        uint _35795;
                        uint _35802;
                        uint _35809;
                        uint _35816;
                        uint _35823;
                        uint _35830;
                        uint _35837;
                        uint _35844;
                        uint _35851;
                        uint _35861;
                        uint _35872;
                        uint _35883;
                        uint _35894;
                        uint _35905;
                        uint _35916;
                        uint _35927;
                        uint _35938;
                        uint _35948;
                        uint _35958;
                        uint _35968;
                        uint _35978;
                        uint _35988;
                        uint _35998;
                        uint _36008;
                        uint _36018;
                        uint _36028;
                        bool _36557;
                        bool _36567;
                        bool _36578;
                        if (_35299)
                        {
                            bool _9486 = 0u != _9477;
                            bool _9488 = 65534u < _9479;
                            bool _9490 = 0u != (_9486 ? ((4u > (4u & _9477)) ? 1u : 2u) : 0u);
                            uint _35780;
                            uint _35787;
                            uint _35794;
                            uint _35801;
                            uint _35808;
                            uint _35815;
                            uint _35822;
                            uint _35829;
                            uint _35836;
                            uint _35843;
                            uint _35850;
                            uint _35860;
                            uint _35871;
                            uint _35882;
                            uint _35893;
                            uint _35904;
                            uint _35915;
                            uint _35926;
                            uint _35937;
                            uint _35947;
                            uint _35957;
                            uint _35967;
                            uint _35977;
                            uint _35987;
                            uint _35997;
                            uint _36007;
                            uint _36017;
                            uint _36027;
                            bool _36556;
                            bool _36566;
                            bool _36577;
                            if (_9488 ? false : (!_9490))
                            {
                                _35780 = _3046;
                                _35787 = _3047;
                                _35794 = _3048;
                                _35801 = _9473;
                                _35808 = 3296329728u;
                                _35815 = 1065353216u;
                                _35822 = _9476;
                                _35829 = 0u;
                                _35836 = 0u;
                                _35843 = _9481;
                                _35850 = _9482;
                                _35860 = _141;
                                _35871 = _141;
                                _35882 = _141;
                                _35893 = _141;
                                _35904 = _141;
                                _35915 = _141;
                                _35926 = _141;
                                _35937 = _141;
                                _35947 = _141;
                                _35957 = _141;
                                _35967 = _141;
                                _35977 = _141;
                                _35987 = _141;
                                _35997 = _141;
                                _36007 = _141;
                                _36017 = _141;
                                _36027 = _141;
                                _36556 = true;
                                _36566 = false;
                                _36577 = false;
                            }
                            else
                            {
                                bool _9508 = 0u != _9478;
                                uint _9544 = _rh1.contribution; // instance +52: CommittedInstanceContributionToHitGroupIndex
                                bool _9549 = _9508 ? (!_9486) : true;
                                bool _9551 = _9488 ? _9549 : (_9490 ? _9549 : true);
                                uint _9647;
                                if (_9551)
                                {
                                    _9647 = 0u;
                                }
                                else
                                {
                                    _9647 = _rh1.geometry; // triangle +48 >> 8 (instance +60 only its base): CommittedGeometryIndex
                                }
                                uint _9651 = min((((_110 + 640u) >> 5u) << 2u), 2147483584u);
                                uint _9656 = asuint(asfloat(table_lists.Load<uint>((_9651 >> 2u) * 4 + 0)));
                                uint _9657 = min(_9656, 999999u);
                                uint _9666 = asuint(asfloat(view_shifts.Load<uint>((min((min(_9656, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                uint _9672 = asuint(asfloat(table_lists.Load<uint>((_497 >> 2u) * 4 + 0)));
                                uint _9673 = min(_9672, 999999u);
                                uint _9682 = asuint(asfloat(view_shifts.Load<uint>((min((min(_9672, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                float _9684 = 0.0f + asfloat(_9474);
                                uint _9685 = asuint(_9684);
                                uint _9686 = (_9647 + (16383u & asuint(asfloat(_9544)))) * 116u;
                                uint _9687 = _9686 + 8u;
                                uint _9688 = _9687 + _9666;
                                uint _9697 = _9686 + _9666;
                                uint _9705 = asuint(asfloat(heap_ByteAddressBuffer(_9657).Load<uint>((min(((_9697 < _9666) ? _9686 : _9697), 2147483584u) >> 2u) * 4 + 0)));
                                uint _9706 = 1808u + _9682;
                                bool _9716 = asuint(asfloat(heap_ByteAddressBuffer(_9673).Load<uint>((min(((_9706 < _9682) ? 1808u : _9706), 2147483584u) >> 2u) * 4 + 0))) == asuint(asfloat(heap_ByteAddressBuffer(_9657).Load<uint>((min(((_9688 < _9666) ? _9687 : _9688), 2147483584u) >> 2u) * 4 + 0)));
                                bool _9717 = !_9716;
                                uint _35859;
                                uint _35870;
                                uint _35881;
                                uint _35892;
                                uint _35903;
                                uint _35914;
                                uint _35925;
                                uint _35936;
                                uint _35946;
                                uint _35956;
                                uint _35966;
                                uint _35976;
                                uint _35986;
                                uint _35996;
                                uint _36006;
                                uint _36016;
                                uint _36026;
                                bool _36565;
                                bool _36576;
                                if (_9488 ? _9717 : (_9490 ? _9717 : true))
                                {
                                    _35859 = _9473;
                                    _35870 = _9685;
                                    _35881 = _9705;
                                    _35892 = 0u;
                                    _35903 = _9476;
                                    _35914 = _9481;
                                    _35925 = _9482;
                                    _35936 = _141;
                                    _35946 = _141;
                                    _35956 = _141;
                                    _35966 = _141;
                                    _35976 = _141;
                                    _35986 = _141;
                                    _35996 = _141;
                                    _36006 = _141;
                                    _36016 = _141;
                                    _36026 = _141;
                                    _36565 = true;
                                    _36576 = false;
                                }
                                else
                                {
                                    uint _9724 = asuint(asfloat(table_lists.Load<uint>((_9651 >> 2u) * 4 + 0)));
                                    uint _9725 = min(_9724, 999999u);
                                    uint _9734 = asuint(asfloat(view_shifts.Load<uint>((min((min(_9724, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                    uint _9735 = _9686 + 88u;
                                    uint _9737 = _9735 + _9734;
                                    uint _9745 = asuint(asfloat(heap_ByteAddressBuffer(_9725).Load<uint>((min(((_9737 < _9734) ? _9735 : _9737), 2147483584u) >> 2u) * 4 + 0)));
                                    uint _9746 = _9686 + 4u;
                                    uint _9747 = _9746 + _9734;
                                    uint _9759 = _9745 >> 9u;
                                    uint _9760 = _9745 >> 18u;
                                    bool _9771 = _9716 && (1u == (1u & _9745));
                                    float _9775 = exp2(float(int((_9745 >> 27u) - 24u)));
                                    float _9779 = float(510u & _9745) * _9775;
                                    float _9780 = float(510u & _9759) * _9775;
                                    float _9781 = float(510u & _9760) * _9775;
                                    bool _9782 = _9716 && (1u == (1u & _9759));
                                    float _9788 = asfloat((_9488 ? _9771 : (_9490 && _9771)) ? 3212836864u : 1065353216u) * _9779;
                                    float _9790 = asfloat((_9488 ? _9782 : (_9490 && _9782)) ? 3212836864u : 1065353216u) * _9780;
                                    bool _9791 = _9716 && (1u == (1u & _9760));
                                    float _9796 = asfloat((_9488 ? _9791 : (_9490 && _9791)) ? 3212836864u : 1065353216u) * _9781;
                                    bool _9797 = 0u == (8u & asuint(asfloat(heap_ByteAddressBuffer(_9725).Load<uint>((min(((_9747 < _9734) ? _9746 : _9747), 2147483584u) >> 2u) * 4 + 0))));
                                    bool _9798 = !_9797;
                                    uint _35858;
                                    uint _35869;
                                    uint _35880;
                                    uint _35891;
                                    uint _35902;
                                    uint _35913;
                                    uint _35924;
                                    uint _35935;
                                    uint _35945;
                                    uint _35955;
                                    uint _35965;
                                    uint _35975;
                                    uint _35985;
                                    uint _35995;
                                    uint _36005;
                                    uint _36015;
                                    uint _36025;
                                    bool _36564;
                                    bool _36575;
                                    if (_9488 ? _9798 : (_9490 ? _9798 : true))
                                    {
                                        _35858 = _9473;
                                        _35869 = _9685;
                                        _35880 = _9705;
                                        _35891 = 1065353216u;
                                        _35902 = _9476;
                                        _35913 = _9481;
                                        _35924 = _9482;
                                        _35935 = _141;
                                        _35945 = _141;
                                        _35955 = _141;
                                        _35965 = _141;
                                        _35975 = _141;
                                        _35985 = _141;
                                        _35995 = _141;
                                        _36005 = _141;
                                        _36015 = _141;
                                        _36025 = _141;
                                        _36564 = true;
                                        _36575 = false;
                                    }
                                    else
                                    {
                                        uint _9805 = asuint(asfloat(table_lists.Load<uint>((_9651 >> 2u) * 4 + 0)));
                                        uint _9806 = min(_9805, 999999u);
                                        uint _9815 = asuint(asfloat(view_shifts.Load<uint>((min((min(_9805, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                        float _9816 = _9790 * _9790;
                                        float _9817 = _9788 * _9788;
                                        float _9818 = _9817 + _9816;
                                        float _9819 = _9796 * _9796;
                                        float _9820 = _9819 + _9818;
                                        uint _9824 = _9686 + 20u;
                                        uint _9825 = _9824 + _9815;
                                        uint _9833 = asuint(asfloat(heap_ByteAddressBuffer(_9806).Load<uint>((min(((_9825 < _9815) ? _9824 : _9825), 2147483584u) >> 2u) * 4 + 0)));
                                        bool _9834 = 0u != _9833;
                                        bool _9835 = !_9834;
                                        uint _35857;
                                        uint _35868;
                                        uint _35879;
                                        uint _35890;
                                        uint _35901;
                                        uint _35912;
                                        uint _35923;
                                        uint _35934;
                                        uint _35944;
                                        uint _35954;
                                        uint _35964;
                                        uint _35974;
                                        uint _35984;
                                        uint _35994;
                                        uint _36004;
                                        uint _36014;
                                        uint _36024;
                                        bool _36563;
                                        bool _36574;
                                        if (_9488 ? _9835 : (_9490 ? _9835 : true))
                                        {
                                            _35857 = _9473;
                                            _35868 = _9685;
                                            _35879 = _9705;
                                            _35890 = asuint(clamp(sqrt(_9820), 0.0f, 1.0f));
                                            _35901 = _9476;
                                            _35912 = _9481;
                                            _35923 = _9482;
                                            _35934 = _141;
                                            _35944 = _141;
                                            _35954 = _141;
                                            _35964 = _141;
                                            _35974 = _141;
                                            _35984 = _141;
                                            _35994 = _141;
                                            _36004 = _141;
                                            _36014 = _141;
                                            _36024 = _141;
                                            _36563 = true;
                                            _36574 = false;
                                        }
                                        else
                                        {
                                            float _9838 = asfloat(_9476);
                                            float _9839 = 1.0f - _9838;
                                            float _9841 = _9839 - asfloat(_9475);
                                            uint _9961;
                                            if (_9551)
                                            {
                                                _9961 = 4294967295u;
                                            }
                                            else
                                            {
                                                _9961 = _rh1.primitive; // triangle +52 / +56 by the pointer's kind: CommittedPrimitiveIndex
                                            }
                                            uint _9966 = asuint(asfloat(table_lists.Load<uint>((_9651 >> 2u) * 4 + 0)));
                                            uint _9967 = min(_9966, 999999u);
                                            uint _9976 = asuint(asfloat(view_shifts.Load<uint>((min((min(_9966, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                            uint _9977 = _9686 + 12u;
                                            uint _9978 = _9977 + _9976;
                                            uint _9987 = _9686 + 24u;
                                            uint _9988 = _9987 + _9976;
                                            uint _9996 = asuint(asfloat(heap_ByteAddressBuffer(_9967).Load<uint>((min(((_9988 < _9976) ? _9987 : _9988), 2147483584u) >> 2u) * 4 + 0)));
                                            uint _9997 = asuint(asfloat(heap_ByteAddressBuffer(_9967).Load<uint>((min(((_9978 < _9976) ? _9977 : _9978), 2147483584u) >> 2u) * 4 + 0))) << 5u;
                                            bool _9998 = int(0u) > int(_9996);
                                            bool _9999 = !_9998;
                                            uint _10168;
                                            uint _10169;
                                            uint _10170;
                                            uint _10171;
                                            if (_9488 ? _9999 : (_9490 ? _9999 : true))
                                            {
                                                _10168 = _9997;
                                                _10169 = _9996;
                                                _10170 = _9961;
                                                _10171 = _9480;
                                            }
                                            else
                                            {
                                                uint _10003 = min((_9997 >> 5u), 606782u);
                                                uint _10004 = min(_10003, 999999u);
                                                uint _10008 = min((min(_10003, 2097151u) << 2u), 2147483584u);
                                                uint _10015 = min(asuint(asfloat(view_shifts.Load<uint>((_10008 >> 2u) * 4 + 0))), 2147483584u) >> 2u;
                                                float2 _10022 = asfloat(uint2(heap_ByteAddressBuffer(NonUniformResourceIndex(_10004)).Load<uint>(_10015 * 4 + 0), heap_ByteAddressBuffer(NonUniformResourceIndex(_10004)).Load<uint>((_10015 + 1u) * 4 + 0)));
                                                uint _10029 = ((asuint(_10022.x) << 4u) & 2097136u) | 12u;
                                                uint _10031 = (_9961 << 2u) + _10029;
                                                uint _10036 = asuint(asfloat(view_shifts.Load<uint>((_10008 >> 2u) * 4 + 0)));
                                                uint _10037 = _10031 + _10036;
                                                uint _10045 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(_10004)).Load<uint>((min(((_10037 < _10036) ? _10031 : _10037), 2147483584u) >> 2u) * 4 + 0)));
                                                uint _10052 = asuint(asfloat(view_shifts.Load<uint>((_10008 >> 2u) * 4 + 0)));
                                                uint _10053 = 12u + (32752u & (_10045 >> 17u));
                                                uint _10054 = _10053 + _10052;
                                                uint _10058 = min(((_10054 < _10052) ? _10053 : _10054), 2147483584u) >> 2u;
                                                float2 _10065 = asfloat(uint2(heap_ByteAddressBuffer(NonUniformResourceIndex(_10004)).Load<uint>(_10058 * 4 + 0), heap_ByteAddressBuffer(NonUniformResourceIndex(_10004)).Load<uint>((_10058 + 1u) * 4 + 0)));
                                                uint _10078 = (_10029 + (asuint(_10022.y) << 2u)) + ((((asuint(_10065.x) << 2u) & 65536u) | (65535u & asuint(_10065.y))) << 1u);
                                                uint _10080 = _10078 + (254u & (_10045 << 1u));
                                                uint _10081 = 2147483644u & _10080;
                                                uint _10086 = asuint(asfloat(view_shifts.Load<uint>((_10008 >> 2u) * 4 + 0)));
                                                uint _10087 = _10081 + _10086;
                                                uint _10095 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(_10004)).Load<uint>((min(((_10087 < _10086) ? _10081 : _10087), 2147483584u) >> 2u) * 4 + 0)));
                                                uint _10102 = _10078 + (254u & (_10045 >> 6u));
                                                bool _10107 = _9716 && (_9797 && (_9834 && (_9998 && (1u == (1u & (_10080 >> 1u))))));
                                                uint _10111 = 2147483644u & _10102;
                                                uint _10116 = asuint(asfloat(view_shifts.Load<uint>((_10008 >> 2u) * 4 + 0)));
                                                uint _10117 = _10111 + _10116;
                                                uint _10125 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(_10004)).Load<uint>((min(((_10117 < _10116) ? _10111 : _10117), 2147483584u) >> 2u) * 4 + 0)));
                                                uint _10132 = _10078 + (254u & (_10045 >> 13u));
                                                uint _10134 = 2147483644u & _10132;
                                                bool _10138 = _9716 && (_9797 && (_9834 && (_9998 && (1u == (1u & (_10102 >> 1u))))));
                                                uint _10146 = asuint(asfloat(view_shifts.Load<uint>((_10008 >> 2u) * 4 + 0)));
                                                uint _10147 = _10134 + _10146;
                                                uint _10155 = asuint(asfloat(heap_ByteAddressBuffer(NonUniformResourceIndex(_10004)).Load<uint>((min(((_10147 < _10146) ? _10134 : _10147), 2147483584u) >> 2u) * 4 + 0)));
                                                uint _10159 = 1u & (_10132 >> 1u);
                                                bool _10164 = _9716 && (_9797 && (_9834 && (_9998 && (1u == _10159))));
                                                _10168 = _10159;
                                                _10169 = (_9488 ? _10107 : (_9490 && _10107)) ? (_10095 >> 16u) : (65535u & _10095);
                                                _10170 = (_9488 ? _10164 : (_9490 && _10164)) ? (_10155 >> 16u) : (65535u & _10155);
                                                _10171 = (_9488 ? _10138 : (_9490 && _10138)) ? (_10125 >> 16u) : (65535u & _10125);
                                            }
                                            uint _10197;
                                            uint _10198;
                                            uint _10199;
                                            if (_9488 ? _9998 : (_9490 ? _9998 : true))
                                            {
                                                _10197 = _10169;
                                                _10198 = _10170;
                                                _10199 = _10171;
                                            }
                                            else
                                            {
                                                uint _10177 = ((_10170 << 1u) + _10170) + (2147483647u & _10169);
                                                uint _10180 = min(min((_10168 >> 5u), 606782u), 999999u);
                                                _10197 = asuint(heap_Buffer_float4(NonUniformResourceIndex(_10180)).Load(min(_10177, 134217727u)).x);
                                                _10198 = asuint(heap_Buffer_float4(NonUniformResourceIndex(_10180)).Load(min((2u + _10177), 134217727u)).x);
                                                _10199 = asuint(heap_Buffer_float4(NonUniformResourceIndex(_10180)).Load(min((1u + _10177), 134217727u)).x);
                                            }
                                            uint _10204 = asuint(asfloat(table_lists.Load<uint>((_9651 >> 2u) * 4 + 0)));
                                            uint _10205 = min(_10204, 999999u);
                                            uint _10214 = asuint(asfloat(view_shifts.Load<uint>((min((min(_10204, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                            uint _10215 = _9686 + 28u;
                                            uint _10216 = _10215 + _10214;
                                            uint _10220 = min(((_10216 < _10214) ? _10215 : _10216), 2147483584u) >> 2u;
                                            float2 _10227 = asfloat(uint2(heap_ByteAddressBuffer(_10205).Load<uint>(_10220 * 4 + 0), heap_ByteAddressBuffer(_10205).Load<uint>((_10220 + 1u) * 4 + 0)));
                                            uint _10229 = asuint(_10227.x);
                                            uint _10231 = asuint(_10227.y);
                                            uint _10238 = min(min(((_9833 << 5u) >> 5u), 606782u), 999999u);
                                            uint _10244 = asuint(heap_Buffer_float4(NonUniformResourceIndex(_10238)).Load(min((1u + ((_10197 + _10229) * _10231)), 134217727u)).x);
                                            uint _10247 = _10244 >> 9u;
                                            uint _10248 = _10244 >> 18u;
                                            bool _10261 = _9716 && (_9797 && (_9834 && (1u == (1u & _10244))));
                                            float _10266 = exp2(float(int((_10244 >> 27u) - 24u)));
                                            bool _10272 = _9716 && (_9797 && (_9834 && (1u == (1u & _10247))));
                                            float _10277 = _10266 * float(510u & _10244);
                                            float _10278 = _10266 * float(510u & _10247);
                                            bool _10281 = _9716 && (_9797 && (_9834 && (1u == (1u & _10248))));
                                            float _10285 = _10266 * float(510u & _10248);
                                            float _10287 = _10277 * asfloat((_9488 ? _10261 : (_9490 && _10261)) ? 3212836864u : 1065353216u);
                                            float _10289 = asfloat((_9488 ? _10272 : (_9490 && _10272)) ? 3212836864u : 1065353216u) * _10278;
                                            float _10291 = asfloat((_9488 ? _10281 : (_9490 && _10281)) ? 3212836864u : 1065353216u) * _10285;
                                            float _10292 = _9841 * _10287;
                                            float _10293 = _10292 + 0.0f;
                                            float _10294 = _9841 * _10289;
                                            float _10295 = _10294 + 0.0f;
                                            float _10297 = _9841 * _10291;
                                            float _10298 = _10297 + 0.0f;
                                            uint _10302 = asuint(heap_Buffer_float4(NonUniformResourceIndex(_10238)).Load(min((1u + ((_10199 + _10229) * _10231)), 134217727u)).x);
                                            uint _10305 = _10302 >> 18u;
                                            uint _10306 = _10302 >> 9u;
                                            bool _10319 = _9716 && (_9797 && (_9834 && (1u == (1u & _10302))));
                                            float _10323 = exp2(float(int((_10302 >> 27u) - 24u)));
                                            bool _10330 = _9716 && (_9797 && (_9834 && (1u == (1u & _10306))));
                                            float _10335 = _10323 * float(510u & _10302);
                                            float _10336 = _10323 * float(510u & _10306);
                                            bool _10339 = _9716 && (_9797 && (_9834 && (1u == (1u & _10305))));
                                            float _10343 = _10323 * float(510u & _10305);
                                            float _10346 = _10335 * asfloat((_9488 ? _10319 : (_9490 && _10319)) ? 3212836864u : 1065353216u);
                                            float _10348 = asfloat((_9488 ? _10330 : (_9490 && _10330)) ? 3212836864u : 1065353216u) * _10336;
                                            float _10350 = asfloat((_9488 ? _10339 : (_9490 && _10339)) ? 3212836864u : 1065353216u) * _10343;
                                            float _10351 = _9838 * _10346;
                                            float _10352 = _10351 + _10293;
                                            float _10354 = _9838 * _10348;
                                            float _10355 = _10354 + _10295;
                                            float _10357 = _9838 * _10350;
                                            float _10358 = _10357 + _10298;
                                            _35857 = _141;
                                            _35868 = _141;
                                            _35879 = _141;
                                            _35890 = _141;
                                            _35901 = _141;
                                            _35912 = _141;
                                            _35923 = _141;
                                            _35934 = _9473;
                                            _35944 = _9685;
                                            _35954 = _9705;
                                            _35964 = asuint(_10352);
                                            _35974 = asuint(_10355);
                                            _35984 = asuint(heap_Buffer_float4(NonUniformResourceIndex(_10238)).Load(min((1u + ((_10198 + _10229) * _10231)), 134217727u)).x);
                                            _35994 = _9475;
                                            _36004 = asuint(_10358);
                                            _36014 = _9481;
                                            _36024 = _9482;
                                            _36563 = false;
                                            _36574 = true;
                                        }
                                        _35858 = _35857;
                                        _35869 = _35868;
                                        _35880 = _35879;
                                        _35891 = _35890;
                                        _35902 = _35901;
                                        _35913 = _35912;
                                        _35924 = _35923;
                                        _35935 = _35934;
                                        _35945 = _35944;
                                        _35955 = _35954;
                                        _35965 = _35964;
                                        _35975 = _35974;
                                        _35985 = _35984;
                                        _35995 = _35994;
                                        _36005 = _36004;
                                        _36015 = _36014;
                                        _36025 = _36024;
                                        _36564 = _36563;
                                        _36575 = _36574;
                                    }
                                    _35859 = _35858;
                                    _35870 = _35869;
                                    _35881 = _35880;
                                    _35892 = _35891;
                                    _35903 = _35902;
                                    _35914 = _35913;
                                    _35925 = _35924;
                                    _35936 = _35935;
                                    _35946 = _35945;
                                    _35956 = _35955;
                                    _35966 = _35965;
                                    _35976 = _35975;
                                    _35986 = _35985;
                                    _35996 = _35995;
                                    _36006 = _36005;
                                    _36016 = _36015;
                                    _36026 = _36025;
                                    _36565 = _36564;
                                    _36576 = _36575;
                                }
                                _35780 = _141;
                                _35787 = _141;
                                _35794 = _141;
                                _35801 = _141;
                                _35808 = _141;
                                _35815 = _141;
                                _35822 = _141;
                                _35829 = _141;
                                _35836 = _141;
                                _35843 = _141;
                                _35850 = _141;
                                _35860 = _35859;
                                _35871 = _35870;
                                _35882 = _35881;
                                _35893 = _35892;
                                _35904 = _35903;
                                _35915 = _35914;
                                _35926 = _35925;
                                _35937 = _35936;
                                _35947 = _35946;
                                _35957 = _35956;
                                _35967 = _35966;
                                _35977 = _35976;
                                _35987 = _35986;
                                _35997 = _35996;
                                _36007 = _36006;
                                _36017 = _36016;
                                _36027 = _36026;
                                _36556 = false;
                                _36566 = _36565;
                                _36577 = _36576;
                            }
                            _35781 = _35780;
                            _35788 = _35787;
                            _35795 = _35794;
                            _35802 = _35801;
                            _35809 = _35808;
                            _35816 = _35815;
                            _35823 = _35822;
                            _35830 = _35829;
                            _35837 = _35836;
                            _35844 = _35843;
                            _35851 = _35850;
                            _35861 = _35860;
                            _35872 = _35871;
                            _35883 = _35882;
                            _35894 = _35893;
                            _35905 = _35904;
                            _35916 = _35915;
                            _35927 = _35926;
                            _35938 = _35937;
                            _35948 = _35947;
                            _35958 = _35957;
                            _35968 = _35967;
                            _35978 = _35977;
                            _35988 = _35987;
                            _35998 = _35997;
                            _36008 = _36007;
                            _36018 = _36017;
                            _36028 = _36027;
                            _36557 = _36556;
                            _36567 = _36566;
                            _36578 = _36577;
                        }
                        else
                        {
                            _35781 = _141;
                            _35788 = _141;
                            _35795 = _141;
                            _35802 = _141;
                            _35809 = _141;
                            _35816 = _141;
                            _35823 = _141;
                            _35830 = _141;
                            _35837 = _141;
                            _35844 = _141;
                            _35851 = _141;
                            _35861 = _141;
                            _35872 = _141;
                            _35883 = _141;
                            _35894 = _141;
                            _35905 = _141;
                            _35916 = _141;
                            _35927 = _141;
                            _35938 = _141;
                            _35948 = _141;
                            _35958 = _141;
                            _35968 = _141;
                            _35978 = _141;
                            _35988 = _141;
                            _35998 = _141;
                            _36008 = _141;
                            _36018 = _141;
                            _36028 = _141;
                            _36557 = false;
                            _36567 = false;
                            _36578 = false;
                        }
                        _35784 = _35781;
                        _35791 = _35788;
                        _35798 = _35795;
                        _35805 = _35802;
                        _35812 = _35809;
                        _35819 = _35816;
                        _35826 = _35823;
                        _35833 = _35830;
                        _35840 = _35837;
                        _35847 = _35844;
                        _35854 = _35851;
                        _35867 = _35861;
                        _35878 = _35872;
                        _35889 = _35883;
                        _35900 = _35894;
                        _35911 = _35905;
                        _35922 = _35916;
                        _35933 = _35927;
                        _17343 = _35938;
                        _17344 = _35948;
                        _17345 = _35958;
                        _17346 = _35968;
                        _17347 = _35978;
                        _17348 = _35988;
                        _17349 = _35998;
                        _17350 = _36008;
                        _17351 = _36018;
                        _17352 = _36028;
                        _36540 = _36536;
                        _36560 = _36557;
                        _36573 = _36567;
                        _35275 = _36578;
                    }
                    uint _17402;
                    uint _17403;
                    uint _17404;
                    uint _17405;
                    uint _17406;
                    uint _17407;
                    uint _17408;
                    bool _35273;
                    if (_35275)
                    {
                        uint _17354 = _17348 >> 9u;
                        uint _17356 = _17348 >> 18u;
                        float _17368 = exp2(float(int((_17348 >> 27u) - 24u)));
                        float _17373 = _17368 * float(510u & _17354);
                        float _17374 = _17368 * float(510u & _17348);
                        float _17376 = _17368 * float(510u & _17356);
                        float _17379 = asfloat((1u == (1u & _17354)) ? 3212836864u : 1065353216u) * _17373;
                        float _17381 = _17374 * asfloat((1u == (1u & _17348)) ? 3212836864u : 1065353216u);
                        float _17383 = asfloat((1u == (1u & _17356)) ? 3212836864u : 1065353216u) * _17376;
                        float _17384 = asfloat(_17349);
                        float _17386 = _17384 * _17379;
                        float _17387 = _17386 + asfloat(_17347);
                        float _17389 = _17384 * _17381;
                        float _17390 = _17389 + asfloat(_17346);
                        float _17392 = _17384 * _17383;
                        float _17393 = _17392 + asfloat(_17350);
                        float _17394 = _17387 * _17387;
                        float _17395 = _17390 * _17390;
                        float _17396 = _17395 + _17394;
                        float _17397 = _17393 * _17393;
                        float _17398 = _17397 + _17396;
                        _17402 = _17343;
                        _17403 = _17344;
                        _17404 = _17345;
                        _17405 = asuint(clamp(sqrt(_17398), 0.0f, 1.0f));
                        _17406 = asuint(_17374);
                        _17407 = _17351;
                        _17408 = _17352;
                        _35273 = true;
                    }
                    else
                    {
                        _17402 = _35867;
                        _17403 = _35878;
                        _17404 = _35889;
                        _17405 = _35900;
                        _17406 = _35911;
                        _17407 = _35922;
                        _17408 = _35933;
                        _35273 = _36573;
                    }
                    uint _35785;
                    uint _35792;
                    uint _35799;
                    uint _35806;
                    uint _35813;
                    uint _35820;
                    uint _35827;
                    uint _35834;
                    uint _35841;
                    uint _35848;
                    uint _35855;
                    bool _36561;
                    if (_35273)
                    {
                        float _17411 = 0.0f + asfloat(_17405);
                        _35785 = _3046;
                        _35792 = _3047;
                        _35799 = _3048;
                        _35806 = _17402;
                        _35813 = _17403;
                        _35820 = 0u;
                        _35827 = _17406;
                        _35834 = asuint(_17411);
                        _35841 = uint(3u == (23u & _17404));
                        _35848 = _17407;
                        _35855 = _17408;
                        _36561 = true;
                    }
                    else
                    {
                        _35785 = _35784;
                        _35792 = _35791;
                        _35799 = _35798;
                        _35806 = _35805;
                        _35813 = _35812;
                        _35820 = _35819;
                        _35827 = _35826;
                        _35834 = _35833;
                        _35841 = _35840;
                        _35848 = _35847;
                        _35855 = _35854;
                        _36561 = _36560;
                    }
                    _35786 = _35785;
                    _35793 = _35792;
                    _35800 = _35799;
                    _35807 = _35806;
                    _35814 = _35813;
                    _35821 = _35820;
                    _35828 = _35827;
                    _35835 = _35834;
                    _35842 = _35841;
                    _35849 = _35848;
                    _35856 = _35855;
                    _36541 = _36540;
                    _36562 = _36561;
                }
                _17424 = _35786;
                _17425 = _35793;
                _17426 = _35800;
                _17427 = _35807;
                _17428 = _35814;
                _17429 = _35821;
                _17430 = _35828;
                _17431 = _35835;
                _17432 = _35842;
                _17433 = _35849;
                _17434 = _35856;
                _36542 = _36541;
                _35271 = _36562;
            }
            uint _35768;
            uint _35769;
            uint _35770;
            uint _35771;
            uint _35772;
            uint _35773;
            uint _35774;
            uint _35775;
            uint _35776;
            uint _35777;
            uint _35778;
            uint _35779;
            bool _36555;
            if (_35271)
            {
                _35768 = _17424;
                _35769 = _17425;
                _35770 = _17426;
                _35771 = _17427;
                _35772 = _17428;
                _35773 = _17429;
                _35774 = _17430;
                _35775 = uint(((countbits(WaveActiveBallot(!(asfloat(WaveReadLaneAt(_17429, firstbitlow(WaveActiveBallot(true).x))) == asfloat(_17429))).x) != 0u) ? 0u : 1u) != 0u);
                _35776 = _17431;
                _35777 = _17432;
                _35778 = _17433;
                _35779 = _17434;
                _36555 = true;
            }
            else
            {
                _35768 = _141;
                _35769 = _141;
                _35770 = _141;
                _35771 = _141;
                _35772 = _141;
                _35773 = _141;
                _35774 = _141;
                _35775 = _141;
                _35776 = _141;
                _35777 = _141;
                _35778 = _141;
                _35779 = _141;
                _36555 = false;
            }
            _17450 = _35768;
            _17451 = _35769;
            _17452 = _35770;
            _17453 = _35771;
            _17454 = _35772;
            _17455 = _35773;
            _17456 = _35774;
            _17457 = _35775;
            _17458 = _35776;
            _17459 = _35777;
            _17460 = _35778;
            _17461 = _35779;
            _36543 = _36542;
            _35269 = _36555;
        }
        bool _35267;
        if (_35269)
        {
            uint _17466 = asuint(asfloat(table_lists.Load<uint>((_245 >> 2u) * 4 + 0)));
            uint _17467 = min(_17466, 999999u);
            uint _17476 = asuint(asfloat(view_shifts.Load<uint>((min((min(_17466, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
            float _17477 = _320 - _1163;
            float _17478 = _311 - _1152;
            float _17480 = _329 - _1156;
            float _17481 = _17477 * _17477;
            uint4 _17482 = WaveActiveBallot(0u != _17459);
            float _17486 = _17478 * _17478;
            float _17487 = _17486 + _17481;
            uint _17489 = _268 + 128u;
            uint _17490 = _268 + 108u;
            bool _17492 = uint(countbits(_17482.x) != 0u) != 0u;
            float _17493 = _17480 * _17480;
            float _17494 = _17493 + _17487;
            uint _17495 = _17489 + _17476;
            uint _17503 = asuint(asfloat(heap_ByteAddressBuffer(_17467).Load<uint>((min(((_17495 < _17476) ? _17489 : _17495), 2147483584u) >> 2u) * 4 + 0)));
            uint _17504 = _17489 + 4u;
            uint _17505 = _17504 + _17476;
            float _17514 = sqrt(_17494);
            uint _17516 = _17490 + _17476;
            float _17525 = 1.0f / _17514;
            float2 _17529 = spvUnpackHalf2x16(_17503 & 65535u);
            float _17530 = _17529.x;
            uint _17531 = asuint(_17530);
            float2 _17533 = spvUnpackHalf2x16((_17503 >> 16u) & 65535u);
            float _17534 = _17533.x;
            uint _17535 = asuint(_17534);
            float _17536 = asfloat(_17454);
            float _17537 = _17536 * _17525;
            float _17547 = (((_17531 | _17535) & 2147483647u) == 0u) ? asfloat(_17531 & _17535) : max(_17530, _17534);
            uint _17549 = asuint(_17547);
            float _17555 = (((_17549 | 953267991u) & 2147483647u) == 0u) ? asfloat(_17549 & 953267991u) : max(_17547, 9.9999997473787516355514526367188e-05f);
            float _17556 = _17555 * _17537;
            float _17565 = ((asuint(_17556) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _17556);
            uint _17566 = asuint(_17565);
            float _17568 = _219.x * _1139;
            bool _17569 = 0u != _17457;
            float _17570 = 0.0199999995529651641845703125f * _17565;
            uint _17572 = asuint(_17570);
            float _17575 = asfloat(_17458) + asfloat((((asuint(asfloat(heap_ByteAddressBuffer(_17467).Load<uint>((min(((_17516 < _17476) ? _17490 : _17516), 2147483584u) >> 2u) * 4 + 0))) >> 22u) & 1u) != 0u) ? asuint(spvUnpackHalf2x16(asuint(asfloat(heap_ByteAddressBuffer(_17467).Load<uint>((min(((_17505 < _17476) ? _17504 : _17505), 2147483584u) >> 2u) * 4 + 0))) & 65535u).x) : 0u);
            float _17576 = _17568 + _17568;
            uint _17617;
            if ((_17575 > _17576) && (_17575 > ((((981668463u | _17572) & 2147483647u) == 0u) ? asfloat(981668463u & _17572) : max(0.001000000047497451305389404296875f, _17570))))
            {
                _17617 = 4294967295u;
            }
            else
            {
                uint _17596 = asuint(asfloat(table_lists.Load<uint>((min((((_110 + 5824u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                bool _17598 = (_17596 >> 31u) != 0u;
                uint _17602 = min((_17598 ? 606783u : _17596), 999999u);
                _17617 = (asuint(asfloat(uint2(_141, heap_ByteAddressBuffer(_17602).Load<uint>(((min(((_17598 ? (_17596 << 4u) : 0u) + 208u), 2147483584u) >> 2u) + 1u) * 4 + 0))).y) != 0u) ? 4294967295u : 0u;
            }
            uint4 _17619 = WaveActiveBallot(4294967295u == _17617);
            bool _17624 = uint(countbits(_17619.x) != 0u) != 0u;
            uint _17629 = asuint(asfloat(table_lists.Load<uint>((_245 >> 2u) * 4 + 0)));
            uint _17630 = min(_17629, 999999u);
            uint _17639 = asuint(asfloat(view_shifts.Load<uint>((min((min(_17629, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
            uint _17645 = min(asuint(asfloat(table_lists.Load<uint>((_185 >> 2u) * 4 + 0))), 999999u);
            uint _17649 = _268 + 104u;
            uint _17650 = _268 + 52u;
            uint _17651 = _17649 + _17639;
            uint _17660 = _17649 + 4u;
            uint _17661 = _17660 + _17639;
            uint _17669 = asuint(asfloat(heap_ByteAddressBuffer(_17630).Load<uint>((min(((_17661 < _17639) ? _17660 : _17661), 2147483584u) >> 2u) * 4 + 0)));
            heap_RWTexture2D_float4(_17645)[uint2(_360, _361)] = asfloat(_17624 ? 2u : 0u).x;
            uint _17677 = _17650 + _17639;
            uint _17687 = (_17669 >> 21u) & 1u;
            bool _17688 = _17687 != 0u;
            heap_RWTexture2D_float4(_17645)[uint2(_360, _361)] = asfloat(WaveReadLaneFirst(asuint(heap_RWTexture2D_float4(_17645)[uint2(_360, _361)].xxxx.x)) | (_366 & 16u)).x;
            bool _17699 = !_17688;
            uint _30633;
            uint _30634;
            uint _30635;
            uint _30636;
            uint _30637;
            bool _35315;
            bool _36554;
            if (_377 ? (_17492 || (_17569 || _17699)) : (_17492 || (_17569 || (_17624 ? _17699 : true))))
            {
                _30633 = _17453;
                _30634 = _17454;
                _30635 = _17566;
                _30636 = _17456;
                _30637 = _17455;
                _36554 = _36543;
                _35315 = true;
            }
            else
            {
                uint _17710 = asuint(asfloat(table_lists.Load<uint>((_590 >> 2u) * 4 + 0)));
                uint _17711 = min(_17710, 999999u);
                uint _17720 = asuint(asfloat(view_shifts.Load<uint>((min((min(_17710, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                uint _17721 = 1u - _457;
                uint _17727 = _413 + ((_17721 & 1u) | _409);
                uint _17728 = 16u + _17720;
                uint _17736 = 20u + _17720;
                uint _17744 = 24u + _17720;
                uint _17752 = 28u + _17720;
                uint _17760 = 32u + _17720;
                uint _17768 = 36u + _17720;
                uint _17776 = 40u + _17720;
                float _17783 = asfloat(heap_ByteAddressBuffer(_17711).Load<uint>((min(((_17776 < _17720) ? 40u : _17776), 2147483584u) >> 2u) * 4 + 0));
                uint _17784 = 44u + _17720;
                float _17791 = asfloat(heap_ByteAddressBuffer(_17711).Load<uint>((min(((_17784 < _17720) ? 44u : _17784), 2147483584u) >> 2u) * 4 + 0));
                uint _17792 = 48u + _17720;
                float _17799 = asfloat(heap_ByteAddressBuffer(_17711).Load<uint>((min(((_17792 < _17720) ? 48u : _17792), 2147483584u) >> 2u) * 4 + 0));
                uint _17800 = 68u + _17720;
                float _17807 = asfloat(heap_ByteAddressBuffer(_17711).Load<uint>((min(((_17800 < _17720) ? 68u : _17800), 2147483584u) >> 2u) * 4 + 0));
                uint _17808 = 72u + _17720;
                float _17815 = asfloat(heap_ByteAddressBuffer(_17711).Load<uint>((min(((_17808 < _17720) ? 72u : _17808), 2147483584u) >> 2u) * 4 + 0));
                uint _17816 = 76u + _17720;
                float _17823 = asfloat(heap_ByteAddressBuffer(_17711).Load<uint>((min(((_17816 < _17720) ? 76u : _17816), 2147483584u) >> 2u) * 4 + 0));
                uint _17824 = 80u + _17720;
                float _17831 = asfloat(heap_ByteAddressBuffer(_17711).Load<uint>((min(((_17824 < _17720) ? 80u : _17824), 2147483584u) >> 2u) * 4 + 0));
                uint _17832 = _415 + uint(int(_17721 + (_17721 >> 31u)) >> int(1u));
                float _17833 = float(_17727);
                float _17834 = float(_17832);
                float _17835 = 0.5f + _17833;
                float _17836 = 0.5f + _17834;
                float _17837 = _17831 * _17836;
                float _17838 = _17823 * _17835;
                float _17839 = _17837 * (-2.0f);
                float _17840 = _17839 + 1.0f;
                float _17841 = _17838 * 2.0f;
                float _17842 = _17841 + (-1.0f);
                float _17843 = asfloat(heap_ByteAddressBuffer(_17711).Load<uint>((min(((_17736 < _17720) ? 20u : _17736), 2147483584u) >> 2u) * 4 + 0)) * _17840;
                float _17844 = asfloat(heap_ByteAddressBuffer(_17711).Load<uint>((min(((_17728 < _17720) ? 16u : _17728), 2147483584u) >> 2u) * 4 + 0)) * _17842;
                float _17845 = _17844 + _17843;
                float _17846 = asfloat(heap_ByteAddressBuffer(_17711).Load<uint>((min(((_17744 < _17720) ? 24u : _17744), 2147483584u) >> 2u) * 4 + 0)) + _17845;
                float _17847 = asfloat(heap_ByteAddressBuffer(_17711).Load<uint>((min(((_17760 < _17720) ? 32u : _17760), 2147483584u) >> 2u) * 4 + 0)) * _17840;
                float _17848 = _17791 * _17840;
                float _17849 = asfloat(heap_ByteAddressBuffer(_17711).Load<uint>((min(((_17752 < _17720) ? 28u : _17752), 2147483584u) >> 2u) * 4 + 0)) * _17842;
                float _17850 = _17849 + _17847;
                float _17851 = _17783 * _17842;
                float _17852 = _17851 + _17848;
                float _17853 = asfloat(heap_ByteAddressBuffer(_17711).Load<uint>((min(((_17768 < _17720) ? 36u : _17768), 2147483584u) >> 2u) * 4 + 0)) + _17850;
                float _17862 = _17799 + _17852;
                uint _17879 = asuint(heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((_517 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_17727, _17832), 0u)).y);
                float4 _17899 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((_439 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_17727, _17832), 0u));
                float4 _17912 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((_530 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_17727, _17832), 0u));
                float _17914 = _17912.y;
                float _17916 = _17912.z;
                float _17917 = _17912.w;
                uint _17918 = asuint(_17917);
                float4 _17927 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((_468 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_17727, _17832), 0u));
                float _17929 = _17927.x;
                uint _17930 = asuint(_17929);
                float4 _17941 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((_543 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_17727, _17832), 0u));
                uint _17946 = asuint(_17941.y);
                float _17947 = _17941.z;
                uint _17948 = asuint(_17947);
                float _17949 = _17941.w;
                uint _17950 = asuint(_17949);
                float _17951 = 255.0f * heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((_420 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_17727, _17832), 0u)).w;
                uint _17952 = uint(_17951);
                uint _17953 = 31u & _17952;
                float _17956 = 255.0f * _17899.z;
                float _17958 = 255.0f * _17899.y;
                float _17959 = 255.0f * _17899.w;
                uint _17963 = (uint(_17956) << 8u) | uint(_17958);
                float _17972 = 0.00024420025874860584735870361328125f * float(4095u & _17963);
                float _17973 = 0.00024420025874860584735870361328125f * float((((uint(_17959) << 16u) | _17963) >> 12u) & 4095u);
                float _17974 = _17972 * 2.0f;
                float _17975 = _17974 + (-1.0f);
                float _17976 = _17973 * 2.0f;
                float _17977 = _17976 + (-1.0f);
                float _17979 = 1.0f - abs(_17975);
                float _17981 = 255.0f * _17927.w;
                float _17984 = _17979 - abs(_17977);
                float _17986 = (-0.0f) - _17984;
                float _17992 = clamp(((asuint(_17986) & 2147483647u) == 0u) ? _17986 : max(_17986, _17986), 0.0f, 1.0f);
                bool _17993 = _17688 && (0.0f <= _17975);
                float _18000 = (-0.0f) - _17992;
                bool _18002 = _17688 && (0.0f <= _17977);
                uint _18014 = asuint(asfloat(table_lists.Load<uint>((_497 >> 2u) * 4 + 0)));
                uint _18015 = min(_18014, 999999u);
                uint _18024 = asuint(asfloat(view_shifts.Load<uint>((min((min(_18014, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                float _18025 = _17975 + ((_377 ? (_17492 ? false : (_17569 ? false : _17993)) : (_17492 ? false : (_17569 ? false : (_17624 && _17993)))) ? _18000 : _17992);
                float _18026 = _17977 + ((_377 ? (_17492 ? false : (_17569 ? false : _18002)) : (_17492 ? false : (_17569 ? false : (_17624 && _18002)))) ? _18000 : _17992);
                float _18027 = _18026 * _18026;
                float _18028 = _18025 * _18025;
                float _18029 = _18028 + _18027;
                float _18030 = _17984 * _17984;
                float _18031 = _18030 + _18029;
                uint _18032 = 308u + _18024;
                float _18040 = rsqrt(_18031);
                float _18041 = _18025 * _18040;
                uint _18042 = asuint(_18041);
                float _18043 = _17929 * 2.0f;
                float _18044 = _18043 + (-1.0f);
                float _18045 = _18026 * _18040;
                uint _18046 = asuint(_18045);
                float _18047 = _17984 * _18040;
                uint _18048 = asuint(_18047);
                float _18050 = _18044 * abs(_18044);
                float _18051 = asfloat(heap_ByteAddressBuffer(_18015).Load<uint>((min(((_18032 < _18024) ? 308u : _18032), 2147483584u) >> 2u) * 4 + 0)) * 0.5f;
                float _18053 = 5.75904178619384765625f * _18051;
                float _18054 = _18050 * _18053;
                uint _18055 = asuint(_18054);
                float _18056 = 255.0f * _17927.z;
                uint _18059 = (uint(_17981) << 8u) | uint(_18056);
                bool _18060 = 0u != _17953;
                bool _18061 = !_18060;
                uint _18248;
                if (_377 ? _18061 : (_17624 ? _18061 : true))
                {
                    _18248 = 0u;
                }
                else
                {
                    bool _18064 = 1u != _17953;
                    bool _18065 = !_18064;
                    uint _35767;
                    if (_377 ? _18065 : (_17624 ? _18065 : true))
                    {
                        _35767 = 1u;
                    }
                    else
                    {
                        bool _18068 = 2u != _17953;
                        bool _18069 = !_18068;
                        uint _35766;
                        if (_377 ? _18069 : (_17624 ? _18069 : true))
                        {
                            _35766 = 4u;
                        }
                        else
                        {
                            bool _18072 = 3u != _17953;
                            bool _18073 = !_18072;
                            uint _35765;
                            if (_377 ? _18073 : (_17624 ? _18073 : true))
                            {
                                _35765 = 2u;
                            }
                            else
                            {
                                bool _18076 = 4u != _17953;
                                bool _18077 = !_18076;
                                uint _35764;
                                if (_377 ? _18077 : (_17624 ? _18077 : true))
                                {
                                    _35764 = 64u;
                                }
                                else
                                {
                                    bool _18080 = 5u != _17953;
                                    bool _18081 = !_18080;
                                    uint _35763;
                                    if (_377 ? _18081 : (_17624 ? _18081 : true))
                                    {
                                        _35763 = 16u;
                                    }
                                    else
                                    {
                                        bool _18084 = 6u != _17953;
                                        bool _18085 = !_18084;
                                        uint _35762;
                                        if (_377 ? _18085 : (_17624 ? _18085 : true))
                                        {
                                            _35762 = 128u;
                                        }
                                        else
                                        {
                                            bool _18088 = 7u != _17953;
                                            bool _18089 = !_18088;
                                            uint _35761;
                                            if (_377 ? _18089 : (_17624 ? _18089 : true))
                                            {
                                                _35761 = 8u;
                                            }
                                            else
                                            {
                                                bool _18092 = 8u != _17953;
                                                bool _18093 = !_18092;
                                                uint _35760;
                                                if (_377 ? _18093 : (_17624 ? _18093 : true))
                                                {
                                                    _35760 = 4096u;
                                                }
                                                else
                                                {
                                                    bool _18096 = 9u != _17953;
                                                    bool _18097 = !_18096;
                                                    uint _35759;
                                                    if (_377 ? _18097 : (_17624 ? _18097 : true))
                                                    {
                                                        _35759 = 512u;
                                                    }
                                                    else
                                                    {
                                                        bool _18100 = 10u != _17953;
                                                        bool _18101 = !_18100;
                                                        uint _35758;
                                                        if (_377 ? _18101 : (_17624 ? _18101 : true))
                                                        {
                                                            _35758 = 16384u;
                                                        }
                                                        else
                                                        {
                                                            bool _18104 = 11u != _17953;
                                                            bool _18105 = !_18104;
                                                            uint _35757;
                                                            if (_377 ? _18105 : (_17624 ? _18105 : true))
                                                            {
                                                                _35757 = 32768u;
                                                            }
                                                            else
                                                            {
                                                                bool _18108 = 12u != _17953;
                                                                bool _18109 = !_18108;
                                                                uint _35756;
                                                                if (_377 ? _18109 : (_17624 ? _18109 : true))
                                                                {
                                                                    _35756 = 98304u;
                                                                }
                                                                else
                                                                {
                                                                    bool _18112 = 28u != _17953;
                                                                    bool _18113 = !_18112;
                                                                    uint _35755;
                                                                    if (_377 ? _18113 : (_17624 ? _18113 : true))
                                                                    {
                                                                        _35755 = 262144u;
                                                                    }
                                                                    else
                                                                    {
                                                                        bool _18116 = 29u != _17953;
                                                                        bool _18117 = !_18116;
                                                                        uint _35754;
                                                                        if (_377 ? _18117 : (_17624 ? _18117 : true))
                                                                        {
                                                                            _35754 = 8224u;
                                                                        }
                                                                        else
                                                                        {
                                                                            bool _18120 = 13u != _17953;
                                                                            bool _18121 = !_18120;
                                                                            uint _35753;
                                                                            if (_377 ? _18121 : (_17624 ? _18121 : true))
                                                                            {
                                                                                _35753 = 5u;
                                                                            }
                                                                            else
                                                                            {
                                                                                bool _18124 = 14u != _17953;
                                                                                bool _18125 = !_18124;
                                                                                uint _35752;
                                                                                if (_377 ? _18125 : (_17624 ? _18125 : true))
                                                                                {
                                                                                    _35752 = 32769u;
                                                                                }
                                                                                else
                                                                                {
                                                                                    bool _18128 = 15u != _17953;
                                                                                    bool _18129 = !_18128;
                                                                                    uint _35751;
                                                                                    if (_377 ? _18129 : (_17624 ? _18129 : true))
                                                                                    {
                                                                                        _35751 = 98305u;
                                                                                    }
                                                                                    else
                                                                                    {
                                                                                        bool _18132 = 16u != _17953;
                                                                                        bool _18133 = !_18132;
                                                                                        uint _35750;
                                                                                        if (_377 ? _18133 : (_17624 ? _18133 : true))
                                                                                        {
                                                                                            _35750 = 3u;
                                                                                        }
                                                                                        else
                                                                                        {
                                                                                            bool _18136 = 17u != _17953;
                                                                                            bool _18137 = !_18136;
                                                                                            uint _35749;
                                                                                            if (_377 ? _18137 : (_17624 ? _18137 : true))
                                                                                            {
                                                                                                _35749 = 4097u;
                                                                                            }
                                                                                            else
                                                                                            {
                                                                                                bool _18140 = 18u != _17953;
                                                                                                bool _18141 = !_18140;
                                                                                                uint _35748;
                                                                                                if (_377 ? _18141 : (_17624 ? _18141 : true))
                                                                                                {
                                                                                                    _35748 = 12u;
                                                                                                }
                                                                                                else
                                                                                                {
                                                                                                    bool _18144 = 19u != _17953;
                                                                                                    bool _18145 = !_18144;
                                                                                                    uint _35747;
                                                                                                    if (_377 ? _18145 : (_17624 ? _18145 : true))
                                                                                                    {
                                                                                                        _35747 = 44u;
                                                                                                    }
                                                                                                    else
                                                                                                    {
                                                                                                        bool _18148 = 20u != _17953;
                                                                                                        bool _18149 = !_18148;
                                                                                                        uint _35746;
                                                                                                        if (_377 ? _18149 : (_17624 ? _18149 : true))
                                                                                                        {
                                                                                                            _35746 = 10u;
                                                                                                        }
                                                                                                        else
                                                                                                        {
                                                                                                            bool _18152 = 21u != _17953;
                                                                                                            bool _18153 = !_18152;
                                                                                                            uint _35745;
                                                                                                            if (_377 ? _18153 : (_17624 ? _18153 : true))
                                                                                                            {
                                                                                                                _35745 = 1058u;
                                                                                                            }
                                                                                                            else
                                                                                                            {
                                                                                                                bool _18156 = 22u != _17953;
                                                                                                                bool _18157 = !_18156;
                                                                                                                uint _35744;
                                                                                                                if (_377 ? _18157 : (_17624 ? _18157 : true))
                                                                                                                {
                                                                                                                    _35744 = 1570u;
                                                                                                                }
                                                                                                                else
                                                                                                                {
                                                                                                                    bool _18160 = 23u != _17953;
                                                                                                                    bool _18161 = !_18160;
                                                                                                                    uint _35743;
                                                                                                                    if (_377 ? _18161 : (_17624 ? _18161 : true))
                                                                                                                    {
                                                                                                                        _35743 = 576u;
                                                                                                                    }
                                                                                                                    else
                                                                                                                    {
                                                                                                                        bool _18164 = 24u != _17953;
                                                                                                                        uint _18167 = (_377 ? _18164 : (_17624 && _18164)) ? 33280u : 32832u;
                                                                                                                        bool _18168 = 25u != _17953;
                                                                                                                        bool _18170 = _18164 && _18168;
                                                                                                                        bool _18172 = _377 ? _18170 : (_17624 && _18170);
                                                                                                                        bool _18201 = _17688 && (_18060 && (_18064 && (_18068 && (_18072 && (_18076 && (_18080 && (_18084 && (_18088 && (_18092 && (_18096 && (_18100 && (_18104 && (_18108 && (_18112 && (_18116 && (_18120 && (_18124 && (_18128 && (_18132 && (_18136 && (_18140 && (_18144 && (_18148 && (_18152 && (_18156 && (_18160 && (_18164 && (_18168 && (27u == _17953)))))))))))))))))))))))))))));
                                                                                                                        bool _18239 = _17688 && (_18060 && (_18064 && (_18068 && (_18072 && (_18076 && (_18080 && (_18084 && (_18088 && (_18092 && (_18096 && (_18100 && (_18104 && (_18108 && (_18112 && (_18116 && (_18120 && (_18124 && (_18128 && (_18132 && (_18136 && (_18140 && (_18144 && (_18148 && (_18152 && (_18156 && (_18160 && (_18164 && (_18168 && (26u != _17953)))))))))))))))))))))))))))));
                                                                                                                        _35743 = _18172 ? ((_377 ? (_17492 ? false : (_17569 ? false : _18239)) : (_17492 ? false : (_17569 ? false : (_17624 && _18239)))) ? (_18172 ? ((_377 ? (_17492 ? false : (_17569 ? false : _18201)) : (_17492 ? false : (_17569 ? false : (_17624 && _18201)))) ? 135184u : 0u) : _18167) : 135168u) : _18167;
                                                                                                                    }
                                                                                                                    _35744 = _35743;
                                                                                                                }
                                                                                                                _35745 = _35744;
                                                                                                            }
                                                                                                            _35746 = _35745;
                                                                                                        }
                                                                                                        _35747 = _35746;
                                                                                                    }
                                                                                                    _35748 = _35747;
                                                                                                }
                                                                                                _35749 = _35748;
                                                                                            }
                                                                                            _35750 = _35749;
                                                                                        }
                                                                                        _35751 = _35750;
                                                                                    }
                                                                                    _35752 = _35751;
                                                                                }
                                                                                _35753 = _35752;
                                                                            }
                                                                            _35754 = _35753;
                                                                        }
                                                                        _35755 = _35754;
                                                                    }
                                                                    _35756 = _35755;
                                                                }
                                                                _35757 = _35756;
                                                            }
                                                            _35758 = _35757;
                                                        }
                                                        _35759 = _35758;
                                                    }
                                                    _35760 = _35759;
                                                }
                                                _35761 = _35760;
                                            }
                                            _35762 = _35761;
                                        }
                                        _35763 = _35762;
                                    }
                                    _35764 = _35763;
                                }
                                _35765 = _35764;
                            }
                            _35766 = _35765;
                        }
                        _35767 = _35766;
                    }
                    _18248 = _35767;
                }
                float _18249 = float(int(_17727));
                float _18250 = _17807 + (-1.0f);
                float _18251 = float(int(_17832));
                float _18252 = _17815 + (-1.0f);
                uint _18258 = min(asuint(asfloat(table_lists.Load<uint>((_481 >> 2u) * 4 + 0))), 999999u);
                uint _18270 = uint(int(_18250));
                uint _18271 = uint(int(_18252));
                float _18272 = 0.5f + _18251;
                float _18273 = 0.5f + _18249;
                bool _18274 = _17688 && (_18249 == _18250);
                uint _18281 = (_377 ? (_17492 ? false : (_17569 ? false : _18274)) : (_17492 ? false : (_17569 ? false : (_17624 && _18274)))) ? 4294967295u : 1u;
                uint _18284 = (int(_17832) < int(0u)) ? _17832 : 0u;
                uint _18286 = (int(_17832) > int(0u)) ? _17832 : 0u;
                uint _18288 = (int(_18286) < int(_18271)) ? _18286 : _18271;
                float _18291 = _17831 * _18272;
                float _18292 = _17823 * _18273;
                uint _18293 = _18281 + _17727;
                bool _18294 = _17688 && (_18251 == _18252);
                uint _18301 = (_377 ? (_17492 ? false : (_17569 ? false : _18294)) : (_17492 ? false : (_17569 ? false : (_17624 && _18294)))) ? 4294967295u : 1u;
                float _18302 = float(int(_18281));
                float _18303 = _18291 * (-2.0f);
                float _18304 = _18303 + 1.0f;
                float _18305 = _18292 * 2.0f;
                float _18306 = _18305 + (-1.0f);
                uint _18308 = (int(_18293) < int(0u)) ? _18293 : 0u;
                uint _18310 = (int(_18293) > int(0u)) ? _18293 : 0u;
                uint _18312 = (int(_18310) < int(_18270)) ? _18310 : _18270;
                uint _18315 = _18301 + _17832;
                uint _18317 = (int(_17727) < int(0u)) ? _17727 : 0u;
                uint _18319 = (int(_17727) > int(0u)) ? _17727 : 0u;
                uint _18321 = (int(_18319) < int(_18270)) ? _18319 : _18270;
                float _18324 = float(int(_18301));
                float _18325 = _18302 + _18302;
                uint _18327 = (int(_18315) < int(0u)) ? _18315 : 0u;
                uint _18329 = (int(_18315) > int(0u)) ? _18315 : 0u;
                uint _18331 = (int(_18329) < int(_18271)) ? _18329 : _18271;
                float _18337 = _18324 + _18324;
                float _18338 = _17823 * _18325;
                float _18339 = _18338 + _18306;
                float _18340 = (-0.0f) - _17823;
                float _18341 = 0.0f * _18340;
                float _18342 = _18341 + _18306;
                float4 _18346 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((_968 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_17727, _17832), 0u));
                uint _18356 = asuint(asfloat(table_lists.Load<uint>((_590 >> 2u) * 4 + 0)));
                uint _18357 = min(_18356, 999999u);
                uint _18366 = asuint(asfloat(view_shifts.Load<uint>((min((min(_18356, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                uint _18367 = 8u + _18366;
                float _18374 = asfloat(heap_ByteAddressBuffer(_18357).Load<uint>((min(((_18367 < _18366) ? 8u : _18367), 2147483584u) >> 2u) * 4 + 0));
                uint _18375 = 12u + _18366;
                uint _18383 = 16u + _18366;
                float _18390 = asfloat(heap_ByteAddressBuffer(_18357).Load<uint>((min(((_18383 < _18366) ? 16u : _18383), 2147483584u) >> 2u) * 4 + 0));
                uint _18391 = 20u + _18366;
                float _18398 = asfloat(heap_ByteAddressBuffer(_18357).Load<uint>((min(((_18391 < _18366) ? 20u : _18391), 2147483584u) >> 2u) * 4 + 0));
                uint _18399 = 24u + _18366;
                float _18406 = asfloat(heap_ByteAddressBuffer(_18357).Load<uint>((min(((_18399 < _18366) ? 24u : _18399), 2147483584u) >> 2u) * 4 + 0));
                uint _18407 = 28u + _18366;
                float _18414 = asfloat(heap_ByteAddressBuffer(_18357).Load<uint>((min(((_18407 < _18366) ? 28u : _18407), 2147483584u) >> 2u) * 4 + 0));
                uint _18415 = 32u + _18366;
                float _18422 = asfloat(heap_ByteAddressBuffer(_18357).Load<uint>((min(((_18415 < _18366) ? 32u : _18415), 2147483584u) >> 2u) * 4 + 0));
                uint _18423 = 36u + _18366;
                float _18430 = asfloat(heap_ByteAddressBuffer(_18357).Load<uint>((min(((_18423 < _18366) ? 36u : _18423), 2147483584u) >> 2u) * 4 + 0));
                float _18431 = 0.0f * _17831;
                float _18432 = _18431 + _18304;
                float _18433 = (-0.0f) - _18337;
                float _18434 = _17831 * _18433;
                float _18435 = _18434 + _18304;
                float _18436 = _17791 * _18435;
                float _18437 = _17783 * _18342;
                float _18438 = _18437 + _18436;
                float _18439 = _17799 + _18438;
                float _18441 = asfloat(heap_ByteAddressBuffer(_18357).Load<uint>((min(((_18375 < _18366) ? 12u : _18375), 2147483584u) >> 2u) * 4 + 0)) + 1.0f;
                float _18442 = _18398 * _18435;
                float _18443 = _18422 * _18435;
                float _18444 = _18398 * _18432;
                float _18445 = _18422 * _18432;
                float _18447 = _18441 - asfloat(2147483647u & asuint(heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((_481 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_17727, _17832), 0u)).x));
                float _18448 = _18390 * _18342;
                float _18449 = _18448 + _18442;
                float _18450 = _18414 * _18342;
                float _18451 = _18450 + _18443;
                float _18452 = _17791 * _18432;
                float _18453 = _18390 * _18339;
                float _18454 = _18453 + _18444;
                float _18455 = 1.0f / _18447;
                float _18456 = _18414 * _18339;
                float _18457 = _18456 + _18445;
                float _18458 = _17783 * _18339;
                float _18459 = _18458 + _18452;
                float _18460 = _18406 + _18454;
                float _18461 = _18430 + _18457;
                float _18462 = _17799 + _18459;
                float _18463 = _18406 + _18449;
                float _18464 = _18374 * _18455;
                float _18465 = _17853 * _18464;
                float _18466 = _18465 + 0.0f;
                float _18468 = _18441 - abs(heap_Texture2D_float4(_18258).Load(int3(uint2((int(_18308) > int(_18312)) ? _18308 : _18312, (int(_18284) > int(_18288)) ? _18284 : _18288), 0u)).x);
                float _18470 = _18441 - abs(heap_Texture2D_float4(_18258).Load(int3(uint2((int(_18317) > int(_18321)) ? _18317 : _18321, (int(_18327) > int(_18331)) ? _18327 : _18331), 0u)).x);
                float _18471 = 255.0f * _18346.x;
                float _18472 = 255.0f * _18346.y;
                float _18473 = 1.0f / _18468;
                float _18474 = 255.0f * _18346.z;
                float _18475 = _17846 * _18464;
                float _18476 = _18475 + 0.0f;
                float _18479 = 1.0f / _18470;
                float _18480 = _17862 * _18464;
                float _18481 = _18480 + 0.0f;
                uint _18482 = asuint(_18481);
                float _18484 = _18430 + _18451;
                uint _18486 = (uint(_18472) << 8u) | uint(_18471);
                float _18487 = _18374 * _18473;
                float _18488 = 1.0f - _18346.w;
                uint _18489 = asuint(_18488);
                float _18492 = _18374 * _18479;
                float _18494 = (-0.0f) - _18481;
                float _18495 = _18487 * _18462;
                float _18496 = _18495 + _18494;
                float _18497 = (-0.0f) - _18476;
                float _18498 = _18487 * _18460;
                float _18499 = _18498 + _18497;
                float _18502 = _18492 * _18463;
                float _18503 = _18502 + _18497;
                float _18506 = (-0.0f) - _18466;
                float _18507 = _18487 * _18461;
                float _18508 = _18507 + _18506;
                float _18509 = _18492 * _18439;
                float _18510 = _18509 + _18494;
                float _18512 = _18496 * _18503;
                float _18513 = 0.00024420025874860584735870361328125f * float(4095u & _18486);
                float _18514 = _18492 * _18484;
                float _18515 = _18514 + _18506;
                float _18516 = _18508 * _18510;
                float _18517 = 0.00024420025874860584735870361328125f * float((((uint(_18474) << 16u) | _18486) >> 12u) & 4095u);
                float _18518 = (-0.0f) - _18512;
                float _18519 = _18499 * _18510;
                float _18520 = _18519 + _18518;
                float _18521 = _18513 * 2.0f;
                float _18522 = _18521 + (-1.0f);
                float _18523 = _18499 * _18515;
                float _18524 = (-0.0f) - _18516;
                float _18525 = _18496 * _18515;
                float _18526 = _18525 + _18524;
                float _18527 = _18517 * 2.0f;
                float _18528 = _18527 + (-1.0f);
                float _18529 = _18520 * _18520;
                float _18531 = (-0.0f) - _18523;
                float _18532 = _18508 * _18503;
                float _18533 = _18532 + _18531;
                float _18535 = 1.0f - abs(_18522);
                float _18537 = _18526 * _18526;
                float _18538 = _18537 + _18529;
                float _18540 = _18535 - abs(_18528);
                float _18542 = _18533 * _18533;
                float _18543 = _18542 + _18538;
                float _18544 = (-0.0f) - _18540;
                float _18550 = clamp(((asuint(_18544) & 2147483647u) == 0u) ? _18544 : max(_18544, _18544), 0.0f, 1.0f);
                float _18551 = rsqrt(_18543);
                bool _18553 = _17688 && (0.0f <= _18528);
                float _18560 = (-0.0f) - _18550;
                float _18563 = _18528 + ((_377 ? (_17492 ? false : (_17569 ? false : _18553)) : (_17492 ? false : (_17569 ? false : (_17624 && _18553)))) ? _18560 : _18550);
                uint _18564 = asuint(_18563);
                bool _18565 = _17688 && (_18281 != _18301);
                float _18574 = _18551 * _18520;
                float _18575 = _18551 * _18526;
                float _18576 = _18551 * _18533;
                bool _18577 = _17688 && (0.0f <= _18522);
                float _18585 = asfloat((_377 ? (_17492 ? false : (_17569 ? false : _18565)) : (_17492 ? false : (_17569 ? false : (_17624 && _18565)))) ? 3212836864u : 1065353216u);
                float _18586 = _18585 * _18574;
                float _18587 = _18585 * _18575;
                float _18588 = _18563 * _18563;
                float _18589 = _18585 * _18576;
                float _18590 = _18522 + ((_377 ? (_17492 ? false : (_17569 ? false : _18577)) : (_17492 ? false : (_17569 ? false : (_17624 && _18577)))) ? _18560 : _18550);
                float _18592 = _18586 * _18586;
                uint _18593 = 7u & _17879;
                float _18594 = _18590 * _18590;
                float _18595 = _18594 + _18588;
                float _18596 = _18587 * _18587;
                float _18597 = _18596 + _18592;
                bool _18598 = 4u == _18593;
                float _18599 = _18540 * _18540;
                float _18600 = _18599 + _18595;
                float _18601 = _18589 * _18589;
                float _18602 = _18601 + _18597;
                float _18603 = rsqrt(_18600);
                float _18605 = rsqrt(_18602);
                float _18606 = _18590 * _18603;
                uint _18607 = asuint(_18606);
                float _18608 = _18563 * _18603;
                uint _18609 = asuint(_18608);
                float _18610 = _18540 * _18603;
                uint _18611 = asuint(_18610);
                float _18612 = _18605 * _18587;
                float _18613 = _18605 * _18586;
                float _18614 = _18605 * _18589;
                bool _18615 = 0u == (128u & _18248);
                bool _18616 = !_18615;
                uint _19541;
                uint _19542;
                uint _19543;
                uint _19544;
                uint _19545;
                uint _19546;
                uint _19547;
                uint _19548;
                uint _19549;
                uint _19550;
                uint _19551;
                if (_377 ? _18616 : (_17624 ? _18616 : true))
                {
                    _19541 = _18055;
                    _19542 = _18048;
                    _19543 = _18042;
                    _19544 = _18046;
                    _19545 = _18248;
                    _19546 = _17918;
                    _19547 = _17946;
                    _19548 = _17948;
                    _19549 = _17950;
                    _19550 = asuint(_17914);
                    _19551 = asuint(_18551);
                }
                else
                {
                    uint _18619 = 9216u & _18248;
                    bool _18620 = 0u == _18619;
                    bool _18621 = !_18620;
                    uint _18916;
                    uint _18917;
                    uint _18918;
                    uint _18919;
                    uint _18920;
                    if (_377 ? _18621 : (_17624 ? _18621 : true))
                    {
                        _18916 = _17918;
                        _18917 = asuint(_17941.x);
                        _18918 = _17946;
                        _18919 = _18619;
                        _18920 = _18564;
                    }
                    else
                    {
                        uint _18624 = 5u & _18248;
                        bool _18625 = 5u == _18624;
                        bool _18627 = _377 ? _18625 : (_17624 && _18625);
                        uint _18628 = _18627 ? _18248 : _18564;
                        uint _18629 = _18627 ? 0u : _18619;
                        uint _18630 = _18627 ? 0u : _18624;
                        uint _35708;
                        uint _35712;
                        uint _35716;
                        uint _35720;
                        uint _35724;
                        if (_377 ? _18625 : (_17624 ? _18625 : true))
                        {
                            _35708 = _18630;
                            _35712 = _18630;
                            _35716 = _17946;
                            _35720 = _18629;
                            _35724 = _18628;
                        }
                        else
                        {
                            uint _18633 = 32769u & _18248;
                            bool _18634 = 32769u == _18633;
                            bool _18636 = _377 ? _18634 : (_17624 && _18634);
                            uint _18637 = _18636 ? _18248 : _18628;
                            uint _18638 = _18636 ? 0u : _18629;
                            uint _18639 = _18636 ? 0u : _18633;
                            uint _35707;
                            uint _35711;
                            uint _35715;
                            uint _35719;
                            uint _35723;
                            if (_377 ? _18634 : (_17624 ? _18634 : true))
                            {
                                _35707 = _18639;
                                _35711 = _18639;
                                _35715 = _17946;
                                _35719 = _18638;
                                _35723 = _18637;
                            }
                            else
                            {
                                uint _18642 = 3u & _18248;
                                bool _18643 = 3u == _18642;
                                bool _18645 = _377 ? _18643 : (_17624 && _18643);
                                uint _18646 = _18645 ? _18248 : _18637;
                                uint _18647 = _18645 ? 0u : _18638;
                                uint _18648 = _18645 ? 0u : _18642;
                                uint _35706;
                                uint _35710;
                                uint _35714;
                                uint _35718;
                                uint _35722;
                                if (_377 ? _18643 : (_17624 ? _18643 : true))
                                {
                                    _35706 = _18648;
                                    _35710 = _18648;
                                    _35714 = _17946;
                                    _35718 = _18647;
                                    _35722 = _18646;
                                }
                                else
                                {
                                    uint _18651 = 4097u & _18248;
                                    bool _18652 = 4097u == _18651;
                                    bool _18654 = _377 ? _18652 : (_17624 && _18652);
                                    uint _18655 = _18654 ? _18248 : _18646;
                                    uint _18656 = _18654 ? 0u : _18647;
                                    uint _18657 = _18654 ? 0u : _18651;
                                    uint _35705;
                                    uint _35709;
                                    uint _35713;
                                    uint _35717;
                                    uint _35721;
                                    if (_377 ? _18652 : (_17624 ? _18652 : true))
                                    {
                                        _35705 = _18657;
                                        _35709 = _18657;
                                        _35713 = _17946;
                                        _35717 = _18656;
                                        _35721 = _18655;
                                    }
                                    else
                                    {
                                        bool _18661 = 12u == (12u & _18248);
                                        bool _18662 = !_18661;
                                        uint _18752;
                                        uint _18753;
                                        uint _18754;
                                        if (_377 ? _18662 : (_17624 ? _18662 : true))
                                        {
                                            _18752 = _17946;
                                            _18753 = _18656;
                                            _18754 = _18655;
                                        }
                                        else
                                        {
                                            bool _18666 = 0u == (32u & _18248);
                                            uint _18669 = (_377 ? _18666 : (_17624 && _18666)) ? 0u : _18656;
                                            uint _18733;
                                            uint _18734;
                                            if (_377 ? _18666 : (_17624 ? _18666 : true))
                                            {
                                                _18733 = _17946;
                                                _18734 = _18669;
                                            }
                                            else
                                            {
                                                float _18672 = 255.0f * _17947;
                                                float _18673 = 255.0f * _17949;
                                                uint _18675 = uint(_18673);
                                                bool _18678 = 32767u < ((_18675 << 8u) + uint(_18672));
                                                bool _18679 = !_18678;
                                                uint _18706;
                                                if (_377 ? _18679 : (_17624 ? _18679 : true))
                                                {
                                                    _18706 = _18669;
                                                }
                                                else
                                                {
                                                    uint _18686 = asuint(asfloat(table_lists.Load<uint>((_497 >> 2u) * 4 + 0)));
                                                    uint _18687 = min(_18686, 999999u);
                                                    uint _18696 = asuint(asfloat(view_shifts.Load<uint>((min((min(_18686, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                                    uint _18697 = 1504u + _18696;
                                                    _18706 = asuint(asfloat(heap_ByteAddressBuffer(_18687).Load<uint>((min(((_18697 < _18696) ? 1504u : _18697), 2147483584u) >> 2u) * 4 + 0)));
                                                }
                                                uint _35741;
                                                uint _35742;
                                                if (_377 ? _18678 : (_17624 ? _18678 : true))
                                                {
                                                    _35741 = _18675;
                                                    _35742 = _18706;
                                                }
                                                else
                                                {
                                                    uint _18713 = asuint(asfloat(table_lists.Load<uint>((_497 >> 2u) * 4 + 0)));
                                                    uint _18714 = min(_18713, 999999u);
                                                    uint _18723 = asuint(asfloat(view_shifts.Load<uint>((min((min(_18713, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                                    uint _18724 = 1508u + _18723;
                                                    _35741 = _18675;
                                                    _35742 = asuint(asfloat(heap_ByteAddressBuffer(_18714).Load<uint>((min(((_18724 < _18723) ? 1508u : _18724), 2147483584u) >> 2u) * 4 + 0)));
                                                }
                                                _18733 = _35741;
                                                _18734 = _35742;
                                            }
                                            bool _18744 = _17688 && (_18615 && (_18620 && (_18625 ? false : (_18634 ? false : (_18643 ? false : (_18652 ? false : (_18661 && (0.0f < _17917))))))));
                                            _18752 = _18733;
                                            _18753 = _18734;
                                            _18754 = (_377 ? (_17492 ? false : (_17569 ? false : _18744)) : (_17492 ? false : (_17569 ? false : (_17624 && _18744)))) ? (16u | _18248) : _18248;
                                        }
                                        uint _18908;
                                        uint _18909;
                                        uint _18910;
                                        uint _18911;
                                        if (_377 ? _18661 : (_17624 ? _18661 : true))
                                        {
                                            _18908 = _17918;
                                            _18909 = _18752;
                                            _18910 = _18753;
                                            _18911 = _18754;
                                        }
                                        else
                                        {
                                            uint _18757 = 10u & _18248;
                                            bool _18758 = 10u == _18757;
                                            bool _18760 = _377 ? _18758 : (_17624 && _18758);
                                            uint _18761 = 16u | _18248;
                                            bool _18763 = 0.0f < _17917;
                                            bool _18772 = _17688 && (_18615 && (_18620 && (_18625 ? false : (_18634 ? false : (_18643 ? false : (_18652 ? false : (_18661 ? false : (_18758 && _18763))))))));
                                            uint _35725;
                                            uint _35726;
                                            uint _35728;
                                            if (_377 ? _18758 : (_17624 ? _18758 : true))
                                            {
                                                _35725 = _17918;
                                                _35726 = _18752;
                                                _35728 = _18760 ? ((_377 ? (_17492 ? false : (_17569 ? false : _18772)) : (_17492 ? false : (_17569 ? false : (_17624 && _18772)))) ? (_18760 ? _18761 : _18757) : _18248) : _18754;
                                            }
                                            else
                                            {
                                                uint _18783 = 32832u & _18248;
                                                bool _18784 = 32832u != _18783;
                                                bool _18785 = !_18784;
                                                uint _18902;
                                                uint _18903;
                                                uint _18904;
                                                if (_377 ? _18785 : (_17624 ? _18785 : true))
                                                {
                                                    _18902 = 0u;
                                                    _18903 = _18783;
                                                    _18904 = _18248;
                                                }
                                                else
                                                {
                                                    uint _18788 = 4096u & _18248;
                                                    bool _18789 = 0u == _18788;
                                                    bool _18790 = !_18789;
                                                    uint _18869;
                                                    uint _18870;
                                                    uint _18871;
                                                    if (_377 ? _18790 : (_17624 ? _18790 : true))
                                                    {
                                                        _18869 = _18788;
                                                        _18870 = _18783;
                                                        _18871 = _18248;
                                                    }
                                                    else
                                                    {
                                                        uint _18793 = 16u & _18248;
                                                        bool _18794 = 0u == _18793;
                                                        bool _18795 = !_18794;
                                                        uint _18842;
                                                        uint _18843;
                                                        uint _18844;
                                                        if (_377 ? _18795 : (_17624 ? _18795 : true))
                                                        {
                                                            _18842 = _18793;
                                                            _18843 = _18783;
                                                            _18844 = _18248;
                                                        }
                                                        else
                                                        {
                                                            uint _18798 = 16896u & _18248;
                                                            bool _18799 = 0u == _18798;
                                                            bool _18800 = !_18799;
                                                            uint _35738;
                                                            uint _35739;
                                                            uint _35740;
                                                            if (_377 ? _18800 : (_17624 ? _18800 : true))
                                                            {
                                                                _35738 = 0u;
                                                                _35739 = _18798;
                                                                _35740 = _18248;
                                                            }
                                                            else
                                                            {
                                                                uint _18803 = 1u & _18248;
                                                                bool _18804 = 0u == _18803;
                                                                bool _18807 = _377 ? _18804 : (_17624 && _18804);
                                                                uint _18808 = _18807 ? _18761 : _18798;
                                                                bool _18823 = _17688 && (_18615 && (_18620 && (_18625 ? false : (_18634 ? false : (_18643 ? false : (_18652 ? false : (_18661 ? false : (_18758 ? false : (_18784 && (_18789 && (_18794 && (_18799 && (_18804 && ((0u != _18248) && _18763))))))))))))));
                                                                bool _18829 = _377 ? (_17492 ? false : (_17569 ? false : _18823)) : (_17492 ? false : (_17569 ? false : (_17624 && _18823)));
                                                                bool _18834 = !_18804;
                                                                bool _18836 = _377 ? _18834 : (_17624 && _18834);
                                                                _35738 = _18836 ? 0u : (_18807 ? (_18829 ? _17918 : 0u) : _18803);
                                                                _35739 = _18808;
                                                                _35740 = _18836 ? _18248 : (_18807 ? (_18829 ? _18808 : _18248) : _18248);
                                                            }
                                                            _18842 = _35738;
                                                            _18843 = _35739;
                                                            _18844 = _35740;
                                                        }
                                                        uint _35735;
                                                        uint _35736;
                                                        uint _35737;
                                                        if (_377 ? _18794 : (_17624 ? _18794 : true))
                                                        {
                                                            _35735 = _18842;
                                                            _35736 = _18843;
                                                            _35737 = _18844;
                                                        }
                                                        else
                                                        {
                                                            bool _18847 = 27u == _17953;
                                                            bool _18849 = _377 ? _18847 : (_17624 && _18847);
                                                            float _18850 = 255.0f * _17917;
                                                            float _18864 = 0.066666670143604278564453125f * asfloat(_18849 ? asuint(float((_18849 ? (((_18849 ? uint(asfloat(_18849 ? asuint(_18850) : _17918)) : _17918) >> 4u) & 15u) : _17918) & 255u)) : _17918);
                                                            _35735 = _18849 ? asuint(_18864) : _17918;
                                                            _35736 = _18843;
                                                            _35737 = _18248;
                                                        }
                                                        _18869 = _35735;
                                                        _18870 = _35736;
                                                        _18871 = _35737;
                                                    }
                                                    uint _35730;
                                                    uint _35732;
                                                    uint _35734;
                                                    if (_377 ? _18789 : (_17624 ? _18789 : true))
                                                    {
                                                        _35730 = _18869;
                                                        _35732 = _18870;
                                                        _35734 = _18871;
                                                    }
                                                    else
                                                    {
                                                        bool _18877 = !(1u == (1u & (_18248 >> 17u)));
                                                        uint _35729;
                                                        uint _35731;
                                                        uint _35733;
                                                        if (_377 ? _18877 : (_17624 ? _18877 : true))
                                                        {
                                                            _35729 = 0u;
                                                            _35731 = _18870;
                                                            _35733 = _18248;
                                                        }
                                                        else
                                                        {
                                                            float _18881 = 255.0f * _17917;
                                                            uint _18884 = 1u & (_18248 >> 4u);
                                                            uint _18885 = uint((_17917 == 0.0f) ? 0.0f : _18881);
                                                            bool _18886 = 1u == _18884;
                                                            bool _18888 = _377 ? _18886 : (_17624 && _18886);
                                                            float _18897 = 0.066666670143604278564453125f * asfloat(_18888 ? asuint(float((_18888 ? ((_18885 >> 4u) & 15u) : _18885) & 255u)) : _18885);
                                                            _35729 = _18888 ? asuint(_18897) : 0u;
                                                            _35731 = _18884;
                                                            _35733 = _18248;
                                                        }
                                                        _35730 = _35729;
                                                        _35732 = _35731;
                                                        _35734 = _35733;
                                                    }
                                                    _18902 = _35730;
                                                    _18903 = _35732;
                                                    _18904 = _35734;
                                                }
                                                _35725 = _18902;
                                                _35726 = _18903;
                                                _35728 = _18904;
                                            }
                                            _18908 = _35725;
                                            _18909 = _35726;
                                            _18910 = 0u;
                                            _18911 = _35728;
                                        }
                                        _35705 = _18908;
                                        _35709 = _18908;
                                        _35713 = _18909;
                                        _35717 = _18910;
                                        _35721 = _18911;
                                    }
                                    _35706 = _35705;
                                    _35710 = _35709;
                                    _35714 = _35713;
                                    _35718 = _35717;
                                    _35722 = _35721;
                                }
                                _35707 = _35706;
                                _35711 = _35710;
                                _35715 = _35714;
                                _35719 = _35718;
                                _35723 = _35722;
                            }
                            _35708 = _35707;
                            _35712 = _35711;
                            _35716 = _35715;
                            _35720 = _35719;
                            _35724 = _35723;
                        }
                        _18916 = _35708;
                        _18917 = _35712;
                        _18918 = _35716;
                        _18919 = _35720;
                        _18920 = _35724;
                    }
                    uint _35655;
                    uint _35656;
                    uint _35657;
                    uint _35658;
                    uint _35659;
                    uint _35660;
                    uint _35663;
                    uint _35665;
                    if (_377 ? _18620 : (_17624 ? _18620 : true))
                    {
                        _35655 = _18055;
                        _35656 = _18048;
                        _35657 = _18042;
                        _35658 = _18046;
                        _35659 = _18920;
                        _35660 = _18916;
                        _35663 = _17950;
                        _35665 = _18919;
                    }
                    else
                    {
                        float _18935 = _17807 * _17834;
                        float _18936 = _18935 + _17833;
                        uint _18937 = uint(_18936);
                        uint _18945 = (1u << (_18937 & 31u)) & asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_110 + 416u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(min((_18937 >> 5u), 134217727u)).x);
                        uint _18946 = 8192u & _18248;
                        bool _18947 = 0u != _18945;
                        bool _18948 = 0u == _18946;
                        bool _18949 = !_18948;
                        uint _19404;
                        uint _19405;
                        uint _19406;
                        uint _19407;
                        uint _19408;
                        uint _19409;
                        uint _19410;
                        uint _19411;
                        uint _19412;
                        uint _19413;
                        uint _19414;
                        uint _19415;
                        uint _19416;
                        uint _19417;
                        uint _19418;
                        if (_377 ? _18949 : (_17624 ? _18949 : true))
                        {
                            _19404 = _18055;
                            _19405 = _18946;
                            _19406 = _18917;
                            _19407 = _17950;
                            _19408 = _18919;
                            _19409 = _17930;
                            _19410 = _18607;
                            _19411 = _18609;
                            _19412 = _18611;
                            _19413 = asuint(_18603);
                            _19414 = _18920;
                            _19415 = asuint(_18503);
                            _19416 = asuint(_18540);
                            _19417 = asuint(_18590);
                            _19418 = asuint(_18439);
                        }
                        else
                        {
                            bool _18954 = 1u == (1u & (_18248 >> 10u));
                            bool _18955 = !_18954;
                            uint _35678;
                            uint _35680;
                            uint _35681;
                            uint _35682;
                            uint _35683;
                            uint _35684;
                            uint _35685;
                            uint _35686;
                            uint _35687;
                            uint _35688;
                            uint _35689;
                            uint _35690;
                            uint _35691;
                            uint _35692;
                            if (_377 ? _18955 : (_17624 ? _18955 : true))
                            {
                                _35678 = _18055;
                                _35680 = _18917;
                                _35681 = _17950;
                                _35682 = 0u;
                                _35683 = _17930;
                                _35684 = _18607;
                                _35685 = _18609;
                                _35686 = _18611;
                                _35687 = 0u;
                                _35688 = _18248;
                                _35689 = 0u;
                                _35690 = _18042;
                                _35691 = _18046;
                                _35692 = _18048;
                            }
                            else
                            {
                                uint _18962 = asuint(asfloat(table_lists.Load<uint>((_497 >> 2u) * 4 + 0)));
                                uint _18963 = min(_18962, 999999u);
                                uint _18972 = asuint(asfloat(view_shifts.Load<uint>((min((min(_18962, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                float _18974 = 255.0f * asfloat(_18918);
                                float _18976 = 255.0f * asfloat(_18917);
                                float _18977 = 255.0f * _17929;
                                uint _18978 = uint(_18974);
                                uint _18986 = ((_18978 << 8u) & 1792u) | uint(_18976);
                                uint _18988 = 1500u + _18972;
                                bool _19001 = _17688 && (_18615 && (_18620 ? false : (_18948 && (_18954 && (0u == (8u & _18978))))));
                                bool _19010 = !(2047u != _18986);
                                uint _19210;
                                uint _19211;
                                uint _19212;
                                uint _19213;
                                uint _19214;
                                uint _19215;
                                uint _19216;
                                uint _19217;
                                uint _19218;
                                uint _19219;
                                uint _19220;
                                uint _19221;
                                if (_377 ? _19010 : (_17624 ? _19010 : true))
                                {
                                    _19210 = 0u;
                                    _19211 = 0u;
                                    _19212 = 1065353216u;
                                    _19213 = 0u;
                                    _19214 = 1065353216u;
                                    _19215 = _18048;
                                    _19216 = 0u;
                                    _19217 = 0u;
                                    _19218 = 0u;
                                    _19219 = 1065353216u;
                                    _19220 = _18046;
                                    _19221 = _18042;
                                }
                                else
                                {
                                    uint _19021 = asuint(asfloat(table_lists.Load<uint>((min((((_110 + 992u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                    uint _19022 = min(_19021, 999999u);
                                    uint _19031 = asuint(asfloat(view_shifts.Load<uint>((min((min(_19021, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                    uint _19032 = _18986 * 32u;
                                    uint _19033 = _19032 + _19031;
                                    uint _19037 = min(((_19033 < _19031) ? _19032 : _19033), 2147483584u) >> 2u;
                                    float3 _19047 = asfloat(uint3(heap_ByteAddressBuffer(_19022).Load<uint>(_19037 * 4 + 0), heap_ByteAddressBuffer(_19022).Load<uint>((_19037 + 1u) * 4 + 0), heap_ByteAddressBuffer(_19022).Load<uint>((_19037 + 2u) * 4 + 0)));
                                    float _19048 = _19047.x;
                                    float _19049 = _19047.y;
                                    float _19050 = _19047.z;
                                    uint _19051 = _19032 + 12u;
                                    uint _19052 = _19051 + _19031;
                                    uint _19056 = min(((_19052 < _19031) ? _19051 : _19052), 2147483584u) >> 2u;
                                    float3 _19066 = asfloat(uint3(heap_ByteAddressBuffer(_19022).Load<uint>(_19056 * 4 + 0), heap_ByteAddressBuffer(_19022).Load<uint>((_19056 + 1u) * 4 + 0), heap_ByteAddressBuffer(_19022).Load<uint>((_19056 + 2u) * 4 + 0)));
                                    float _19067 = _19066.x;
                                    uint _19068 = asuint(_19067);
                                    float _19069 = _19066.y;
                                    uint _19070 = asuint(_19069);
                                    float _19071 = _19066.z;
                                    uint _19072 = asuint(_19071);
                                    float _19073 = _19049 * _19069;
                                    float _19074 = _19048 * _19067;
                                    float _19075 = _19074 + _19073;
                                    float _19076 = _19050 * _19071;
                                    float _19077 = _19076 + _19075;
                                    float _19078 = (-0.0f) - _19069;
                                    float _19079 = _19078 * _19077;
                                    float _19080 = _19079 + _19049;
                                    float _19081 = (-0.0f) - _19067;
                                    float _19082 = _19081 * _19077;
                                    float _19083 = _19082 + _19048;
                                    float _19084 = (-0.0f) - _19071;
                                    float _19085 = _19084 * _19077;
                                    float _19086 = _19085 + _19050;
                                    float _19087 = _19080 * _19080;
                                    float _19088 = _19083 * _19083;
                                    float _19089 = _19088 + _19087;
                                    float _19090 = _19086 * _19086;
                                    float _19091 = _19090 + _19089;
                                    float _19092 = rsqrt(_19091);
                                    float _19093 = _19083 * _19092;
                                    uint _19094 = asuint(_19093);
                                    float _19095 = _19080 * _19092;
                                    uint _19096 = asuint(_19095);
                                    float _19097 = _19086 * _19092;
                                    uint _19098 = asuint(_19097);
                                    float _19099 = _19048 * _19071;
                                    float _19100 = _19050 * _19069;
                                    float _19101 = (-0.0f) - _19099;
                                    float _19102 = _19050 * _19067;
                                    float _19103 = _19102 + _19101;
                                    float _19104 = (-0.0f) - _19100;
                                    float _19105 = _19049 * _19071;
                                    float _19106 = _19105 + _19104;
                                    float _19107 = _19049 * _19067;
                                    float _19108 = _19103 * _19103;
                                    float _19109 = (-0.0f) - _19107;
                                    float _19110 = _19048 * _19069;
                                    float _19111 = _19110 + _19109;
                                    float _19112 = _19106 * _19106;
                                    float _19113 = _19112 + _19108;
                                    float _19114 = _19111 * _19111;
                                    float _19115 = _19114 + _19113;
                                    float _19116 = rsqrt(_19115);
                                    float _19117 = _19116 * _19106;
                                    uint _19118 = asuint(_19117);
                                    float _19119 = _19116 * _19103;
                                    uint _19120 = asuint(_19119);
                                    float _19121 = _19116 * _19111;
                                    uint _19122 = asuint(_19121);
                                    bool _19124 = !(1.0f > _17947);
                                    uint _35693;
                                    uint _35694;
                                    uint _35695;
                                    uint _35696;
                                    uint _35697;
                                    uint _35698;
                                    uint _35699;
                                    uint _35700;
                                    uint _35701;
                                    uint _35702;
                                    uint _35703;
                                    uint _35704;
                                    if (_377 ? _19124 : (_17624 ? _19124 : true))
                                    {
                                        _35693 = _19068;
                                        _35694 = _19070;
                                        _35695 = _19072;
                                        _35696 = _19098;
                                        _35697 = _19094;
                                        _35698 = _18048;
                                        _35699 = _19096;
                                        _35700 = _19122;
                                        _35701 = _19118;
                                        _35702 = _19120;
                                        _35703 = _18046;
                                        _35704 = _18042;
                                    }
                                    else
                                    {
                                        float _19127 = 1.0f - _17947;
                                        uint _19136 = asuint(asfloat(table_lists.Load<uint>((min((((_110 + 5568u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                        bool _19138 = (_19136 >> 31u) != 0u;
                                        uint _19142 = min((_19138 ? 606783u : _19136), 999999u);
                                        uint _19146 = min(((_19138 ? (_19136 << 4u) : 0u) + 48u), 2147483584u) >> 2u;
                                        float4 _19154 = asfloat(uint4(_141, _141, heap_ByteAddressBuffer(_19142).Load<uint>((_19146 + 2u) * 4 + 0), heap_ByteAddressBuffer(_19142).Load<uint>((_19146 + 3u) * 4 + 0)));
                                        float _19155 = _19154.z;
                                        float _19156 = _19154.w;
                                        float _19169 = _19156 * _17914;
                                        float _19170 = _19156 * _17916;
                                        float4 _19173 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_110 + 1472u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).SampleLevel(_72, float2(_19169, _19170), 0.0f);
                                        float _19177 = _19173.y * 2.0f;
                                        float _19178 = _19177 + (-1.0f);
                                        float _19179 = _19173.x * 2.0f;
                                        float _19180 = _19179 + (-1.0f);
                                        float _19181 = _19155 * _19178;
                                        float _19182 = _19155 * _19180;
                                        float _19183 = _19119 * _19181;
                                        float _19184 = _19117 * _19181;
                                        float _19185 = _19121 * _19181;
                                        float _19186 = _19095 * _19182;
                                        float _19187 = _19186 + _19183;
                                        float _19188 = _19093 * _19182;
                                        float _19189 = _19188 + _19184;
                                        float _19190 = _19097 * _19182;
                                        float _19191 = _19190 + _19185;
                                        float _19192 = _19127 * _19187;
                                        float _19193 = _19192 + _18045;
                                        float _19194 = _19127 * _19189;
                                        float _19195 = _19194 + _18041;
                                        float _19196 = _19127 * _19191;
                                        float _19197 = _19196 + _18047;
                                        float _19198 = _19193 * _19193;
                                        float _19199 = _19195 * _19195;
                                        float _19200 = _19199 + _19198;
                                        float _19201 = _19197 * _19197;
                                        float _19202 = _19201 + _19200;
                                        float _19203 = rsqrt(_19202);
                                        float _19204 = _19203 * _19195;
                                        float _19206 = _19203 * _19193;
                                        float _19208 = _19203 * _19197;
                                        _35693 = _19068;
                                        _35694 = _19070;
                                        _35695 = _19072;
                                        _35696 = _19098;
                                        _35697 = _19094;
                                        _35698 = asuint(_19208);
                                        _35699 = _19096;
                                        _35700 = _19122;
                                        _35701 = _19118;
                                        _35702 = _19120;
                                        _35703 = asuint(_19206);
                                        _35704 = asuint(_19204);
                                    }
                                    _19210 = _35693;
                                    _19211 = _35694;
                                    _19212 = _35695;
                                    _19213 = _35696;
                                    _19214 = _35697;
                                    _19215 = _35698;
                                    _19216 = _35699;
                                    _19217 = _35700;
                                    _19218 = _35701;
                                    _19219 = _35702;
                                    _19220 = _35703;
                                    _19221 = _35704;
                                }
                                float _19222 = asfloat(_19221);
                                float _19223 = _18606 - _19222;
                                float _19224 = asfloat(_19220);
                                float _19225 = _18608 - _19224;
                                float _19226 = asfloat(_19215);
                                float _19227 = _18610 - _19226;
                                float _19228 = asfloat((_377 ? (_17492 ? false : (_17569 ? false : _19001)) : (_17492 ? false : (_17569 ? false : (_17624 && _19001)))) ? _17948 : 0u);
                                float _19230 = _18488 * _19223;
                                float _19231 = _19230 + _19222;
                                float _19232 = _18488 * _19225;
                                float _19233 = _19232 + _19224;
                                float _19234 = _18488 * _19227;
                                float _19235 = _19234 + _19226;
                                float _19236 = _19233 * _19233;
                                float _19237 = _19231 * _19231;
                                float _19238 = _19237 + _19236;
                                float _19239 = _19235 * _19235;
                                float _19240 = _19239 + _19238;
                                float _19241 = rsqrt(_19240);
                                float _19242 = _19231 * _19241;
                                float _19244 = _19233 * _19241;
                                float _19246 = _19235 * _19241;
                                bool _19249 = (0.01960784383118152618408203125f < _19228) ? _19010 : true;
                                uint _19383;
                                uint _19384;
                                uint _19385;
                                uint _19386;
                                uint _19387;
                                uint _19388;
                                uint _19389;
                                if (_377 ? _19249 : (_17624 ? _19249 : true))
                                {
                                    _19383 = _19211;
                                    _19384 = _18986;
                                    _19385 = _19214;
                                    _19386 = 1u | _18248;
                                    _19387 = _18042;
                                    _19388 = _18046;
                                    _19389 = _18048;
                                }
                                else
                                {
                                    float _19252 = _17916 * 2.0f;
                                    float _19253 = _19252 + (-1.0f);
                                    float _19254 = _17914 * 2.0f;
                                    float _19255 = _19254 + (-1.0f);
                                    float _19257 = _19253 * asfloat(_19219);
                                    float _19258 = _19253 * _19253;
                                    float _19260 = _19253 * asfloat(_19218);
                                    float _19262 = _19253 * asfloat(_19217);
                                    float _19264 = _19255 * asfloat(_19216);
                                    float _19265 = _19264 + _19257;
                                    float _19266 = _19255 * _19255;
                                    float _19267 = _19266 + _19258;
                                    float _19269 = _19255 * asfloat(_19214);
                                    float _19270 = _19269 + _19260;
                                    float _19272 = _19255 * asfloat(_19213);
                                    float _19273 = _19272 + _19262;
                                    float _19274 = _19265 * _19265;
                                    uint _19284 = asuint(asfloat(table_lists.Load<uint>((min((((_110 + 5568u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                    bool _19286 = (_19284 >> 31u) != 0u;
                                    uint _19290 = min((_19286 ? 606783u : _19284), 999999u);
                                    uint _19294 = min(((_19286 ? (_19284 << 4u) : 0u) + 80u), 2147483584u) >> 2u;
                                    float3 _19304 = asfloat(uint3(heap_ByteAddressBuffer(_19290).Load<uint>(_19294 * 4 + 0), heap_ByteAddressBuffer(_19290).Load<uint>((_19294 + 1u) * 4 + 0), heap_ByteAddressBuffer(_19290).Load<uint>((_19294 + 2u) * 4 + 0)));
                                    float _19306 = _19304.y;
                                    float _19308 = _19270 * _19270;
                                    float _19309 = _19308 + _19274;
                                    float _19310 = _19273 * _19273;
                                    float _19311 = _19310 + _19309;
                                    float _19312 = sqrt(_19267) * _19304.x;
                                    float _19316 = (-0.0f) - rsqrt(_19311);
                                    float _19317 = asfloat(_19211);
                                    float _19318 = (-0.0f) - _19317;
                                    float _19319 = _19265 * _19316;
                                    float _19320 = _19319 + _19318;
                                    float _19321 = asfloat(_19210);
                                    float _19322 = (-0.0f) - _19321;
                                    float _19323 = _19270 * _19316;
                                    float _19324 = _19323 + _19322;
                                    float _19325 = asfloat(_19212);
                                    float _19326 = (-0.0f) - _19325;
                                    float _19327 = _19273 * _19316;
                                    float _19328 = _19327 + _19326;
                                    float _19329 = _19304.z * log2(clamp(_19312, 0.0f, 1.0f));
                                    float _19330 = _19306 * _19320;
                                    float _19331 = _19330 + _19317;
                                    float _19332 = _19306 * _19324;
                                    float _19333 = _19332 + _19321;
                                    float _19334 = _19306 * _19328;
                                    float _19335 = _19334 + _19325;
                                    float _19336 = exp2(_19329);
                                    float _19338 = _19317 - _19331;
                                    float _19339 = _19321 - _19333;
                                    float _19340 = _19338 * _19336;
                                    float _19341 = _19340 + _19331;
                                    float _19342 = _19325 - _19335;
                                    float _19343 = _19339 * _19336;
                                    float _19344 = _19343 + _19333;
                                    float _19345 = _19341 * _19341;
                                    float _19346 = _19342 * _19336;
                                    float _19347 = _19346 + _19335;
                                    float _19348 = _19344 * _19344;
                                    float _19349 = _19348 + _19345;
                                    float _19350 = _19347 * _19347;
                                    float _19351 = _19350 + _19349;
                                    float _19352 = rsqrt(_19351);
                                    float _19353 = (-0.0f) - _18045;
                                    float _19354 = _19341 * _19352;
                                    float _19355 = _19354 + _19353;
                                    float _19356 = (-0.0f) - _18041;
                                    float _19357 = _19344 * _19352;
                                    float _19358 = _19357 + _19356;
                                    float _19359 = (-0.0f) - _18047;
                                    float _19360 = _19347 * _19352;
                                    float _19361 = _19360 + _19359;
                                    float _19364 = _19228 * _19355;
                                    float _19365 = _19364 + _18045;
                                    float _19367 = _19228 * _19358;
                                    float _19368 = _19367 + _18041;
                                    float _19369 = _19365 * _19365;
                                    float _19370 = _19228 * _19361;
                                    float _19371 = _19370 + _18047;
                                    float _19372 = _19368 * _19368;
                                    float _19373 = _19372 + _19369;
                                    float _19374 = _19371 * _19371;
                                    float _19375 = _19374 + _19373;
                                    float _19376 = rsqrt(_19375);
                                    float _19377 = _19376 * _19368;
                                    float _19379 = _19376 * _19365;
                                    float _19381 = _19376 * _19371;
                                    _19383 = asuint(_19365);
                                    _19384 = asuint(_19336);
                                    _19385 = asuint(_19361);
                                    _19386 = 2053u | _18248;
                                    _19387 = asuint(_19377);
                                    _19388 = asuint(_19379);
                                    _19389 = asuint(_19381);
                                }
                                _35678 = 0u;
                                _35680 = _19383;
                                _35681 = _19384;
                                _35682 = asuint(asfloat(heap_ByteAddressBuffer(_18963).Load<uint>((min(((_18988 < _18972) ? 1500u : _18988), 2147483584u) >> 2u) * 4 + 0)));
                                _35683 = _19385;
                                _35684 = asuint(_19242);
                                _35685 = asuint(_19244);
                                _35686 = asuint(_19246);
                                _35687 = (uint(_18977) >> 6u) & 1u;
                                _35688 = _19386;
                                _35689 = _18489;
                                _35690 = _19387;
                                _35691 = _19388;
                                _35692 = _19389;
                            }
                            _19404 = _35678;
                            _19405 = 0u;
                            _19406 = _35680;
                            _19407 = _35681;
                            _19408 = _35682;
                            _19409 = _35683;
                            _19410 = _35684;
                            _19411 = _35685;
                            _19412 = _35686;
                            _19413 = _35687;
                            _19414 = _35688;
                            _19415 = _35689;
                            _19416 = _35690;
                            _19417 = _35691;
                            _19418 = _35692;
                        }
                        uint _19483;
                        uint _19484;
                        uint _19485;
                        uint _19486;
                        uint _19487;
                        uint _19488;
                        uint _19489;
                        uint _19490;
                        uint _19491;
                        uint _19492;
                        uint _19493;
                        uint _19494;
                        if (_377 ? _18948 : (_17624 ? _18948 : true))
                        {
                            _19483 = _19404;
                            _19484 = _19405;
                            _19485 = _19408;
                            _19486 = _19410;
                            _19487 = _19411;
                            _19488 = _19412;
                            _19489 = _19413;
                            _19490 = _19414;
                            _19491 = _19415;
                            _19492 = _19416;
                            _19493 = _19417;
                            _19494 = _19418;
                        }
                        else
                        {
                            float _19422 = 255.0f * asfloat(_19406);
                            uint _19423 = 16u | _18248;
                            uint _19424 = uint(_19422);
                            bool _19427 = _17688 && (_18615 && (_18620 ? false : _18947));
                            uint _19435 = 127u & _19424;
                            bool _19438 = 0u != ((_19424 & 128u) | _18945);
                            bool _19440 = _377 ? _19438 : (_17624 && _19438);
                            float _19442 = 255.0f * asfloat(_19409);
                            uint _19450 = _19440 ? (((_19440 ? uint(asfloat(_19440 ? asuint(_19442) : _18248)) : _18248) >> 6u) & 1u) : 0u;
                            bool _19451 = !_18947;
                            uint _35667;
                            uint _35668;
                            uint _35669;
                            uint _35670;
                            uint _35671;
                            uint _35672;
                            uint _35673;
                            uint _35674;
                            uint _35675;
                            uint _35676;
                            uint _35677;
                            if (_377 ? _19451 : (_17624 ? _19451 : true))
                            {
                                _35667 = _19407;
                                _35668 = _19435;
                                _35669 = _19410;
                                _35670 = _19411;
                                _35671 = _19412;
                                _35672 = _19450;
                                _35673 = _19423;
                                _35674 = 0u;
                                _35675 = _18042;
                                _35676 = _18046;
                                _35677 = _18048;
                            }
                            else
                            {
                                float _19455 = asfloat(_19411) - _18045;
                                float _19457 = asfloat(_19410) - _18041;
                                float _19459 = asfloat(_19412) - _18047;
                                float _19460 = asfloat((_377 ? (_17492 ? false : (_17569 ? false : _19427)) : (_17492 ? false : (_17569 ? false : (_17624 && _19427)))) ? _18489 : 0u);
                                float _19461 = _19455 * _19460;
                                float _19462 = _19461 + _18045;
                                float _19463 = _19457 * _19460;
                                float _19464 = _19463 + _18041;
                                float _19465 = _19459 * _19460;
                                float _19466 = _19465 + _18047;
                                float _19467 = _19462 * _19462;
                                float _19468 = _19464 * _19464;
                                float _19469 = _19468 + _19467;
                                float _19470 = _19466 * _19466;
                                float _19471 = _19470 + _19469;
                                float _19472 = rsqrt(_19471);
                                float _19473 = _19464 * _19472;
                                float _19475 = _19462 * _19472;
                                float _19477 = _19466 * _19472;
                                _35667 = _19407;
                                _35668 = _19435;
                                _35669 = asuint(_19473);
                                _35670 = asuint(_19475);
                                _35671 = asuint(_19477);
                                _35672 = _19450;
                                _35673 = _19423;
                                _35674 = _18489;
                                _35675 = _18042;
                                _35676 = _18046;
                                _35677 = _18048;
                            }
                            _19483 = 0u;
                            _19484 = _35667;
                            _19485 = _35668;
                            _19486 = _35669;
                            _19487 = _35670;
                            _19488 = _35671;
                            _19489 = _35672;
                            _19490 = _35673;
                            _19491 = _35674;
                            _19492 = _35675;
                            _19493 = _35676;
                            _19494 = _35677;
                        }
                        bool _19499 = (0u == _19489) || (0u == ((_19490 & 1024u) | _18945));
                        uint _19530;
                        uint _19531;
                        uint _19532;
                        if (_377 ? _19499 : (_17624 ? _19499 : true))
                        {
                            _19530 = _19492;
                            _19531 = _19493;
                            _19532 = _19494;
                        }
                        else
                        {
                            float _19503 = asfloat(_19493);
                            float _19504 = asfloat(_19487) - _19503;
                            float _19506 = asfloat(_19492);
                            float _19507 = asfloat(_19486) - _19506;
                            float _19509 = asfloat(_19494);
                            float _19510 = asfloat(_19488) - _19509;
                            float _19511 = asfloat(_19491);
                            float _19512 = _19504 * _19511;
                            float _19513 = _19512 + _19503;
                            float _19514 = _19507 * _19511;
                            float _19515 = _19514 + _19506;
                            float _19516 = _19510 * _19511;
                            float _19517 = _19516 + _19509;
                            float _19518 = _19513 * _19513;
                            float _19519 = _19515 * _19515;
                            float _19520 = _19519 + _19518;
                            float _19521 = _19517 * _19517;
                            float _19522 = _19521 + _19520;
                            float _19523 = rsqrt(_19522);
                            float _19524 = _19515 * _19523;
                            float _19526 = _19513 * _19523;
                            float _19528 = _19517 * _19523;
                            _19530 = asuint(_19524);
                            _19531 = asuint(_19526);
                            _19532 = asuint(_19528);
                        }
                        _35655 = _19483;
                        _35656 = _19532;
                        _35657 = _19530;
                        _35658 = _19531;
                        _35659 = _19490;
                        _35660 = _19484;
                        _35663 = _19407;
                        _35665 = _19485;
                    }
                    _19541 = _35655;
                    _19542 = _35656;
                    _19543 = _35657;
                    _19544 = _35658;
                    _19545 = _35659;
                    _19546 = _35660;
                    _19547 = 0u;
                    _19548 = 0u;
                    _19549 = _35663;
                    _19550 = 1065353216u;
                    _19551 = _35665;
                }
                uint _19606;
                uint _19607;
                uint _19608;
                uint _19609;
                if (_377 ? _18615 : (_17624 ? _18615 : true))
                {
                    _19606 = _19547;
                    _19607 = _19548;
                    _19608 = _19550;
                    _19609 = _19551;
                }
                else
                {
                    float _19555 = asfloat(_19548) * 2.0f;
                    float _19556 = _19555 + (-1.0f);
                    float _19558 = asfloat(_19549) * 2.0f;
                    float _19559 = _19558 + (-1.0f);
                    float _19561 = 1.0f - abs(_19556);
                    float _19564 = _19561 - abs(_19559);
                    float _19565 = (-0.0f) - _19564;
                    float _19571 = clamp(((asuint(_19565) & 2147483647u) == 0u) ? _19565 : max(_19565, _19565), 0.0f, 1.0f);
                    bool _19573 = _17688 && (_18615 ? false : (0.0f <= _19559));
                    float _19580 = (-0.0f) - _19571;
                    float _19583 = _19559 + ((_377 ? (_17492 ? false : (_17569 ? false : _19573)) : (_17492 ? false : (_17569 ? false : (_17624 && _19573)))) ? _19580 : _19571);
                    bool _19585 = _17688 && (_18615 ? false : (0.0f <= _19556));
                    float _19593 = _19583 * _19583;
                    float _19594 = _19556 + ((_377 ? (_17492 ? false : (_17569 ? false : _19585)) : (_17492 ? false : (_17569 ? false : (_17624 && _19585)))) ? _19580 : _19571);
                    float _19595 = _19594 * _19594;
                    float _19596 = _19595 + _19593;
                    float _19597 = _19564 * _19564;
                    float _19598 = _19597 + _19596;
                    float _19599 = rsqrt(_19598);
                    float _19600 = _19583 * _19599;
                    float _19602 = _19594 * _19599;
                    float _19604 = _19564 * _19599;
                    _19606 = asuint(_19602);
                    _19607 = asuint(_19600);
                    _19608 = asuint(_19604);
                    _19609 = 0u;
                }
                bool _19611 = 5u == _18593;
                bool _19612 = _17815 <= _17834;
                bool _19613 = _17807 <= _17833;
                bool _19616 = _17688 && (_19611 || (0u == (128u & _19545)));
                bool _19622 = _377 ? (_17492 ? false : (_17569 ? false : _19616)) : (_17492 ? false : (_17569 ? false : (_17624 && _19616)));
                bool _19626 = _19612 || _19613;
                uint _30577;
                uint _30578;
                uint _30579;
                uint _30580;
                uint _30581;
                bool _35317;
                bool _36553;
                if (_377 ? _19626 : (_17624 ? _19626 : true))
                {
                    _30577 = _17453;
                    _30578 = _17953;
                    _30579 = 3296329728u;
                    _30580 = _18482;
                    _30581 = 0u;
                    _36553 = _36543;
                    _35317 = true;
                }
                else
                {
                    uint _35465;
                    uint _35473;
                    uint _35481;
                    uint _35489;
                    uint _35497;
                    bool _36552;
                    bool _36660;
                    // Departure from the translation: the record bit for every lane, as the console's s_cselect of EXEC makes it
                    // (0x885C-0x88AC); the translation tests the lane's bit of the bit's value, which holds lane 0 alone.
                    if (_17688)
                    {
                        uint _19633 = asuint(asfloat(table_lists.Load<uint>((_245 >> 2u) * 4 + 0)));
                        uint _19634 = min(_19633, 999999u);
                        uint _19643 = asuint(asfloat(view_shifts.Load<uint>((min((min(_19633, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                        uint _19644 = _268 + 20u;
                        uint _19645 = _19644 + _19643;
                        uint _19653 = asuint(asfloat(heap_ByteAddressBuffer(_19634).Load<uint>((min(((_19645 < _19643) ? _19644 : _19645), 2147483584u) >> 2u) * 4 + 0)));
                        uint _19654 = _19644 + 4u;
                        uint _19655 = _19654 + _19643;
                        uint _19663 = asuint(asfloat(heap_ByteAddressBuffer(_19634).Load<uint>((min(((_19655 < _19643) ? _19654 : _19655), 2147483584u) >> 2u) * 4 + 0)));
                        uint _35464;
                        uint _35472;
                        uint _35480;
                        uint _35488;
                        uint _35496;
                        bool _36551;
                        bool _36659;
                        if ((_19663 & 268435456u) == 0u)
                        {
                            _35464 = _17453;
                            _35472 = _17953;
                            _35480 = 3296329728u;
                            _35488 = _18482;
                            _35496 = 1065353216u;
                            _36551 = _36543;
                            _36659 = true;
                        }
                        else
                        {
                            uint _19674 = asuint(asfloat(table_lists.Load<uint>((min((((_110 + 320u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                            uint _19675 = min(_19674, 999999u);
                            uint _19684 = asuint(asfloat(view_shifts.Load<uint>((min((min(_19674, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                            uint _19689 = asuint(asfloat(table_lists.Load<uint>((_245 >> 2u) * 4 + 0)));
                            uint _19690 = min(_19689, 999999u);
                            uint _19699 = asuint(asfloat(view_shifts.Load<uint>((min((min(_19689, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                            uint _19700 = _268 + 32u;
                            uint _19701 = _268 + 96u;
                            uint _19702 = _268 + 140u;
                            float2 _19709 = spvUnpackHalf2x16(asuint(asfloat(heap_ByteAddressBuffer(_17630).Load<uint>((min(((_17651 < _17639) ? _17649 : _17651), 2147483584u) >> 2u) * 4 + 0))) & 65535u);
                            float _19710 = _19709.x;
                            uint _19711 = asuint(_19710);
                            uint _19715 = _19700 + _19699;
                            uint _19723 = asuint(asfloat(heap_ByteAddressBuffer(_19690).Load<uint>((min(((_19715 < _19699) ? _19700 : _19715), 2147483584u) >> 2u) * 4 + 0)));
                            uint _19724 = _19700 + 4u;
                            uint _19725 = _19724 + _19699;
                            uint _19734 = _19701 + _19699;
                            uint _19743 = _19702 + _19699;
                            uint _19774 = (_264 << 3u) | 4u;
                            float _19775 = 0.5f * _18464;
                            uint _19779 = asuint(heap_Buffer_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_110 + 1312u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(min((((127u & uint(_17835)) | ((_378 << 13u) & 114688u)) | (16256u & (uint(_17836) << 7u))), 134217727u)).x);
                            uint _19780 = _17489 + _19699;
                            uint _19788 = asuint(asfloat(heap_ByteAddressBuffer(_19690).Load<uint>((min(((_19780 < _19699) ? _17489 : _19780), 2147483584u) >> 2u) * 4 + 0)));
                            uint _19789 = _19774 + _19684;
                            float _19798 = 0.004999999888241291046142578125f * _19775;
                            float _19799 = _19798 + 0.0f;
                            bool _19803 = _17688 && (_19612 ? false : (_19613 ? false : (1u == (3u & _17879))));
                            bool _19809 = _377 ? (_17492 ? false : (_17569 ? false : _19803)) : (_17492 ? false : (_17569 ? false : (_17624 && _19803)));
                            uint _19810 = _19809 ? 0u : asuint(_19799);
                            float _19819 = 0.5f + float((_19779 >> 16u) & 255u);
                            float _19820 = 0.5f + float((_19779 >> 8u) & 255u);
                            float _19821 = 0.5f + float(_19779 & 255u);
                            uint _19822 = asuint(_19821);
                            float _19823 = 0.00390625f * _19819;
                            float _19824 = 0.00390625f * _19820;
                            float _19825 = 0.00390625f * _19821;
                            bool _19827 = !(65535u != _18059);
                            uint _19896;
                            if (_377 ? _19827 : (_17624 ? _19827 : true))
                            {
                                _19896 = 0u;
                            }
                            else
                            {
                                uint _19838 = asuint(asfloat(table_lists.Load<uint>((min((((_110 + 1344u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                uint _19839 = min(_19838, 999999u);
                                uint _19848 = asuint(asfloat(view_shifts.Load<uint>((min((min(_19838, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                uint _19850 = (_18059 * 48u) + 12u;
                                uint _19851 = _19850 + _19848;
                                uint _19868 = asuint(asfloat(table_lists.Load<uint>((min((((_110 + 224u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                uint _19869 = min(_19868, 999999u);
                                uint _19878 = asuint(asfloat(view_shifts.Load<uint>((min((min(_19868, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                uint _19881 = ((asuint(asfloat(heap_ByteAddressBuffer(_19839).Load<uint>((min(((_19851 < _19848) ? _19850 : _19851), 2147483584u) >> 2u) * 4 + 0))) >> 16u) * 32u) + 24u;
                                uint _19882 = _19881 + _19878;
                                float _19894 = 0.0039215688593685626983642578125f * float((asuint(asfloat(heap_ByteAddressBuffer(_19869).Load<uint>((min(((_19882 < _19878) ? _19881 : _19882), 2147483584u) >> 2u) * 4 + 0))) >> 24u) & 255u);
                                _19896 = asuint(_19894);
                            }
                            float _19898 = asfloat(_19546);
                            float _19901 = _18613 * asfloat(_19544);
                            uint _19907 = asuint(asfloat(table_lists.Load<uint>((_245 >> 2u) * 4 + 0)));
                            uint _19908 = min(_19907, 999999u);
                            uint _19917 = asuint(asfloat(view_shifts.Load<uint>((min((min(_19907, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                            float _19920 = _18612 * asfloat(_19543);
                            float _19921 = _19920 + _19901;
                            float2 _19923 = spvUnpackHalf2x16(_19653 & 65535u);
                            float _19924 = _19923.x;
                            float2 _19926 = spvUnpackHalf2x16(_19723 & 65535u);
                            float _19927 = _19926.x;
                            float _19930 = _18614 * asfloat(_19542);
                            float _19931 = _19930 + _19921;
                            bool _19936 = _17688 && (_19612 ? false : (_19613 ? false : ((0.0f < _19898) && ((5u != _18593) && (0u == (3104u & _19545))))));
                            float2 _19946 = spvUnpackHalf2x16((_19653 >> 16u) & 65535u);
                            float _19947 = _19946.x;
                            float2 _19949 = spvUnpackHalf2x16((_19723 >> 16u) & 65535u);
                            float _19950 = _19949.x;
                            float _19951 = _19931 * _19931;
                            float _19952 = asfloat((_377 ? (_17492 ? false : (_17569 ? false : _19936)) : (_17492 ? false : (_17569 ? false : (_17624 && _19936)))) ? 1000593162u : 981668463u);
                            float _19953 = _19823 * _19952;
                            float _19954 = _19953 + _19952;
                            float2 _19956 = spvUnpackHalf2x16(_19663 & 65535u);
                            float _19957 = _19956.x;
                            float _19958 = _19947 * _19947;
                            float _19959 = _19950 * _19950;
                            float _19960 = (-0.0f) - _19951;
                            float _19961 = _19960 * _19951;
                            float _19962 = _19961 + 1.0f;
                            float2 _19965 = spvUnpackHalf2x16(asuint(asfloat(heap_ByteAddressBuffer(_19690).Load<uint>((min(((_19725 < _19699) ? _19724 : _19725), 2147483584u) >> 2u) * 4 + 0))) & 65535u);
                            float _19966 = _19965.x;
                            float _19968 = _19924 * _19924;
                            float _19969 = _19968 + _19958;
                            float _19970 = _19927 * _19927;
                            float _19971 = _19970 + _19959;
                            float _19972 = clamp(_19962, 0.0f, 1.0f) * _19954;
                            uint _19973 = asuint(_19972);
                            uint _19974 = _268 + _19917;
                            float _19981 = asfloat(heap_ByteAddressBuffer(_19908).Load<uint>((min(((_19974 < _19917) ? _268 : _19974), 2147483584u) >> 2u) * 4 + 0));
                            uint _19982 = _312 + _19917;
                            float _19989 = asfloat(heap_ByteAddressBuffer(_19908).Load<uint>((min(((_19982 < _19917) ? _312 : _19982), 2147483584u) >> 2u) * 4 + 0));
                            uint _19990 = _321 + _19917;
                            float _19997 = asfloat(heap_ByteAddressBuffer(_19908).Load<uint>((min(((_19990 < _19917) ? _321 : _19990), 2147483584u) >> 2u) * 4 + 0));
                            float _19998 = _19957 * _19957;
                            float _19999 = _19998 + _19969;
                            float _20000 = _19966 * _19966;
                            float _20001 = _20000 + _19971;
                            float _20009 = (((_19973 | _19810) & 2147483647u) == 0u) ? asfloat(_19973 & _19810) : max(_19972, asfloat(_19810));
                            float2 _20012 = spvUnpackHalf2x16(_19788 & 65535u);
                            float _20013 = _20012.x;
                            uint _20014 = asuint(_20013);
                            float _20015 = rsqrt(_19999);
                            bool _20020 = _17688 && ((1u == (1u & (_17952 >> 7u))) ? _18598 : (_18598 && (_19612 ? false : (_19613 ? false : (75.0f < _18464)))));
                            uint _20029 = 1028443341u | asuint(_20009);
                            float _20035 = rsqrt(_20001);
                            float _20037 = (((_20029 & 2147483647u) == 0u) ? asfloat(_20029) : min(0.0500000007450580596923828125f, _20009)) + asfloat((_377 ? (_17492 ? false : (_17569 ? false : _20020)) : (_17492 ? false : (_17569 ? false : (_17624 && _20020)))) ? 1042200658u : 0u);
                            uint _20038 = asuint(_20037);
                            uint _20039 = ((((_17669 >> 23u) & 1u) != 0u) ? 2147483648u : 0u) | ((asuint(asfloat(heap_ByteAddressBuffer(_19690).Load<uint>((min(((_19743 < _19699) ? _19702 : _19743), 2147483584u) >> 2u) * 4 + 0))) >> 3u) & 2097151u);
                            float _20040 = _19924 * _20015;
                            float _20041 = _19947 * _20015;
                            float _20042 = _19957 * _20015;
                            float _20050 = (((_20038 | _19896) & 2147483647u) == 0u) ? asfloat(_20038 & _19896) : max(_20037, asfloat(_19896));
                            uint _20051 = asuint(_20050);
                            float2 _20053 = spvUnpackHalf2x16((_19788 >> 16u) & 65535u);
                            float _20054 = _20053.x;
                            uint _20055 = asuint(_20054);
                            float _20056 = _19950 * _20035;
                            float _20057 = _19927 * _20035;
                            float _20058 = _19966 * _20035;
                            float _20059 = asfloat(_19622 ? _19543 : _19606);
                            float _20060 = _20059 * _20050;
                            float _20061 = _20060 + _18476;
                            uint _20062 = asuint(_20061);
                            float _20063 = asfloat(_19622 ? _19544 : _19607);
                            float _20064 = _20063 * _20050;
                            float _20065 = _20064 + _18466;
                            uint _20066 = asuint(_20065);
                            float _20067 = _20042 * _20056;
                            float _20068 = _20041 * _20057;
                            float _20069 = _20040 * _20058;
                            float _20070 = asfloat(_19622 ? _19542 : _19608);
                            float _20071 = _20070 * _20050;
                            float _20072 = _20071 + _18481;
                            uint _20073 = asuint(_20072);
                            float _20080 = (((1008981770u | _20014) & 2147483647u) == 0u) ? asfloat(1008981770u & _20014) : max(0.00999999977648258209228515625f, _20013);
                            float _20087 = (((1008981770u | _20055) & 2147483647u) == 0u) ? asfloat(1008981770u & _20055) : max(0.00999999977648258209228515625f, _20054);
                            float _20088 = (-0.0f) - _20067;
                            float _20089 = _20041 * _20058;
                            float _20090 = _20089 + _20088;
                            float _20091 = (-0.0f) - _20069;
                            float _20092 = _20042 * _20057;
                            float _20093 = _20092 + _20091;
                            float _20094 = (-0.0f) - _20068;
                            float _20095 = _20040 * _20056;
                            float _20096 = _20095 + _20094;
                            uint _20097 = _19663 >> 30u;
                            uint _20545;
                            uint _20546;
                            uint _20547;
                            if (_20097 != 0u)
                            {
                                uint _20375;
                                uint _20376;
                                uint _20377;
                                bool _35319;
                                uint _35642;
                                uint _35646;
                                uint _35650;
                                if (_20097 != 3u)
                                {
                                    uint _35641;
                                    uint _35645;
                                    uint _35649;
                                    uint _35652;
                                    uint _35653;
                                    uint _35654;
                                    bool _36661;
                                    if (_20097 != 1u)
                                    {
                                        uint _35640;
                                        uint _35644;
                                        uint _35648;
                                        if (_20097 != 2u)
                                        {
                                            _35640 = 0u;
                                            _35644 = 0u;
                                            _35648 = 0u;
                                        }
                                        else
                                        {
                                            float _20382 = 0.5f * _20087;
                                            float _20383 = (-0.0f) - _20382;
                                            float _20384 = _20383 * _20041;
                                            float _20385 = _20384 + _19989;
                                            float _20386 = _20383 * _20040;
                                            float _20387 = _20386 + _19981;
                                            float _20388 = _20383 * _20042;
                                            float _20389 = _20388 + _19997;
                                            float _20390 = _20385 - _20065;
                                            float _20391 = _20387 - _20061;
                                            float _20393 = _20389 - _20072;
                                            float _20394 = _20390 * _20390;
                                            float _20395 = _20041 * _20390;
                                            float _20396 = _20391 * _20391;
                                            float _20397 = _20396 + _20394;
                                            float _20398 = _20040 * _20391;
                                            float _20399 = _20398 + _20395;
                                            float _20400 = _20393 * _20393;
                                            float _20401 = _20400 + _20397;
                                            float _20402 = _20042 * _20393;
                                            float _20403 = _20402 + _20399;
                                            float _20405 = (-0.0f) - _20403;
                                            float _20406 = _20405 * _20403;
                                            float _20407 = _20406 + _20401;
                                            float _20408 = _20087 + _20403;
                                            float _20409 = (-0.0f) - _20040;
                                            float _20410 = _20409 * _20403;
                                            float _20411 = _20410 + _20391;
                                            float _20412 = rsqrt(_20407);
                                            float _20413 = _20408 * _20408;
                                            float _20414 = _20413 + _20407;
                                            float _20415 = _20403 * rsqrt(_20401);
                                            float _20417 = _20412 * _20411;
                                            float _20418 = (-0.0f) - _20415;
                                            float _20419 = _20408 * rsqrt(_20414);
                                            float _20420 = _20419 + _20418;
                                            float _20421 = _19825 * _20420;
                                            float _20422 = _20421 + _20415;
                                            float _20423 = (-0.0f) - _20041;
                                            float _20424 = _20423 * _20403;
                                            float _20425 = _20424 + _20390;
                                            float _20426 = (-0.0f) - _20042;
                                            float _20427 = _20426 * _20403;
                                            float _20428 = _20427 + _20393;
                                            float _20429 = (-0.0f) - _20422;
                                            float _20430 = _20429 * _20422;
                                            float _20431 = _20430 + 1.0f;
                                            float _20432 = _20412 * _20425;
                                            float _20433 = _20041 * _20422;
                                            float _20434 = _20040 * _20422;
                                            float _20435 = _20412 * _20428;
                                            float _20436 = sqrt(_20431);
                                            float _20437 = _20042 * _20422;
                                            float _20438 = _20432 * _20436;
                                            float _20439 = _20438 + _20433;
                                            float _20440 = _20417 * _20436;
                                            float _20441 = _20440 + _20434;
                                            float _20442 = _20435 * _20436;
                                            float _20443 = _20442 + _20437;
                                            float _20444 = _20439 * _20041;
                                            float _20445 = (-0.0f) - _20441;
                                            float _20446 = (-0.0f) - _20444;
                                            float _20447 = _20445 * _20040;
                                            float _20448 = _20447 + _20446;
                                            float _20449 = (-0.0f) - _20443;
                                            float _20450 = _20449 * _20042;
                                            float _20451 = _20450 + _20448;
                                            float _20452 = (-0.0f) - _20439;
                                            float _20453 = _20423 * _20451;
                                            float _20454 = _20453 + _20452;
                                            float _20455 = _20409 * _20451;
                                            float _20456 = _20455 + _20445;
                                            float _20457 = _20426 * _20451;
                                            float _20458 = _20457 + _20449;
                                            float _20459 = _20454 * _20454;
                                            float _20460 = _20456 * _20456;
                                            float _20461 = _20460 + _20459;
                                            float _20462 = _20458 * _20458;
                                            float _20463 = _20462 + _20461;
                                            float _20464 = rsqrt(_20463);
                                            float _20465 = _20464 * _20454;
                                            float _20466 = _20464 * _20456;
                                            float _20467 = _20464 * _20458;
                                            float _20469 = _20465 * _20439;
                                            float _20470 = _20466 * _20441;
                                            float _20471 = _20470 + _20469;
                                            float _20472 = _20467 * _20443;
                                            float _20473 = _20472 + _20471;
                                            bool _20476 = !(9.9999997473787516355514526367188e-05f < abs(_20473));
                                            uint _20497;
                                            uint _20498;
                                            if (_377 ? _20476 : (_17624 ? _20476 : true))
                                            {
                                                _20497 = asuint(_20391);
                                                _20498 = asuint(_20467);
                                            }
                                            else
                                            {
                                                float _20479 = _20080 * _20465;
                                                float _20480 = _20479 + _20390;
                                                float _20481 = _20080 * _20466;
                                                float _20482 = _20481 + _20391;
                                                float _20483 = _20080 * _20467;
                                                float _20484 = _20483 + _20393;
                                                float _20485 = _20480 * _20465;
                                                float _20486 = _20482 * _20466;
                                                float _20487 = _20486 + _20485;
                                                float _20488 = 1.0f / _20473;
                                                float _20489 = _20484 * _20467;
                                                float _20490 = _20489 + _20487;
                                                float _20491 = _20490 * _20488;
                                                bool _20493 = !(0.0f <= _20491);
                                                _20497 = uint(_377 ? _20493 : (_17624 && _20493));
                                                _20498 = asuint(_20491);
                                            }
                                            bool _20502 = 0u != ((_377 ? _20476 : (_17624 && _20476)) ? 1u : _20497);
                                            float _20506 = _20042 * _20441;
                                            float _20507 = _20041 * _20443;
                                            float _20508 = _20040 * _20439;
                                            float _20509 = _19824 * 2.0f;
                                            float _20510 = _20509 + (-1.0f);
                                            float _20511 = (-0.0f) - _20506;
                                            float _20512 = _20040 * _20443;
                                            float _20513 = _20512 + _20511;
                                            float _20514 = (-0.0f) - _20507;
                                            float _20515 = _20042 * _20439;
                                            float _20516 = _20515 + _20514;
                                            float _20517 = (-0.0f) - _20508;
                                            float _20518 = _20041 * _20441;
                                            float _20519 = _20518 + _20517;
                                            float _20520 = _20513 * _20513;
                                            float _20521 = _20516 * _20516;
                                            float _20522 = _20521 + _20520;
                                            float _20523 = _20519 * _20519;
                                            float _20524 = _20523 + _20522;
                                            float _20525 = rsqrt(_20524);
                                            float _20526 = _20519 * _20525;
                                            float _20527 = _20516 * _20525;
                                            float _20528 = _20513 * _20525;
                                            float _20529 = _20510 * _20526;
                                            float _20530 = _20510 * _20527;
                                            float _20531 = _20510 * _20528;
                                            float _20532 = _20080 * _20529;
                                            float _20533 = _20080 * _20530;
                                            float _20534 = _20080 * _20531;
                                            float _20535 = asfloat((_377 ? _20502 : (_17624 && _20502)) ? 3212836864u : _20498);
                                            float _20536 = _20443 * _20535;
                                            float _20537 = _20536 + _20532;
                                            float _20539 = _20441 * _20535;
                                            float _20540 = _20539 + _20533;
                                            float _20542 = _20439 * _20535;
                                            float _20543 = _20542 + _20534;
                                            _35640 = asuint(_20543);
                                            _35644 = asuint(_20540);
                                            _35648 = asuint(_20537);
                                        }
                                        _35641 = _35640;
                                        _35645 = _35644;
                                        _35649 = _35648;
                                        _35652 = _141;
                                        _35653 = _141;
                                        _35654 = _141;
                                        _36661 = false;
                                    }
                                    else
                                    {
                                        float _20303 = _19825 * 2.0f;
                                        float _20304 = _20303 + (-1.0f);
                                        float _20306 = _19824 * 2.0f;
                                        float _20307 = _20306 + (-1.0f);
                                        bool _20311 = abs(_20304) > abs(_20307);
                                        bool _20313 = _377 ? _20311 : (_17624 && _20311);
                                        float _20314 = 1.0f / _20304;
                                        float _20318 = _20307 * asfloat(_20313 ? asuint(_20314) : _19822);
                                        uint _20320 = _20313 ? asuint(_20318) : asuint(_20307);
                                        float _20321 = asfloat(_20320);
                                        float _20322 = 0.785398185253143310546875f * _20321;
                                        uint _20332;
                                        uint _20333;
                                        if (_377 ? _20311 : (_17624 ? _20311 : true))
                                        {
                                            _20332 = asuint(_20304);
                                            _20333 = _20313 ? asuint(_20322) : _19822;
                                        }
                                        else
                                        {
                                            float _20327 = 1.0f / _20321;
                                            float _20328 = _20304 * _20327;
                                            float _20329 = _20328 * (-0.785398185253143310546875f);
                                            float _20330 = _20329 + 1.57079637050628662109375f;
                                            _20332 = _20320;
                                            _20333 = asuint(_20330);
                                        }
                                        float _20334 = asfloat(_20333);
                                        float _20335 = 0.15915493667125701904296875f * _20334;
                                        float _20337 = (-0.0f) - trunc(_20335);
                                        float _20338 = _20334 * 0.15915493667125701904296875f;
                                        float _20339 = _20338 + _20337;
                                        float _20341 = _20339 - round(_20339);
                                        float _20343 = (_20339 == 0.0f) ? _20339 : _20341;
                                        float _20344 = _20343 * 6.283185482025146484375f;
                                        float _20346 = abs(_20343);
                                        float _20352 = asfloat(_20332);
                                        float _20353 = _20352 * ((_20346 == 0.5f) ? 0.0f : sin(_20344));
                                        float _20354 = _20352 * ((_20346 == 0.25f) ? 0.0f : cos(_20344));
                                        float _20355 = _20090 * _20353;
                                        float _20356 = _20093 * _20353;
                                        float _20357 = _20096 * _20353;
                                        float _20358 = _20057 * _20354;
                                        float _20359 = _20358 + _20355;
                                        float _20360 = _20056 * _20354;
                                        float _20361 = _20360 + _20356;
                                        float _20362 = _20058 * _20354;
                                        float _20363 = _20362 + _20357;
                                        float _20364 = _20080 * _20359;
                                        float _20365 = _20364 + _19981;
                                        float _20366 = _20080 * _20361;
                                        float _20367 = _20366 + _19989;
                                        float _20368 = _20080 * _20363;
                                        float _20369 = _20368 + _19997;
                                        float _20371 = _20365 - _20061;
                                        float _20373 = _20367 - _20065;
                                        _35641 = _141;
                                        _35645 = _141;
                                        _35649 = _141;
                                        _35652 = asuint(_20369);
                                        _35653 = asuint(_20373);
                                        _35654 = asuint(_20371);
                                        _36661 = true;
                                    }
                                    _35642 = _35641;
                                    _35646 = _35645;
                                    _35650 = _35649;
                                    _20375 = _35652;
                                    _20376 = _35653;
                                    _20377 = _35654;
                                    _35319 = _36661;
                                }
                                else
                                {
                                    float _20275 = _19825 * 2.0f;
                                    float _20276 = _20275 + (-1.0f);
                                    float _20277 = _19824 * 2.0f;
                                    float _20278 = _20277 + (-1.0f);
                                    float _20279 = _20276 * _20057;
                                    float _20280 = _20276 * _20056;
                                    float _20281 = _20276 * _20058;
                                    float _20282 = _20278 * _20090;
                                    float _20283 = _20278 * _20093;
                                    float _20284 = _20080 * _20279;
                                    float _20285 = _20284 + _19981;
                                    float _20286 = _20080 * _20280;
                                    float _20287 = _20286 + _19989;
                                    float _20288 = _20278 * _20096;
                                    float _20289 = _20080 * _20281;
                                    float _20290 = _20289 + _19997;
                                    float _20291 = _20087 * _20282;
                                    float _20292 = _20291 + _20285;
                                    float _20293 = _20087 * _20283;
                                    float _20294 = _20293 + _20287;
                                    float _20295 = _20087 * _20288;
                                    float _20296 = _20295 + _20290;
                                    float _20298 = _20292 - _20061;
                                    float _20300 = _20294 - _20065;
                                    _35642 = _141;
                                    _35646 = _141;
                                    _35650 = _141;
                                    _20375 = asuint(_20296);
                                    _20376 = asuint(_20300);
                                    _20377 = asuint(_20298);
                                    _35319 = true;
                                }
                                uint _35643;
                                uint _35647;
                                uint _35651;
                                if (_35319)
                                {
                                    float _20379 = asfloat(_20375) - _20072;
                                    _35643 = _20376;
                                    _35647 = _20377;
                                    _35651 = asuint(_20379);
                                }
                                else
                                {
                                    _35643 = _35642;
                                    _35647 = _35646;
                                    _35651 = _35650;
                                }
                                _20545 = _35643;
                                _20546 = _35647;
                                _20547 = _35651;
                            }
                            else
                            {
                                float _20099 = _19989 - _20065;
                                float _20100 = _19981 - _20061;
                                float _20101 = _19997 - _20072;
                                float _20102 = _20080 * _20080;
                                float _20103 = _20099 * _20099;
                                float _20104 = _20100 * _20100;
                                float _20105 = _20104 + _20103;
                                float _20106 = _20101 * _20101;
                                float _20107 = _20106 + _20105;
                                uint _20108 = asuint(_20107);
                                float _20109 = sqrt(_20107);
                                float _20117 = 1.0f / ((((953267991u | _20108) & 2147483647u) == 0u) ? asfloat(953267991u & _20108) : max(9.9999997473787516355514526367188e-05f, _20107));
                                float _20118 = 1.0f / _20109;
                                float _20119 = _20101 * _20118;
                                float _20120 = _20100 * _20118;
                                float _20121 = _20099 * _20118;
                                bool _20126 = _17688 && (_19612 ? false : (_19613 ? false : (0.9900000095367431640625f > abs(_20119))));
                                bool _20132 = _377 ? (_17492 ? false : (_17569 ? false : _20126)) : (_17492 ? false : (_17569 ? false : (_17624 && _20126)));
                                float _20135 = asfloat(_20132 ? 0u : 1065353216u);
                                float _20136 = _20119 * _20135;
                                float _20137 = asfloat(_20132 ? 1065353216u : 0u);
                                float _20138 = _20121 * _20137;
                                float _20139 = (-0.0f) - _20136;
                                float _20140 = _20120 * _20137;
                                float _20141 = _20140 + _20139;
                                float _20142 = (-0.0f) * _20120;
                                float _20143 = (-0.0f) - _20138;
                                float _20144 = _20119 * 0.0f;
                                float _20145 = _20144 + _20143;
                                float _20146 = _20141 * _20141;
                                float _20147 = _20121 * _20135;
                                float _20148 = _20147 + _20142;
                                float _20149 = _20145 * _20145;
                                float _20150 = _20149 + _20146;
                                float _20151 = _20148 * _20148;
                                float _20152 = _20151 + _20150;
                                float _20153 = rsqrt(_20152);
                                float _20154 = _20102 * _20117;
                                float _20155 = _20153 * _20148;
                                float _20156 = _20153 * _20145;
                                float _20157 = _20153 * _20141;
                                float _20158 = sqrt(_20154);
                                float _20159 = _19825 * 2.0f;
                                float _20160 = _20159 + (-1.0f);
                                uint _20161 = asuint(_20160);
                                float _20162 = _20120 * _20155;
                                uint _20163 = asuint(_20162);
                                float _20164 = _20121 * _20156;
                                float _20165 = _20119 * _20157;
                                float _20166 = _19824 * 2.0f;
                                float _20167 = _20166 + (-1.0f);
                                float _20169 = (-0.0f) - _20162;
                                float _20170 = _20119 * _20156;
                                float _20171 = _20170 + _20169;
                                float _20172 = (-0.0f) - _20164;
                                float _20173 = _20120 * _20157;
                                float _20174 = _20173 + _20172;
                                float _20175 = (-0.0f) - _20165;
                                float _20176 = _20121 * _20155;
                                float _20177 = _20176 + _20175;
                                bool _20180 = abs(_20160) > abs(_20167);
                                bool _20182 = _377 ? _20180 : (_17624 && _20180);
                                float _20183 = 1.0f / _20160;
                                float _20187 = _20167 * asfloat(_20182 ? asuint(_20183) : _20163);
                                uint _20189 = _20182 ? asuint(_20187) : asuint(_20167);
                                float _20190 = asfloat(_20189);
                                float _20191 = 0.785398185253143310546875f * _20190;
                                uint _20193 = _20182 ? asuint(_20191) : _20163;
                                bool _20194 = !_20180;
                                bool _20196 = _377 ? _20194 : (_17624 && _20194);
                                float _20197 = 1.0f / _20190;
                                float _20201 = _20160 * asfloat(_20196 ? asuint(_20197) : _20193);
                                float _20205 = asfloat(_20196 ? asuint(_20201) : _20161) * (-0.785398185253143310546875f);
                                float _20206 = _20205 + 1.57079637050628662109375f;
                                float _20210 = asfloat(_20196 ? asuint(_20206) : _20193);
                                float _20211 = 0.15915493667125701904296875f * _20210;
                                float _20213 = (-0.0f) - trunc(_20211);
                                float _20214 = _20210 * 0.15915493667125701904296875f;
                                float _20215 = _20214 + _20213;
                                float _20217 = _20215 - round(_20215);
                                float _20219 = (_20215 == 0.0f) ? _20215 : _20217;
                                float _20220 = _20219 * 6.283185482025146484375f;
                                float _20222 = abs(_20219);
                                float _20228 = asfloat(_20196 ? _20189 : _20161);
                                float _20229 = _20228 * ((_20222 == 0.5f) ? 0.0f : sin(_20220));
                                float _20230 = _20228 * ((_20222 == 0.25f) ? 0.0f : cos(_20220));
                                float _20231 = _20158 * _20229;
                                float _20232 = _20158 * _20230;
                                float _20233 = _20231 * _20231;
                                float _20234 = _20232 * _20232;
                                float _20235 = _20234 + _20233;
                                float _20236 = 1.0f - _20235;
                                float _20237 = sqrt(_20236);
                                float _20238 = _20121 * _20237;
                                float _20239 = _20120 * _20237;
                                float _20240 = _20157 * _20232;
                                float _20241 = _20240 + _20238;
                                float _20242 = _20119 * _20237;
                                float _20243 = _20156 * _20232;
                                float _20244 = _20243 + _20239;
                                float _20245 = _20171 * _20231;
                                float _20246 = _20245 + _20241;
                                float _20247 = _20155 * _20232;
                                float _20248 = _20247 + _20242;
                                float _20249 = _20177 * _20231;
                                float _20250 = _20249 + _20244;
                                float _20251 = _20246 * _20121;
                                float _20252 = _20174 * _20231;
                                float _20253 = _20252 + _20248;
                                float _20254 = _20250 * _20120;
                                float _20255 = _20254 + _20251;
                                float _20256 = _20253 * _20119;
                                float _20257 = _20256 + _20255;
                                uint _20258 = asuint(_20257);
                                float _20266 = 1.0f / ((((953267991u | _20258) & 2147483647u) == 0u) ? asfloat(953267991u & _20258) : max(9.9999997473787516355514526367188e-05f, _20257));
                                float _20267 = _20109 * _20266;
                                float _20268 = _20246 * _20267;
                                float _20270 = _20250 * _20267;
                                float _20272 = _20253 * _20267;
                                _20545 = asuint(_20268);
                                _20546 = asuint(_20270);
                                _20547 = asuint(_20272);
                            }
                            float _20548 = _19989 - _18466;
                            float _20549 = _19981 - _18476;
                            float _20550 = _19997 - _18481;
                            float _20552 = abs(asfloat(_19541));
                            uint _20555 = asuint(_20552) | asuint(_18051);
                            float _20566 = (((_20014 | _20055) & 2147483647u) == 0u) ? asfloat(_20014 & _20055) : max(_20013, _20054);
                            uint _20568 = asuint(_20566);
                            float _20575 = _20548 * _20548;
                            bool _20577 = !(0.0f < _19898);
                            float _20578 = 3.0f * (((_20555 & 2147483647u) == 0u) ? asfloat(_20555) : min(_20552, _18051));
                            float _20580 = _20549 * _20549;
                            float _20581 = _20580 + _20575;
                            float _20582 = asfloat(_20545);
                            float _20583 = _20582 * _20582;
                            bool _20586 = _17688 && (_19612 ? false : (_19613 ? false : (6u != _17953)));
                            float _20594 = _20550 * _20550;
                            float _20595 = _20594 + _20581;
                            float _20596 = asfloat(_20546);
                            float _20597 = _20596 * _20596;
                            float _20598 = _20597 + _20583;
                            float _20600 = asfloat(_20547);
                            float _20601 = _20600 * _20600;
                            float _20602 = _20601 + _20598;
                            float _20603 = rsqrt(_20602);
                            float _20604 = 0.001000000047497451305389404296875f * _19823;
                            float _20605 = _20604 + 0.001000000047497451305389404296875f;
                            float _20606 = 1.0f / sqrt(_20595);
                            float _20607 = sqrt(_20602);
                            float _20608 = _20596 * _20603;
                            uint _20609 = asuint(_20608);
                            float _20610 = _20582 * _20603;
                            uint _20611 = asuint(_20610);
                            float _20612 = _20600 * _20603;
                            uint _20613 = asuint(_20612);
                            float _20614 = ((((_20568 | 953267991u) & 2147483647u) == 0u) ? asfloat(_20568 & 953267991u) : max(_20566, 9.9999997473787516355514526367188e-05f)) * _20606;
                            bool _20615 = _19611 || _20577;
                            uint _20789;
                            uint _20790;
                            uint _20791;
                            uint _20792;
                            if (_377 ? _20615 : (_17624 ? _20615 : true))
                            {
                                _20789 = _20062;
                                _20790 = _20066;
                                _20791 = _20073;
                                _20792 = _20051;
                            }
                            else
                            {
                                float _20618 = _20063 * _20610;
                                float _20619 = _20059 * _20608;
                                float _20620 = _20619 + _20618;
                                float _20621 = _20070 * _20612;
                                float _20622 = _20621 + _20620;
                                bool _20623 = 0.0f > _20622;
                                bool _20624 = !_20623;
                                uint _35633;
                                uint _35635;
                                uint _35637;
                                uint _35639;
                                if (_377 ? _20624 : (_17624 ? _20624 : true))
                                {
                                    _35633 = _20062;
                                    _35635 = _20066;
                                    _35637 = _20073;
                                    _35639 = _20051;
                                }
                                else
                                {
                                    bool _20627 = 0u == _18593;
                                    bool _20628 = !_20627;
                                    uint _20709;
                                    if (_377 ? _20628 : (_17624 ? _20628 : true))
                                    {
                                        _20709 = 0u;
                                    }
                                    else
                                    {
                                        uint _20639 = asuint(asfloat(table_lists.Load<uint>((min((((_110 + 1344u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                        uint _20640 = min(_20639, 999999u);
                                        uint _20649 = asuint(asfloat(view_shifts.Load<uint>((min((min(_20639, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                        uint _20651 = (_18059 * 48u) + 12u;
                                        uint _20652 = _20651 + _20649;
                                        uint _20669 = asuint(asfloat(table_lists.Load<uint>((min((((_110 + 224u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                        uint _20670 = min(_20669, 999999u);
                                        uint _20679 = asuint(asfloat(view_shifts.Load<uint>((min((min(_20669, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                        uint _20682 = ((asuint(asfloat(heap_ByteAddressBuffer(_20640).Load<uint>((min(((_20652 < _20649) ? _20651 : _20652), 2147483584u) >> 2u) * 4 + 0))) >> 16u) * 32u) + 24u;
                                        uint _20683 = _20682 + _20679;
                                        bool _20701 = _17688 && (_19611 ? false : (_19612 ? false : (_19613 ? false : (_20577 ? false : (_20623 && (_20627 && (1u == (1u & (asuint(asfloat(heap_ByteAddressBuffer(_20670).Load<uint>((min(((_20683 < _20679) ? _20682 : _20683), 2147483584u) >> 2u) * 4 + 0))) >> 20u)))))))));
                                        _20709 = (_377 ? (_17492 ? false : (_17569 ? false : _20701)) : (_17492 ? false : (_17569 ? false : (_17624 && _20701)))) ? 4294967295u : 0u;
                                    }
                                    bool _20710 = 4294967295u == _20709;
                                    uint _35632;
                                    uint _35634;
                                    uint _35636;
                                    uint _35638;
                                    if (_377 ? _20710 : (_17624 ? _20710 : true))
                                    {
                                        _35632 = _20062;
                                        _35634 = _20066;
                                        _35636 = _20073;
                                        _35638 = _20051;
                                    }
                                    else
                                    {
                                        bool _20715 = !(0u != _19609);
                                        uint _20773;
                                        if (_377 ? _20715 : (_17624 ? _20715 : true))
                                        {
                                            _20773 = _19809 ? 1022739087u : 1036831949u;
                                        }
                                        else
                                        {
                                            uint _20726 = asuint(asfloat(table_lists.Load<uint>((min((((_110 + 1440u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                            uint _20727 = min(_20726, 999999u);
                                            uint _20736 = asuint(asfloat(view_shifts.Load<uint>((min((min(_20726, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                            float _20737 = 1.0f - _19898;
                                            uint _20739 = _19609 * 48u;
                                            uint _20740 = _20739 + 36u;
                                            uint _20741 = _20740 + _20736;
                                            uint _20749 = _20739 + 40u;
                                            uint _20750 = _20749 + _20736;
                                            float _20757 = asfloat(heap_ByteAddressBuffer(_20727).Load<uint>((min(((_20750 < _20736) ? _20749 : _20750), 2147483584u) >> 2u) * 4 + 0));
                                            uint _20758 = _20739 + 44u;
                                            uint _20759 = _20758 + _20736;
                                            float _20767 = asfloat(heap_ByteAddressBuffer(_20727).Load<uint>((min(((_20741 < _20736) ? _20740 : _20741), 2147483584u) >> 2u) * 4 + 0)) * log2(_20737);
                                            float _20768 = asfloat(heap_ByteAddressBuffer(_20727).Load<uint>((min(((_20759 < _20736) ? _20758 : _20759), 2147483584u) >> 2u) * 4 + 0)) - _20757;
                                            float _20770 = exp2(_20767) * _20768;
                                            float _20771 = _20770 + _20757;
                                            _20773 = asuint(_20771);
                                        }
                                        float _20774 = (-0.0f) - _20059;
                                        float _20775 = asfloat(_20773);
                                        float _20776 = _20774 * _20775;
                                        float _20777 = _20776 + _18476;
                                        float _20779 = (-0.0f) - _20063;
                                        float _20780 = _20779 * _20775;
                                        float _20781 = _20780 + _18466;
                                        float _20783 = (-0.0f) - _20070;
                                        float _20784 = _20783 * _20775;
                                        float _20785 = _20784 + _18481;
                                        float _20787 = 0.0f - _20775;
                                        _35632 = asuint(_20777);
                                        _35634 = asuint(_20781);
                                        _35636 = asuint(_20785);
                                        _35638 = asuint(_20787);
                                    }
                                    _35633 = _35632;
                                    _35635 = _35634;
                                    _35637 = _35636;
                                    _35639 = _35638;
                                }
                                _20789 = _35633;
                                _20790 = _35635;
                                _20791 = _35637;
                                _20792 = _35639;
                            }
                            float _20793 = _20607 - _19710;
                            float _20796 = _20793 - asfloat(heap_ByteAddressBuffer(_19675).Load<uint>((min(((_19789 < _19684) ? _19774 : _19789), 2147483584u) >> 2u) * 4 + 0));
                            uint _20827;
                            if ((_19663 & 3221225472u) != 1073741824u)
                            {
                                _20827 = 0u;
                            }
                            else
                            {
                                uint _20801 = asuint(asfloat(table_lists.Load<uint>((_245 >> 2u) * 4 + 0)));
                                uint _20802 = min(_20801, 999999u);
                                uint _20811 = asuint(asfloat(view_shifts.Load<uint>((min((min(_20801, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                uint _20812 = _268 + 64u;
                                uint _20813 = _20812 + _20811;
                                float _20825 = 0.0039215688593685626983642578125f * float((asuint(asfloat(heap_ByteAddressBuffer(_20802).Load<uint>((min(((_20813 < _20811) ? _20812 : _20813), 2147483584u) >> 2u) * 4 + 0))) >> 24u) & 255u);
                                _20827 = asuint(_20825);
                            }
                            float _20828 = _20610 * _20063;
                            float _20830 = _20796 - asfloat(_20827);
                            float _20832 = _20605 + asfloat((_377 ? (_17492 ? false : (_17569 ? false : _20586)) : (_17492 ? false : (_17569 ? false : (_17624 && _20586)))) ? asuint(_20578) : 0u);
                            uint _20833 = asuint(_20832);
                            float _20835 = _20608 * _20059;
                            float _20836 = _20835 + _20828;
                            float _20837 = _20607 - _20832;
                            float _20838 = _20612 * _20070;
                            float _20839 = _20838 + _20836;
                            float _20842 = (-0.0f) - asfloat(_20792);
                            float _20843 = abs(_20839) * _20842;
                            float _20844 = _20843 + _20830;
                            uint _20845 = asuint(_20844);
                            uint _20853 = asuint((((_20845 | _20833) & 2147483647u) == 0u) ? asfloat(_20845 & _20833) : max(_20844, _20832));
                            float _20854 = _20837 - _19710;
                            uint _20855 = asuint(_20854);
                            uint _30571;
                            uint _30572;
                            bool _35321;
                            uint _35462;
                            uint _35470;
                            uint _35478;
                            uint _35486;
                            uint _35494;
                            bool _36550;
                            bool _36657;
                            if ((asuint(asfloat(heap_ByteAddressBuffer(_19690).Load<uint>((min(((_19734 < _19699) ? _19701 : _19734), 2147483584u) >> 2u) * 4 + 0))) & 16777215u) == 0u)
                            {
                                // site 4: trace 2, the fixed copy (console view 0x12E8, used at 0xCD28; root load 0xCD64, root skip 0xFB6C, E 0xCDD8, X 0xFB78), replaced by a host ray query (trace_shadow_rays.hlsli) on the pass's fixed view, t248
                                // (structure view 0, .views); its result in the registers the code after X reads.
                                // The walk's lanes: the root test's (header +48 > 0, the constant 1 on the host) with the lane condition.
                                // Trace 2 is entered with trace 1's hit kind (v14 is not reset, 0xA280-0xA2B0: _17453) and keeps no
                                // barycentrics; the matched path compares t with v29 (_20854), live here (trace_shadow_rays.hlsli,
                                // shadow_rays_body_at).
                                uint _30372;
                                uint _30373;
                                uint _30374;
                                uint _30375;
                                bool _35323;
                                bool _36549;
                                ShadowRaysHit _rh4 = shadow_rays_miss(asfloat(_20853));
                                bool _25795 = false; // !(root > 0)
                                if (_377 ? _25795 : (_17624 ? _25795 : true))
                                {
                                    _30372 = _20853;
                                    _30373 = 0u;
                                    _30374 = 0u;
                                    _30375 = 0u;
                                    _36549 = _36543;
                                    _35323 = true;
                                }
                                else
                                {
                                    ShadowRaysPass _rp4;
                                    _rp4.records = min(asuint(asfloat(table_lists.Load<uint>((min((((_110 + 640u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
                                    _rp4.palette = min(asuint(asfloat(table_lists.Load<uint>((min((((_110 + 448u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
                                    _rp4.key52 = ((asuint(asfloat(heap_ByteAddressBuffer(_19690).Load<uint>((min(((_19725 < _19699) ? _19724 : _19725), 2147483584u) >> 2u) * 4 + 0))) << 5u) & 4292870144u) | (_17669 & 2097151u);
                                    _rp4.key53 = _20039;
                                    _rp4.lod_scale = _20614;
                                    _rp4.zero_term = float3(asfloat(_20789), asfloat(_20790), asfloat(_20791));
                                    _rh4 = shadow_rays_trace_at(scene0, float3(asfloat(_20789), asfloat(_20790), asfloat(_20791)), _20832, float3(_20608, _20610, _20612), asfloat(_20853), _rp4, _72, _17453, _20854);
                                    _30372 = asuint(_rh4.t);          // t, else t max
                                    // The committed triangle and instance pointers: after X only tested (!= 0, the kind & 4) and used as the
                                    // addresses of the structure reads, which are the committed getters below.
                                    _30373 = _rh4.hit ? 1u : 0u;
                                    _30374 = _rh4.hit ? 1u : 0u;
                                    _30375 = _rh4.count;          // the pass count, which X counts as a hit when > 0xFFFE: the loop's
                                    _36549 = _36543;          // the translator's loop guard: not tripped
                                    _35323 = true;              // the walk's normal exit
                                }
                                uint _35461;
                                uint _35469;
                                uint _35477;
                                uint _35485;
                                uint _35493;
                                uint _35501;
                                uint _35505;
                                bool _36656;
                                bool _36665;
                                if (_35323)
                                {
                                    bool _30377 = 65534u < _30375;
                                    bool _30380 = 0u != _30373;
                                    uint _30381 = _30380 ? ((4u > (4u & _30373)) ? 1u : 2u) : 0u;
                                    bool _30382 = 0u != _30381;
                                    uint _35460;
                                    uint _35468;
                                    uint _35476;
                                    uint _35484;
                                    uint _35492;
                                    uint _35500;
                                    uint _35504;
                                    bool _36655;
                                    bool _36664;
                                    if (_30377 ? false : (!_30382))
                                    {
                                        _35460 = _30381;
                                        _35468 = _30372;
                                        _35476 = 3296329728u;
                                        _35484 = _20855;
                                        _35492 = 1065353216u;
                                        _35500 = _141;
                                        _35504 = _141;
                                        _36655 = true;
                                        _36664 = false;
                                    }
                                    else
                                    {
                                        bool _30400 = 0u != _30374;
                                        uint _30436 = _rh4.contribution; // instance +52: CommittedInstanceContributionToHitGroupIndex
                                        bool _30441 = _30400 ? (!_30380) : true;
                                        uint _30539;
                                        if (_30377 ? _30441 : (_30382 ? _30441 : true))
                                        {
                                            _30539 = 0u;
                                        }
                                        else
                                        {
                                            _30539 = _rh4.geometry; // triangle +48 >> 8 (instance +60 only its base): CommittedGeometryIndex
                                        }
                                        uint _30548 = asuint(asfloat(table_lists.Load<uint>((min((((_110 + 640u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                        uint _30549 = min(_30548, 999999u);
                                        uint _30558 = asuint(asfloat(view_shifts.Load<uint>((min((min(_30548, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                        uint _30561 = ((_30539 + (16383u & asuint(asfloat(_30436)))) * 116u) + 8u;
                                        uint _30562 = _30561 + _30558;
                                        _35460 = _141;
                                        _35468 = _141;
                                        _35476 = _141;
                                        _35484 = _141;
                                        _35492 = _141;
                                        _35500 = asuint(asfloat(heap_ByteAddressBuffer(_30549).Load<uint>((min(((_30562 < _30558) ? _30561 : _30562), 2147483584u) >> 2u) * 4 + 0)));
                                        _35504 = _30372;
                                        _36655 = false;
                                        _36664 = true;
                                    }
                                    _35461 = _35460;
                                    _35469 = _35468;
                                    _35477 = _35476;
                                    _35485 = _35484;
                                    _35493 = _35492;
                                    _35501 = _35500;
                                    _35505 = _35504;
                                    _36656 = _36655;
                                    _36665 = _36664;
                                }
                                else
                                {
                                    _35461 = _141;
                                    _35469 = _141;
                                    _35477 = _141;
                                    _35485 = _141;
                                    _35493 = _141;
                                    _35501 = _141;
                                    _35505 = _141;
                                    _36656 = false;
                                    _36665 = false;
                                }
                                _35462 = _35461;
                                _35470 = _35469;
                                _35478 = _35477;
                                _35486 = _35485;
                                _35494 = _35493;
                                _30571 = _35501;
                                _30572 = _35505;
                                _36550 = _36549;
                                _36657 = _36656;
                                _35321 = _36665;
                            }
                            else
                            {
                                // site 3: trace 2, the heap copy (console view 0xA1F4; root load 0xA240, root skip 0xF848, E 0xA2B0, X 0xF850), replaced by a host ray query (trace_shadow_rays.hlsli) on the structure in the view-heap
                                // slot of light record +0x60 bits 0-23 (read again, 0x9A84); title slot i is host slot i. Departure: a slot
                                // past the title's area (606782) is not traced: the ray misses. Its result in the registers the code after X reads.
                                // The walk's lanes: the root test's (header +48 > 0, the constant 1 on the host) with the lane condition.
                                // Trace 2 is entered with trace 1's hit kind (v14 is not reset, 0xA280-0xA2B0: _17453) and keeps no
                                // barycentrics; the matched path compares t with v29 (_20854), live here (trace_shadow_rays.hlsli,
                                // shadow_rays_body_at).
                                uint _25514;
                                uint _25515;
                                uint _25516;
                                uint _25517;
                                bool _35331;
                                bool _36546;
                                ShadowRaysHit _rh3 = shadow_rays_miss(asfloat(_20853));
                                bool _20938 = false; // !(root > 0)
                                if (_377 ? _20938 : (_17624 ? _20938 : true))
                                {
                                    _25514 = _20853;
                                    _25515 = 0u;
                                    _25516 = 0u;
                                    _25517 = 0u;
                                    _36546 = _36543;
                                    _35331 = true;
                                }
                                else
                                {
                                    ShadowRaysPass _rp3;
                                    _rp3.records = min(asuint(asfloat(table_lists.Load<uint>((min((((_110 + 640u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
                                    _rp3.palette = min(asuint(asfloat(table_lists.Load<uint>((min((((_110 + 448u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u);
                                    _rp3.key52 = ((asuint(asfloat(heap_ByteAddressBuffer(_19690).Load<uint>((min(((_19725 < _19699) ? _19724 : _19725), 2147483584u) >> 2u) * 4 + 0))) << 5u) & 4292870144u) | (_17669 & 2097151u);
                                    _rp3.key53 = _20039;
                                    _rp3.lod_scale = _20614;
                                    _rp3.zero_term = float3(asfloat(_20789), asfloat(_20790), asfloat(_20791));
                                    uint _rs3 = asuint(asfloat(heap_ByteAddressBuffer(_19690).Load<uint>((min(((_19734 < _19699) ? _19701 : _19734), 2147483584u) >> 2u) * 4 + 0))) & 16777215u;
                                    if (shows_structure(_rs3))
                                    {
                                        RaytracingAccelerationStructure _rs3S = ResourceDescriptorHeap[_rs3];
                                        _rh3 = shadow_rays_trace_at(_rs3S, float3(asfloat(_20789), asfloat(_20790), asfloat(_20791)), _20832, float3(_20608, _20610, _20612), asfloat(_20853), _rp3, _72, _17453, _20854);
                                    }
                                    _25514 = asuint(_rh3.t);          // t, else t max
                                    // The committed triangle and instance pointers: after X only tested (!= 0, the kind & 4) and used as the
                                    // addresses of the structure reads, which are the committed getters below.
                                    _25515 = _rh3.hit ? 1u : 0u;
                                    _25516 = _rh3.hit ? 1u : 0u;
                                    _25517 = _rh3.count;          // the pass count, which X counts as a hit when > 0xFFFE: the loop's
                                    _36546 = _36543;          // the translator's loop guard: not tripped
                                    _35331 = true;              // the walk's normal exit
                                }
                                uint _35459;
                                uint _35467;
                                uint _35475;
                                uint _35483;
                                uint _35491;
                                uint _35499;
                                uint _35503;
                                bool _36654;
                                bool _36663;
                                if (_35331)
                                {
                                    bool _25519 = 65534u < _25517;
                                    bool _25522 = 0u != _25515;
                                    uint _25523 = _25522 ? ((4u > (4u & _25515)) ? 1u : 2u) : 0u;
                                    bool _25524 = 0u != _25523;
                                    uint _35458;
                                    uint _35466;
                                    uint _35474;
                                    uint _35482;
                                    uint _35490;
                                    uint _35498;
                                    uint _35502;
                                    bool _36653;
                                    bool _36662;
                                    if (_25519 ? false : (!_25524))
                                    {
                                        _35458 = _25523;
                                        _35466 = _25514;
                                        _35474 = 3296329728u;
                                        _35482 = _20855;
                                        _35490 = 1065353216u;
                                        _35498 = _141;
                                        _35502 = _141;
                                        _36653 = true;
                                        _36662 = false;
                                    }
                                    else
                                    {
                                        bool _25542 = 0u != _25516;
                                        uint _25578 = _rh3.contribution; // instance +52: CommittedInstanceContributionToHitGroupIndex
                                        bool _25583 = _25542 ? (!_25522) : true;
                                        uint _25681;
                                        if (_25519 ? _25583 : (_25524 ? _25583 : true))
                                        {
                                            _25681 = 0u;
                                        }
                                        else
                                        {
                                            _25681 = _rh3.geometry; // triangle +48 >> 8 (instance +60 only its base): CommittedGeometryIndex
                                        }
                                        uint _25690 = asuint(asfloat(table_lists.Load<uint>((min((((_110 + 640u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                        uint _25691 = min(_25690, 999999u);
                                        uint _25700 = asuint(asfloat(view_shifts.Load<uint>((min((min(_25690, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                        uint _25703 = ((_25681 + (16383u & asuint(asfloat(_25578)))) * 116u) + 8u;
                                        uint _25704 = _25703 + _25700;
                                        _35458 = _141;
                                        _35466 = _141;
                                        _35474 = _141;
                                        _35482 = _141;
                                        _35490 = _141;
                                        _35498 = asuint(asfloat(heap_ByteAddressBuffer(_25691).Load<uint>((min(((_25704 < _25700) ? _25703 : _25704), 2147483584u) >> 2u) * 4 + 0)));
                                        _35502 = _25514;
                                        _36653 = false;
                                        _36662 = true;
                                    }
                                    _35459 = _35458;
                                    _35467 = _35466;
                                    _35475 = _35474;
                                    _35483 = _35482;
                                    _35491 = _35490;
                                    _35499 = _35498;
                                    _35503 = _35502;
                                    _36654 = _36653;
                                    _36663 = _36662;
                                }
                                else
                                {
                                    _35459 = _141;
                                    _35467 = _141;
                                    _35475 = _141;
                                    _35483 = _141;
                                    _35491 = _141;
                                    _35499 = _141;
                                    _35503 = _141;
                                    _36654 = false;
                                    _36663 = false;
                                }
                                _35462 = _35459;
                                _35470 = _35467;
                                _35478 = _35475;
                                _35486 = _35483;
                                _35494 = _35491;
                                _30571 = _35499;
                                _30572 = _35503;
                                _36550 = _36546;
                                _36657 = _36654;
                                _35321 = _36663;
                            }
                            uint _35463;
                            uint _35471;
                            uint _35479;
                            uint _35487;
                            uint _35495;
                            bool _36658;
                            if (_35321)
                            {
                                _35463 = _30571;
                                _35471 = _30572;
                                _35479 = _30572;
                                _35487 = _20855;
                                _35495 = 0u;
                                _36658 = true;
                            }
                            else
                            {
                                _35463 = _35462;
                                _35471 = _35470;
                                _35479 = _35478;
                                _35487 = _35486;
                                _35495 = _35494;
                                _36658 = _36657;
                            }
                            _35464 = _35463;
                            _35472 = _35471;
                            _35480 = _35479;
                            _35488 = _35487;
                            _35496 = _35495;
                            _36551 = _36550;
                            _36659 = _36658;
                        }
                        _35465 = _35464;
                        _35473 = _35472;
                        _35481 = _35480;
                        _35489 = _35488;
                        _35497 = _35496;
                        _36552 = _36551;
                        _36660 = _36659;
                    }
                    else
                    {
                        _35465 = _17453;
                        _35473 = _17953;
                        _35481 = 3296329728u;
                        _35489 = _18482;
                        _35497 = 1065353216u;
                        _36552 = _36543;
                        _36660 = true;
                    }
                    _30577 = _35465;
                    _30578 = _35473;
                    _30579 = _35481;
                    _30580 = _35489;
                    _30581 = _35497;
                    _36553 = _36552;
                    _35317 = _36660;
                }
                uint _35453;
                uint _35454;
                uint _35455;
                uint _35456;
                uint _35457;
                bool _36652;
                if (_35317)
                {
                    float _30582 = asfloat(_30579);
                    bool _30586 = ((-1000.0f) < _30582) || ((-1000.0f) > _30582);
                    bool _30588 = _377 ? _30586 : (_17624 && _30586);
                    uint _30590 = _17454 | _30579;
                    bool _30600 = _17688 && (_30586 && ((-1000.0f) == _17536));
                    uint _30608 = _30588 ? ((_377 ? (_17492 ? false : (_17569 ? false : _30600)) : (_17492 ? false : (_17569 ? false : (_17624 && _30600)))) ? _30579 : (_30588 ? asuint(((_30590 & 2147483647u) == 0u) ? asfloat(_30590) : min(_17536, _30582)) : _30578)) : _17454;
                    float _30609 = asfloat(_30608);
                    float _30610 = asfloat(_30588 ? asuint(_17525) : _17566);
                    float _30611 = _30609 * _30610;
                    float _30618 = asfloat(_30588 ? asuint(((_30609 == 0.0f) || (_30610 == 0.0f)) ? 0.0f : _30611) : asuint(_17514));
                    float _30619 = _30618 * _17555;
                    uint _30625 = _30588 ? asuint(((_30618 == 0.0f) || (_17555 == 0.0f)) ? 0.0f : _30619) : _30577;
                    _35453 = _30625;
                    _35454 = _30608;
                    _35455 = _30588 ? asuint(((_30625 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_30625))) : _17566;
                    _35456 = _30580;
                    _35457 = _30581;
                    _36652 = true;
                }
                else
                {
                    _35453 = _141;
                    _35454 = _141;
                    _35455 = _141;
                    _35456 = _141;
                    _35457 = _141;
                    _36652 = false;
                }
                _30633 = _35453;
                _30634 = _35454;
                _30635 = _35455;
                _30636 = _35456;
                _30637 = _35457;
                _36554 = _36553;
                _35315 = _36652;
            }
            if (_35315)
            {
                uint _30642 = min((((_110 + 3520u) >> 5u) << 2u), 2147483584u);
                uint _30643 = _17624 ? 0u : 1065353216u;
                uint _30645 = (asuint(asfloat(heap_ByteAddressBuffer(_17630).Load<uint>((min(((_17677 < _17639) ? _17650 : _17677), 2147483584u) >> 2u) * 4 + 0))) >> 16u) & 511u;
                uint _30649 = (WaveGetLaneIndex() & 3u) << 1u;
                uint _30653 = WaveGetLaneIndex() & 4294967292u;
                uint _30654 = _30653 | ((78u >> _30649) & 3u);
                uint _30655 = WaveReadLaneAt(_1140, _30654);
                uint _30658 = _30653 | ((27u >> _30649) & 3u);
                uint _30659 = WaveReadLaneAt(_1140, _30658);
                uint _30663 = _30653 | ((177u >> _30649) & 3u);
                uint _30664 = WaveReadLaneAt(_1140, _30663);
                uint _30665 = WaveReadLaneAt(_17455, _30654);
                uint _30666 = WaveReadLaneAt(_17455, _30658);
                uint _30667 = WaveReadLaneAt(_17455, _30663);
                uint _30668 = WaveReadLaneAt(_30643, _30654);
                uint _30669 = WaveReadLaneAt(_30643, _30658);
                uint _30670 = WaveReadLaneAt(_30643, _30663);
                uint _33227;
                uint _33228;
                uint _33229;
                uint _33230;
                uint _33231;
                uint _33232;
                if (_17624 || (_17688 ? (!(_30645 < 511u)) : true))
                {
                    bool _32638 = 0u == _457;
                    uint _32642 = asuint(heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((_517 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_430, _415), 0u)).y);
                    uint _32647 = asuint(asfloat(table_lists.Load<uint>((_590 >> 2u) * 4 + 0)));
                    uint _32648 = min(_32647, 999999u);
                    uint _32657 = asuint(asfloat(view_shifts.Load<uint>((min((min(_32647, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                    uint _32658 = 8u + _32657;
                    float _32665 = asfloat(heap_ByteAddressBuffer(_32648).Load<uint>((min(((_32658 < _32657) ? 8u : _32658), 2147483584u) >> 2u) * 4 + 0));
                    uint _32666 = 12u + _32657;
                    float _32674 = asfloat(heap_ByteAddressBuffer(_32648).Load<uint>((min(((_32666 < _32657) ? 12u : _32666), 2147483584u) >> 2u) * 4 + 0)) + 1.0f;
                    float _32675 = _32674 - heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((_30642 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_430, _415), 0u)).x;
                    float _32676 = 1.0f / _32675;
                    float _32683 = _32665 * _32676;
                    bool _32684 = _32665 == 0.0f;
                    float _32687 = (_32684 || (_32676 == 0.0f)) ? 0.0f : _32683;
                    float _32691 = (-0.0f) - _32687;
                    float _32692 = ((1u == (3u & _32642)) || ((2u == (7u & _32642)) || (1u == (1u & (_32642 >> 6u))))) ? _32691 : _32687;
                    bool _32695 = _17688 && (!_32638);
                    uint _32929;
                    uint _32930;
                    if (_377 ? (_17492 ? false : (_17569 ? false : _32695)) : (_17492 ? false : (_17569 ? false : (_17624 && _32695))))
                    {
                        _32929 = _30637;
                        _32930 = 0u;
                    }
                    else
                    {
                        float _32703 = 1.0f / abs(_32692);
                        float _32707 = (-0.0f) - abs(_1139);
                        float _32708 = mad(_32707, _32703, 1.0f);
                        uint _32709 = asuint(_32708);
                        bool _32711 = 0.0199999995529651641845703125f > abs(_32708);
                        bool _32714 = _17688 ? (_32638 && _32711) : _32711;
                        bool _32720 = _377 ? (_17492 ? _32711 : (_17569 ? _32711 : _32714)) : (_17492 ? _32711 : (_17569 ? _32711 : (_17624 ? _32714 : _32711)));
                        bool _32721 = _32711 && (0.0f > _32692);
                        bool _32723 = _17688 ? (_32638 && _32721) : _32721;
                        bool _32733 = _32711 && (0.0f > _1139);
                        bool _32735 = _17688 ? (_32638 && _32733) : _32733;
                        bool _32745 = _32711 && (0.0f < _32692);
                        bool _32747 = _17688 ? (_32638 && _32745) : _32745;
                        bool _32758 = _32711 && (0.0f < _1139);
                        bool _32760 = _17688 ? (_32638 && _32758) : _32758;
                        bool _32771 = _32711 && ((_32720 ? ((_32720 ? ((_377 ? (_17492 ? _32721 : (_17569 ? _32721 : _32723)) : (_17492 ? _32721 : (_17569 ? _32721 : (_17624 ? _32723 : _32721)))) ? 4294967295u : 0u) : _32709) + uint(_377 ? (_17492 ? _32745 : (_17569 ? _32745 : _32747)) : (_17492 ? _32745 : (_17569 ? _32745 : (_17624 ? _32747 : _32745))))) : _32709) != (_32720 ? ((_32720 ? ((_377 ? (_17492 ? _32733 : (_17569 ? _32733 : _32735)) : (_17492 ? _32733 : (_17569 ? _32733 : (_17624 ? _32735 : _32733)))) ? 4294967295u : 0u) : 0u) + uint(_377 ? (_17492 ? _32758 : (_17569 ? _32758 : _32760)) : (_17492 ? _32758 : (_17569 ? _32758 : (_17624 ? _32760 : _32758))))) : 0u));
                        bool _32773 = _17688 ? (_32638 && _32771) : _32771;
                        bool _32782 = 4294967295u == (_32720 ? ((_377 ? (_17492 ? _32771 : (_17569 ? _32771 : _32773)) : (_17492 ? _32771 : (_17569 ? _32771 : (_17624 ? _32773 : _32771)))) ? 4294967295u : 0u) : 4294967295u);
                        bool _32783 = !_32782;
                        bool _32785 = _17688 ? (_32638 ? _32783 : true) : _32783;
                        uint _35445;
                        uint _35446;
                        if (_377 ? (_17492 ? _32783 : (_17569 ? _32783 : _32785)) : (_17492 ? _32783 : (_17569 ? _32783 : (_17624 ? _32785 : _32783))))
                        {
                            _35445 = _17455;
                            _35446 = 0u;
                        }
                        else
                        {
                            float _32794 = 1.0f / abs(asfloat(_30664));
                            float _32795 = asfloat(_30667);
                            float _32796 = 0.25f * _32795;
                            bool _32797 = _32795 == 0.0f;
                            float _32800 = 1.0f / asfloat(2147483647u & _1140);
                            float _32801 = asfloat(_17455);
                            float _32805 = 1.0f / abs(asfloat(_30655));
                            float _32807 = (-0.0f) - asfloat(2147483647u & asuint(_32692));
                            float _32809 = asfloat(_30665);
                            float _32813 = 1.0f / abs(asfloat(_30659));
                            bool _32816 = 0.02500000037252902984619140625f > abs(mad(_32807, _32794, 1.0f));
                            float _32817 = asfloat(_30666);
                            bool _32822 = 0.02500000037252902984619140625f > abs(mad(_32807, _32800, 1.0f));
                            bool _32825 = 0.02500000037252902984619140625f > abs(mad(_32807, _32805, 1.0f));
                            bool _32826 = _32782 && _32816;
                            bool _32828 = _17688 ? (_32638 && _32826) : _32826;
                            bool _32836 = _32782 && _32822;
                            bool _32838 = _17688 ? (_32638 && _32836) : _32836;
                            bool _32847 = 0.02500000037252902984619140625f > abs(mad(_32807, _32813, 1.0f));
                            bool _32848 = _32782 && _32825;
                            bool _32850 = _17688 ? (_32638 && _32848) : _32848;
                            bool _32858 = _32782 && _32847;
                            bool _32860 = _17688 ? (_32638 && _32858) : _32858;
                            bool _32871 = _32816 ? false : (_32822 ? false : (_32825 ? false : (!_32847)));
                            bool _32873 = _17688 ? (_32638 ? _32871 : true) : _32871;
                            uint _32925;
                            uint _32926;
                            if (_377 ? (_17492 ? _32871 : (_17569 ? _32871 : _32873)) : (_17492 ? _32871 : (_17569 ? _32871 : (_17624 ? _32873 : _32871))))
                            {
                                _32925 = asuint(mad(0.25f, _32817, mad(0.25f, _32809, mad(0.25f, _32801, _32797 ? 0.0f : _32796))));
                                _32926 = 0u;
                            }
                            else
                            {
                                float _32880 = asfloat((_377 ? (_17492 ? _32836 : (_17569 ? _32836 : _32838)) : (_17492 ? _32836 : (_17569 ? _32836 : (_17624 ? _32838 : _32836)))) ? 1065353216u : 0u);
                                float _32881 = asfloat((_377 ? (_17492 ? _32826 : (_17569 ? _32826 : _32828)) : (_17492 ? _32826 : (_17569 ? _32826 : (_17624 ? _32828 : _32826)))) ? 1065353216u : 0u);
                                float _32882 = _32880 + _32881;
                                float _32883 = asfloat((_377 ? (_17492 ? _32858 : (_17569 ? _32858 : _32860)) : (_17492 ? _32858 : (_17569 ? _32858 : (_17624 ? _32860 : _32858)))) ? 1065353216u : 0u);
                                float _32884 = asfloat((_377 ? (_17492 ? _32848 : (_17569 ? _32848 : _32850)) : (_17492 ? _32848 : (_17569 ? _32848 : (_17624 ? _32850 : _32848)))) ? 1065353216u : 0u);
                                float _32885 = _32883 + _32884;
                                float _32886 = _32882 + _32885;
                                float _32887 = 1.0f / _32886;
                                float _32888 = _32887 * _32881;
                                bool _32889 = _32887 == 0.0f;
                                float _32892 = (_32889 || (_32881 == 0.0f)) ? 0.0f : _32888;
                                float _32893 = _32887 * _32880;
                                float _32896 = (_32889 || (_32880 == 0.0f)) ? 0.0f : _32893;
                                float _32897 = _32887 * _32884;
                                float _32900 = (_32889 || (_32884 == 0.0f)) ? 0.0f : _32897;
                                float _32901 = _32887 * _32883;
                                float _32904 = (_32889 || (_32883 == 0.0f)) ? 0.0f : _32901;
                                float _32905 = _32795 * _32892;
                                bool _32906 = _32892 == 0.0f;
                                float _32909 = asfloat(_30670);
                                float _32910 = _32909 * _32892;
                                _32925 = asuint(mad(_32817, _32904, mad(_32809, _32900, mad(_32801, _32896, (_32797 || _32906) ? 0.0f : _32905))));
                                _32926 = asuint(mad(asfloat(_30669), _32904, mad(asfloat(_30668), _32900, mad(asfloat(_30643), _32896, ((_32909 == 0.0f) || _32906) ? 0.0f : _32910))));
                            }
                            _35445 = _32925;
                            _35446 = uint(asfloat(_32926));
                        }
                        _32929 = _35445;
                        _32930 = _35446;
                    }
                    uint _32940 = _413 + (1u | _409);
                    uint _32955 = asuint(heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((_517 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_32940, _415), 0u)).y);
                    bool _32956 = 1u == _457;
                    float _32957 = asfloat(_32929);
                    float _32958 = _32957 * _32957;
                    float _32961 = _32674 - heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((_30642 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_32940, _415), 0u)).x;
                    float _32962 = 1.0f / _32961;
                    float _32970 = _32665 * _32962;
                    float _32973 = (_32684 || (_32962 == 0.0f)) ? 0.0f : _32970;
                    float _32978 = (-0.0f) - _32973;
                    float _32979 = ((1u == (3u & _32955)) || ((2u == (7u & _32955)) || (1u == (1u & (_32955 >> 6u))))) ? _32978 : _32973;
                    bool _32982 = _17688 && (!_32956);
                    uint _33218;
                    uint _33219;
                    if (_377 ? (_17492 ? false : (_17569 ? false : _32982)) : (_17492 ? false : (_17569 ? false : (_17624 && _32982))))
                    {
                        _33218 = 0u;
                        _33219 = _30637;
                    }
                    else
                    {
                        float _32990 = 1.0f / abs(_32979);
                        float _32994 = (-0.0f) - abs(_1139);
                        float _32995 = mad(_32994, _32990, 1.0f);
                        uint _32996 = asuint(_32995);
                        bool _32998 = 0.0199999995529651641845703125f > abs(_32995);
                        bool _33001 = _17688 ? (_32956 && _32998) : _32998;
                        bool _33007 = _377 ? (_17492 ? _32998 : (_17569 ? _32998 : _33001)) : (_17492 ? _32998 : (_17569 ? _32998 : (_17624 ? _33001 : _32998)));
                        bool _33008 = _32998 && (0.0f > _32979);
                        bool _33010 = _17688 ? (_32956 && _33008) : _33008;
                        bool _33020 = _32998 && (0.0f > _1139);
                        bool _33022 = _17688 ? (_32956 && _33020) : _33020;
                        bool _33032 = _32998 && (0.0f < _32979);
                        bool _33034 = _17688 ? (_32956 && _33032) : _33032;
                        bool _33045 = _32998 && (0.0f < _1139);
                        bool _33047 = _17688 ? (_32956 && _33045) : _33045;
                        bool _33058 = _32998 && ((_33007 ? ((_33007 ? ((_377 ? (_17492 ? _33008 : (_17569 ? _33008 : _33010)) : (_17492 ? _33008 : (_17569 ? _33008 : (_17624 ? _33010 : _33008)))) ? 4294967295u : 0u) : _32996) + uint(_377 ? (_17492 ? _33032 : (_17569 ? _33032 : _33034)) : (_17492 ? _33032 : (_17569 ? _33032 : (_17624 ? _33034 : _33032))))) : _32996) != (_33007 ? ((_33007 ? ((_377 ? (_17492 ? _33020 : (_17569 ? _33020 : _33022)) : (_17492 ? _33020 : (_17569 ? _33020 : (_17624 ? _33022 : _33020)))) ? 4294967295u : 0u) : 4294967295u) + uint(_377 ? (_17492 ? _33045 : (_17569 ? _33045 : _33047)) : (_17492 ? _33045 : (_17569 ? _33045 : (_17624 ? _33047 : _33045))))) : _1140));
                        bool _33060 = _17688 ? (_32956 && _33058) : _33058;
                        bool _33069 = 4294967295u == (_33007 ? ((_377 ? (_17492 ? _33058 : (_17569 ? _33058 : _33060)) : (_17492 ? _33058 : (_17569 ? _33058 : (_17624 ? _33060 : _33058)))) ? 4294967295u : 0u) : 4294967295u);
                        bool _33070 = !_33069;
                        bool _33072 = _17688 ? (_32956 ? _33070 : true) : _33070;
                        uint _35443;
                        uint _35444;
                        if (_377 ? (_17492 ? _33070 : (_17569 ? _33070 : _33072)) : (_17492 ? _33070 : (_17569 ? _33070 : (_17624 ? _33072 : _33070))))
                        {
                            _35443 = 0u;
                            _35444 = _17455;
                        }
                        else
                        {
                            float _33081 = 1.0f / abs(asfloat(_30664));
                            float _33082 = asfloat(_30667);
                            float _33083 = 0.25f * _33082;
                            bool _33084 = _33082 == 0.0f;
                            float _33087 = 1.0f / asfloat(2147483647u & _1140);
                            float _33088 = asfloat(_17455);
                            float _33092 = 1.0f / abs(asfloat(_30655));
                            float _33094 = (-0.0f) - asfloat(2147483647u & asuint(_32979));
                            float _33096 = asfloat(_30665);
                            float _33100 = 1.0f / abs(asfloat(_30659));
                            bool _33103 = 0.02500000037252902984619140625f > abs(mad(_33094, _33081, 1.0f));
                            float _33104 = asfloat(_30666);
                            bool _33109 = 0.02500000037252902984619140625f > abs(mad(_33094, _33087, 1.0f));
                            bool _33112 = 0.02500000037252902984619140625f > abs(mad(_33094, _33092, 1.0f));
                            bool _33113 = _33069 && _33103;
                            bool _33115 = _17688 ? (_32956 && _33113) : _33113;
                            bool _33123 = _33069 && _33109;
                            bool _33125 = _17688 ? (_32956 && _33123) : _33123;
                            bool _33134 = 0.02500000037252902984619140625f > abs(mad(_33094, _33100, 1.0f));
                            bool _33135 = _33069 && _33112;
                            bool _33137 = _17688 ? (_32956 && _33135) : _33135;
                            bool _33145 = _33069 && _33134;
                            bool _33147 = _17688 ? (_32956 && _33145) : _33145;
                            bool _33158 = _33103 ? false : (_33109 ? false : (_33112 ? false : (!_33134)));
                            bool _33160 = _17688 ? (_32956 ? _33158 : true) : _33158;
                            uint _33212;
                            uint _33213;
                            if (_377 ? (_17492 ? _33158 : (_17569 ? _33158 : _33160)) : (_17492 ? _33158 : (_17569 ? _33158 : (_17624 ? _33160 : _33158))))
                            {
                                _33212 = 0u;
                                _33213 = asuint(mad(0.25f, _33104, mad(0.25f, _33096, mad(0.25f, _33088, _33084 ? 0.0f : _33083))));
                            }
                            else
                            {
                                float _33167 = asfloat((_377 ? (_17492 ? _33123 : (_17569 ? _33123 : _33125)) : (_17492 ? _33123 : (_17569 ? _33123 : (_17624 ? _33125 : _33123)))) ? 1065353216u : 0u);
                                float _33168 = asfloat((_377 ? (_17492 ? _33113 : (_17569 ? _33113 : _33115)) : (_17492 ? _33113 : (_17569 ? _33113 : (_17624 ? _33115 : _33113)))) ? 1065353216u : 0u);
                                float _33169 = _33167 + _33168;
                                float _33170 = asfloat((_377 ? (_17492 ? _33145 : (_17569 ? _33145 : _33147)) : (_17492 ? _33145 : (_17569 ? _33145 : (_17624 ? _33147 : _33145)))) ? 1065353216u : 0u);
                                float _33171 = asfloat((_377 ? (_17492 ? _33135 : (_17569 ? _33135 : _33137)) : (_17492 ? _33135 : (_17569 ? _33135 : (_17624 ? _33137 : _33135)))) ? 1065353216u : 0u);
                                float _33172 = _33170 + _33171;
                                float _33173 = _33169 + _33172;
                                float _33174 = 1.0f / _33173;
                                float _33175 = _33174 * _33168;
                                bool _33176 = _33174 == 0.0f;
                                float _33179 = (_33176 || (_33168 == 0.0f)) ? 0.0f : _33175;
                                float _33180 = _33174 * _33167;
                                float _33183 = (_33176 || (_33167 == 0.0f)) ? 0.0f : _33180;
                                float _33184 = _33174 * _33171;
                                float _33187 = (_33176 || (_33171 == 0.0f)) ? 0.0f : _33184;
                                float _33188 = _33174 * _33170;
                                float _33191 = (_33176 || (_33170 == 0.0f)) ? 0.0f : _33188;
                                float _33192 = _33082 * _33179;
                                bool _33193 = _33179 == 0.0f;
                                float _33196 = asfloat(_30670);
                                float _33197 = _33196 * _33179;
                                _33212 = asuint(mad(asfloat(_30669), _33191, mad(asfloat(_30668), _33187, mad(asfloat(_30643), _33183, ((_33196 == 0.0f) || _33193) ? 0.0f : _33197))));
                                _33213 = asuint(mad(_33104, _33191, mad(_33096, _33187, mad(_33088, _33183, (_33084 || _33193) ? 0.0f : _33192))));
                            }
                            _35443 = uint(asfloat(_33212));
                            _35444 = _33213;
                        }
                        _33218 = _35443;
                        _33219 = _35444;
                    }
                    float _33220 = asfloat(_33219);
                    float _33222 = _33220 + _32957;
                    _33227 = _33218;
                    _33228 = uint(mad(_32957, 255.0f, 0.5f));
                    _33229 = uint(mad(_33220, 255.0f, 0.5f));
                    _33230 = asuint(mad(_33220, _33220, (_32957 == 0.0f) ? 0.0f : _32958));
                    _33231 = _32930;
                    _33232 = asuint(_33222);
                }
                else
                {
                    uint _30678 = min((((_106 + 288u) >> 5u) << 2u), 2147483584u);
                    uint _30723 = asuint(asfloat(table_lists.Load<uint>((min((((_106 + 160u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                    uint _30724 = min(_30723, 999999u);
                    uint _30733 = asuint(asfloat(view_shifts.Load<uint>((min((min(_30723, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                    uint _30738 = asuint(asfloat(table_lists.Load<uint>((_590 >> 2u) * 4 + 0)));
                    uint _30739 = min(_30738, 999999u);
                    uint _30748 = asuint(asfloat(view_shifts.Load<uint>((min((min(_30738, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                    uint _30757 = asuint(asfloat(table_lists.Load<uint>((min((((_106 + 128u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                    uint _30758 = min(_30757, 999999u);
                    uint _30767 = asuint(asfloat(view_shifts.Load<uint>((min((min(_30757, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                    uint _30770 = _30645 << 3u;
                    float _30773 = asfloat(_17451);
                    float _30774 = _30773 * _30773;
                    bool _30775 = _30773 == 0.0f;
                    bool _30777 = 0u == _457;
                    uint _30782 = (_377 ? (_17492 ? false : (_17569 ? false : (_17688 && (0u != _457)))) : false) ? _30637 : _17455;
                    float _30783 = asfloat(_17452);
                    float4 _30785 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((_30678 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_430, _415), 0u));
                    uint _30792 = asuint(heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((_517 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_430, _415), 0u)).y);
                    float _30796 = asfloat(_17450);
                    uint _30798 = 4u + _30748;
                    float _30805 = asfloat(heap_ByteAddressBuffer(_30739).Load<uint>((min(((_30798 < _30748) ? 4u : _30798), 2147483584u) >> 2u) * 4 + 0));
                    uint _30806 = 8u + _30748;
                    float _30813 = asfloat(heap_ByteAddressBuffer(_30739).Load<uint>((min(((_30806 < _30748) ? 8u : _30806), 2147483584u) >> 2u) * 4 + 0));
                    uint _30814 = 12u + _30748;
                    uint _30826 = asuint(asfloat(table_lists.Load<uint>((_117 >> 2u) * 4 + 0)));
                    bool _30828 = (_30826 >> 31u) != 0u;
                    uint _30832 = min((_30828 ? 606783u : _30826), 999999u);
                    uint _30843 = 68u + _30748;
                    float _30850 = asfloat(heap_ByteAddressBuffer(_30739).Load<uint>((min(((_30843 < _30748) ? 68u : _30843), 2147483584u) >> 2u) * 4 + 0));
                    uint _30851 = 72u + _30748;
                    float _30858 = asfloat(heap_ByteAddressBuffer(_30739).Load<uint>((min(((_30851 < _30748) ? 72u : _30851), 2147483584u) >> 2u) * 4 + 0));
                    uint _30859 = 76u + _30748;
                    float _30866 = asfloat(heap_ByteAddressBuffer(_30739).Load<uint>((min(((_30859 < _30748) ? 76u : _30859), 2147483584u) >> 2u) * 4 + 0));
                    uint _30867 = 80u + _30748;
                    float _30874 = asfloat(heap_ByteAddressBuffer(_30739).Load<uint>((min(((_30867 < _30748) ? 80u : _30867), 2147483584u) >> 2u) * 4 + 0));
                    float _30875 = rsqrt(mad(_30796, _30796, mad(_30783, _30783, _30775 ? 0.0f : _30774)));
                    float _30876 = _30875 * _30783;
                    bool _30877 = _30875 == 0.0f;
                    float _30880 = (_30877 || (_30783 == 0.0f)) ? 0.0f : _30876;
                    float _30881 = _30875 * _30773;
                    float _30883 = (_30877 || _30775) ? 0.0f : _30881;
                    uint _30884 = asuint(_30883);
                    float _30885 = _30875 * _30796;
                    float _30888 = (_30877 || (_30796 == 0.0f)) ? 0.0f : _30885;
                    float _30889 = asfloat(heap_ByteAddressBuffer(_30739).Load<uint>((min(((_30814 < _30748) ? 12u : _30814), 2147483584u) >> 2u) * 4 + 0)) + 1.0f;
                    uint _30891 = _30770 + _30733;
                    uint _30899 = asuint(asfloat(heap_ByteAddressBuffer(_30724).Load<uint>((min(((_30891 < _30733) ? _30770 : _30891), 2147483584u) >> 2u) * 4 + 0)));
                    uint _30900 = _30770 + 4u;
                    uint _30901 = _30900 + _30733;
                    uint _30909 = asuint(asfloat(heap_ByteAddressBuffer(_30724).Load<uint>((min(((_30901 < _30733) ? _30900 : _30901), 2147483584u) >> 2u) * 4 + 0)));
                    uint _30910 = _30770 + _30767;
                    uint _30918 = asuint(asfloat(heap_ByteAddressBuffer(_30758).Load<uint>((min(((_30910 < _30767) ? _30770 : _30910), 2147483584u) >> 2u) * 4 + 0)));
                    uint _30919 = _30900 + _30767;
                    uint _30927 = asuint(asfloat(heap_ByteAddressBuffer(_30758).Load<uint>((min(((_30919 < _30767) ? _30900 : _30919), 2147483584u) >> 2u) * 4 + 0)));
                    uint _30928 = WaveReadLaneFirst(uint(asfloat(uint2(_141, heap_ByteAddressBuffer(_30832).Load<uint>(((min(((_30828 ? (_30826 << 4u) : 0u) + 192u), 2147483584u) >> 2u) + 1u) * 4 + 0))).y));
                    float _30929 = 0.5f + float(_430);
                    float _30932 = float((_30928 & 63u) & 255u);
                    float _30933 = 0.61803400516510009765625f * _30932;
                    float _30936 = _30889 - heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((_30642 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_430, _415), 0u)).x;
                    float _30937 = 1.0f / _30936;
                    float _30938 = _30813 * _30937;
                    bool _30939 = _30813 == 0.0f;
                    float _30942 = (_30939 || (_30937 == 0.0f)) ? 0.0f : _30938;
                    float _30943 = _30785.x + _30929;
                    float _30947 = _30785.y + _796;
                    float _30948 = _30866 * _30943;
                    bool _30949 = _30866 == 0.0f;
                    float _30956 = _30874 * _30947;
                    bool _30957 = _30874 == 0.0f;
                    float _30961 = mad(_30850, (_30949 || (_30943 == 0.0f)) ? 0.0f : _30948, -0.5f);
                    float _30964 = frac(mad(0.61803400516510009765625f, _30932, heap_Texture2DArray_float4(min(asuint(asfloat(table_lists.Load<uint>((_395 >> 2u) * 4 + 0))), 999999u)).Load(int4(uint3(62u & _409, _407, 0u), 0u)).x));
                    float _30966 = (_30964 >= 1.0f) ? 0.999999940395355224609375f : _30964;
                    float _30967 = mad(_30858, (_30957 || (_30947 == 0.0f)) ? 0.0f : _30956, -0.5f);
                    uint _30968 = uint(_30961);
                    float _30974 = (-0.0f) - _30942;
                    float _30975 = ((1u == (3u & _30792)) || ((2u == (7u & _30792)) || (1u == (1u & (_30792 >> 6u))))) ? _30974 : _30942;
                    uint _30976 = uint(_30967);
                    uint _31630;
                    uint _31631;
                    uint _31632;
                    if ((_30918 > _30968) || (_30927 < _30968))
                    {
                        _31630 = 0u;
                        _31631 = 1065353216u;
                        _31632 = _30782;
                    }
                    else
                    {
                        uint _30978 = _150 + 1u;
                        uint _30982 = (_149 << 2u) & 4u;
                        float _30985 = frac(_30961);
                        float _30987 = (_30985 >= 1.0f) ? 0.999999940395355224609375f : _30985;
                        float _30988 = 1.0f / float(_30978 & 255u);
                        float _30989 = frac(_30967);
                        float _30991 = (_30989 >= 1.0f) ? 0.999999940395355224609375f : _30989;
                        float _30992 = 1.0f - _30987;
                        float _30994 = 4294966784.0f * _30988;
                        uint _30999 = WaveReadLaneFirst(uint((_30988 == 0.0f) ? 0.0f : _30994));
                        uint _31011 = uint((uint64_t(_30968) * uint64_t(_30999 + uint((uint64_t(_30999) * uint64_t((~_150) * _30999)) >> 32ull))) >> 32ull);
                        uint _31013 = _30968 - (_31011 * _30978);
                        bool _31015 = _30978 <= _31013;
                        uint _31018 = _31015 ? (1u + _31011) : _31011;
                        uint _31023 = _30899 + _30968;
                        uint _31028 = _30909 + _30976;
                        float _31034 = 1.0f - _30991;
                        float _31035 = mad(_30992, _30991, _31034);
                        float _31036 = mad(_30991, _30987, _31035);
                        bool _31039 = (0.0f < _31036) || (0.0f > _31036);
                        float _31040 = _31034 * _30992;
                        uint _31046 = _31039 ? asuint(((_31034 == 0.0f) || (_30992 == 0.0f)) ? 0.0f : _31040) : asuint(_30992);
                        float _31047 = _31036 * _30966;
                        uint _31054 = _31039 ? 0u : 4294967295u;
                        float _31055 = asfloat(_31039 ? asuint(((_31036 == 0.0f) || (_30966 == 0.0f)) ? 0.0f : _31047) : _30636);
                        bool _31057 = _31055 > asfloat(_31046);
                        bool _31059 = _31039 && _31057;
                        uint _31068 = _31059 ? ((_31039 && (_31057 && (_31055 > _31034))) ? (_31059 ? ((_31039 && (_31057 && (_31055 > _31035))) ? 3u : 2u) : _31054) : 1u) : _31054;
                        uint _31069 = 1u & _31068;
                        uint _31070 = _31068 >> 1u;
                        uint _31071 = _31069 + ((_30982 ^ 7u) & ((_30978 <= (_31015 ? (_31013 - _30978) : _31013)) ? (1u + _31018) : _31018));
                        uint _31072 = _31070 + (7u & _30976);
                        bool _31077 = int(7u) < int(_31072);
                        uint _31083 = _31077 ? (_31072 + (_31077 ? ((_31077 ? uint(int(_31072) >> int(31u)) : _31071) >> 29u) : _31071)) : _31071;
                        uint _31086 = _31077 ? (4294967288u & _31083) : _31046;
                        uint _31090 = _31077 ? (_31072 - _31086) : _31072;
                        uint _31110;
                        uint _31111;
                        if (_31077)
                        {
                            _31110 = _31090;
                            _31111 = _31077 ? uint(int(_31083) >> int(3u)) : _31071;
                        }
                        else
                        {
                            bool _31091 = int(0u) > int(_31090);
                            uint _31093 = _31091 ? (1u + _31090) : _31090;
                            uint _31099 = _31091 ? (_31093 + (_31091 ? ((_31091 ? uint(int(_31093) >> int(31u)) : 0u) >> 29u) : 0u)) : 0u;
                            _31110 = _31091 ? (7u + (_31091 ? (_31093 - (_31091 ? (4294967288u & _31099) : _31086)) : _31090)) : _31090;
                            _31111 = _31091 ? (4294967295u + (_31091 ? uint(int(_31099) >> int(3u)) : 0u)) : 0u;
                        }
                        uint _31124 = ((7u < _31071) ? (_31071 >> 3u) : 0u) + uint(int(_31023 + (uint(int(_31023) >> int(31u)) >> 29u)) >> int(3u));
                        uint _31125 = _31111 + uint(int(_31028 + (uint(int(_31028) >> int(31u)) >> 29u)) >> int(3u));
                        uint _31129 = asuint(heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_106 + 320u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_31124, _31125), 0u)).x);
                        uint _31253;
                        uint _31254;
                        if (4294967295u != _31129)
                        {
                            float _31144 = float(_31129);
                            float _31149 = 1.0f / asfloat((_150 != 0u) ? 1097859072u : 1132396544u);
                            float _31150 = _31144 * _31149;
                            uint _35451;
                            uint _35452;
                            if (255u < _31129)
                            {
                                uint _31175 = 4294967040u + _31129;
                                uint _31182 = asuint(asfloat(table_lists.Load<uint>((_117 >> 2u) * 4 + 0)));
                                bool _31184 = (_31182 >> 31u) != 0u;
                                uint _31188 = min((_31184 ? 606783u : _31182), 999999u);
                                uint _31196 = asuint(asfloat(heap_ByteAddressBuffer(_31188).Load<uint>((min(((_31184 ? (_31182 << 4u) : 0u) + 80u), 2147483584u) >> 2u) * 4 + 0)));
                                float _31199 = 1.0f / float(_31196);
                                float _31200 = 4294966784.0f * _31199;
                                uint _31204 = WaveReadLaneFirst(uint((_31199 == 0.0f) ? 0.0f : _31200));
                                uint _31216 = uint((uint64_t(_31175) * uint64_t(_31204 + uint((uint64_t(_31204) * uint64_t((-_31196) * _31204)) >> 32ull))) >> 32ull);
                                uint _31219 = _31175 - (_31216 * _31196);
                                bool _31220 = _31196 <= _31219;
                                uint _31222 = _31220 ? (1u + _31216) : _31216;
                                uint _31226 = (_31196 <= (_31220 ? (_31219 - _31196) : _31219)) ? (1u + _31222) : _31222;
                                uint _31236 = asuint(heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_106 + 224u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2((((_30982 ^ 4u) + 4u) * (_31175 - (_31226 * _31196))) + (7u & _31071), (_31226 << 3u) + _31110), 0u)).x);
                                float _31241 = float((_31236 >> 2u) & 255u);
                                float _31245 = 0.01587301678955554962158203125f * _31241;
                                float _31248 = (_31241 == 0.0f) ? 0.0f : _31245;
                                float _31249 = _31248 * _31248;
                                _35451 = asuint((_31248 == 0.0f) ? 0.0f : _31249);
                                _35452 = asuint(float((_31236 & 3u) & 255u));
                            }
                            else
                            {
                                _35451 = asuint(((_31144 == 0.0f) || (_31149 == 0.0f)) ? 0.0f : _31150);
                                _35452 = asuint(float(asuint(heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_106 + 352u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_31124, _31125), 0u)).x)));
                            }
                            _31253 = _35451;
                            _31254 = _35452;
                        }
                        else
                        {
                            _31253 = _30782;
                            _31254 = 0u;
                        }
                        float _31261 = 0.5f + float(int(uint(int(_30961)) + _31069));
                        float _31262 = 0.5f + float(int(uint(int(_30967)) + _31070));
                        float _31263 = _30866 * _31261;
                        float _31266 = (_30949 || (_31261 == 0.0f)) ? 0.0f : _31263;
                        uint _31267 = asuint(_31266);
                        float _31268 = _30874 * _31262;
                        float _31271 = (_30957 || (_31262 == 0.0f)) ? 0.0f : _31268;
                        uint _31272 = asuint(_31271);
                        float _31273 = mad(_31266, 2.0f, -1.0f);
                        bool _31277 = abs(_31273) < 1.0f;
                        bool _31279 = abs(mad(_31271, 2.0f, -1.0f)) < 1.0f;
                        bool _31280 = !_30777;
                        uint _31285 = (_377 ? (_17492 ? _31280 : (_17569 ? _31280 : (_17688 ? false : _31280))) : _31280) ? 4294967295u : 0u;
                        uint _31622;
                        uint _31623;
                        uint _31624;
                        uint _31625;
                        if (_31277 ? (!_31279) : true)
                        {
                            _31622 = _31285;
                            _31623 = 0u;
                            _31624 = 1065353216u;
                            _31625 = _30782;
                        }
                        else
                        {
                            float _31300 = 1.0f / _30858;
                            float _31301 = _30929 + _30929;
                            float _31303 = asfloat(_31254);
                            float _31305 = mad(_31301, _30866, -1.0f);
                            uint _31308 = WaveGetLaneIndex() & 4294967292u;
                            float _31317 = asfloat(QuadReadLaneAt(_31267, 0u));
                            float _31318 = asfloat(QuadReadLaneAt(_31272, 0u));
                            float _31323 = asfloat(QuadReadLaneAt(_31267, 1u)) - _31317;
                            float _31324 = asfloat(QuadReadLaneAt(_31267, 2u)) - _31317;
                            float _31325 = asfloat(QuadReadLaneAt(_31272, 1u)) - _31318;
                            float _31326 = asfloat(QuadReadLaneAt(_31272, 2u)) - _31318;
                            uint _31337 = asuint(asfloat(table_lists.Load<uint>((_590 >> 2u) * 4 + 0)));
                            uint _31338 = min(_31337, 999999u);
                            uint _31347 = asuint(asfloat(view_shifts.Load<uint>((min((min(_31337, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                            float _31348 = _30805 + _30805;
                            float _31349 = abs(_30975);
                            float _31350 = _31349 * _31348;
                            float _31354 = ((_31349 == 0.0f) || (_31348 == 0.0f)) ? 0.0f : _31350;
                            float _31355 = _31354 * _31300;
                            float _31359 = ((_31354 == 0.0f) || (_31300 == 0.0f)) ? 0.0f : _31355;
                            float _31361 = _796 + _796;
                            float _31362 = (-0.0f) - _31361;
                            float _31363 = mad(_31362, _30874, 1.0f);
                            uint _31364 = 16u + _31347;
                            uint _31372 = 20u + _31347;
                            uint _31380 = 24u + _31347;
                            uint _31388 = 28u + _31347;
                            uint _31396 = 32u + _31347;
                            uint _31404 = 36u + _31347;
                            uint _31412 = 40u + _31347;
                            uint _31420 = 44u + _31347;
                            uint _31428 = 48u + _31347;
                            float _31442 = 1.0f - mad(_30874, _31262, _31271);
                            uint _31451 = asuint(asfloat(table_lists.Load<uint>((min((((_110 + 5824u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                            bool _31453 = (_31451 >> 31u) != 0u;
                            uint _31456 = _31453 ? (_31451 << 4u) : 0u;
                            uint _31457 = min((_31453 ? 606783u : _31451), 999999u);
                            uint _31460 = min(_31456, 2147483584u) >> 2u;
                            float3 _31470 = asfloat(uint3(heap_ByteAddressBuffer(_31457).Load<uint>(_31460 * 4 + 0), heap_ByteAddressBuffer(_31457).Load<uint>((_31460 + 1u) * 4 + 0), heap_ByteAddressBuffer(_31457).Load<uint>((_31460 + 2u) * 4 + 0)));
                            uint _31476 = min((_31456 + 16u), 2147483584u) >> 2u;
                            float3 _31486 = asfloat(uint3(heap_ByteAddressBuffer(_31457).Load<uint>(_31476 * 4 + 0), heap_ByteAddressBuffer(_31457).Load<uint>((_31476 + 1u) * 4 + 0), heap_ByteAddressBuffer(_31457).Load<uint>((_31476 + 2u) * 4 + 0)));
                            uint _31492 = min((_31456 + 32u), 2147483584u) >> 2u;
                            float3 _31502 = asfloat(uint3(heap_ByteAddressBuffer(_31457).Load<uint>(_31492 * 4 + 0), heap_ByteAddressBuffer(_31457).Load<uint>((_31492 + 1u) * 4 + 0), heap_ByteAddressBuffer(_31457).Load<uint>((_31492 + 2u) * 4 + 0)));
                            uint _31508 = min((_31456 + 48u), 2147483584u) >> 2u;
                            float3 _31518 = asfloat(uint3(heap_ByteAddressBuffer(_31457).Load<uint>(_31508 * 4 + 0), heap_ByteAddressBuffer(_31457).Load<uint>((_31508 + 1u) * 4 + 0), heap_ByteAddressBuffer(_31457).Load<uint>((_31508 + 2u) * 4 + 0)));
                            float _31525 = mad(_31470.x, _31273, mad(_31470.y, _31442, _31470.z));
                            float _31526 = mad(_31486.x, _31273, mad(_31486.y, _31442, _31486.z));
                            float _31527 = mad(_31502.x, _31273, mad(_31502.y, _31442, _31502.z));
                            float _31528 = abs(heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_106 + 256u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).SampleGrad(_73, float2(_31266, _31271), float2(_31323, _31325), float2(_31324, _31326)).x);
                            float _31529 = _31525 * _31528;
                            bool _31531 = _31528 == 0.0f;
                            float _31534 = _31526 * _31528;
                            float _31538 = _31527 * _31528;
                            float _31542 = (-0.0f) - (((_31525 == 0.0f) || _31531) ? 0.0f : _31529);
                            float _31544 = (-0.0f) - (((_31526 == 0.0f) || _31531) ? 0.0f : _31534);
                            float _31546 = (-0.0f) - (((_31527 == 0.0f) || _31531) ? 0.0f : _31538);
                            float _31548 = _31518.x + mad(mad(asfloat(heap_ByteAddressBuffer(_31338).Load<uint>((min(((_31364 < _31347) ? 16u : _31364), 2147483584u) >> 2u) * 4 + 0)), _31305, mad(_31363, asfloat(heap_ByteAddressBuffer(_31338).Load<uint>((min(((_31372 < _31347) ? 20u : _31372), 2147483584u) >> 2u) * 4 + 0)), asfloat(heap_ByteAddressBuffer(_31338).Load<uint>((min(((_31380 < _31347) ? 24u : _31380), 2147483584u) >> 2u) * 4 + 0)))), _31349, _31542);
                            float _31549 = _31518.y + mad(mad(asfloat(heap_ByteAddressBuffer(_31338).Load<uint>((min(((_31388 < _31347) ? 28u : _31388), 2147483584u) >> 2u) * 4 + 0)), _31305, mad(_31363, asfloat(heap_ByteAddressBuffer(_31338).Load<uint>((min(((_31396 < _31347) ? 32u : _31396), 2147483584u) >> 2u) * 4 + 0)), asfloat(heap_ByteAddressBuffer(_31338).Load<uint>((min(((_31404 < _31347) ? 36u : _31404), 2147483584u) >> 2u) * 4 + 0)))), _31349, _31544);
                            float _31550 = _31518.z + mad(mad(asfloat(heap_ByteAddressBuffer(_31338).Load<uint>((min(((_31412 < _31347) ? 40u : _31412), 2147483584u) >> 2u) * 4 + 0)), _31305, mad(_31363, asfloat(heap_ByteAddressBuffer(_31338).Load<uint>((min(((_31420 < _31347) ? 44u : _31420), 2147483584u) >> 2u) * 4 + 0)), asfloat(heap_ByteAddressBuffer(_31338).Load<uint>((min(((_31428 < _31347) ? 48u : _31428), 2147483584u) >> 2u) * 4 + 0)))), _31349, _31546);
                            float _31551 = _31549 * _30883;
                            bool _31552 = _31549 == 0.0f;
                            float _31556 = _31549 * _31549;
                            float _31565 = asfloat((_31277 && (_31279 && (0.0f > _30975))) ? 1086324736u : 1108344832u);
                            float _31566 = _31359 * _31565;
                            float _31571 = mad(_31550, _30888, mad(_31548, _30880, (_31552 || (_30883 == 0.0f)) ? 0.0f : _31551));
                            float _31573 = (-0.0f) - _31571;
                            bool _31576 = sqrt(mad(_31573, _31571, mad(_31550, _31550, mad(_31548, _31548, _31552 ? 0.0f : _31556)))) < (((_31359 == 0.0f) || (_31565 == 0.0f)) ? 0.0f : _31566);
                            uint _31583 = (_31277 && (_31279 && ((0.0f == _31303) && _31576))) ? 0u : uint(_31277 && (_31279 && _31576));
                            bool _31584 = 0u == _31583;
                            bool _31586 = _31277 && (_31279 && _31584);
                            uint _31587 = _31586 ? _30782 : _31253;
                            bool _31589 = !_31584;
                            bool _31590 = _30777 && _31589;
                            bool _31593 = _377 ? (_17492 ? _31590 : (_17569 ? _31590 : _31589)) : _31590;
                            float _31594 = 1.0f + _31303;
                            uint _31596 = _31593 ? asuint(_31594) : _31587;
                            float _31598 = asfloat(_31253);
                            float _31599 = asfloat(_30782) - _31598;
                            uint _31605 = 1077936128u | _31596;
                            uint _31612 = _31593 ? asuint(((_31605 & 2147483647u) == 0u) ? asfloat(_31605) : min(3.0f, asfloat(_31596))) : (_31586 ? 1065353216u : _31254);
                            float _31614 = 1.0f / asfloat(_31612);
                            _31622 = _31593 ? 0u : _31285;
                            _31623 = _31583;
                            _31624 = _31612;
                            _31625 = _31593 ? asuint(mad(asfloat(_31593 ? asuint(_31614) : _31587), asfloat(_31593 ? asuint(_31599) : asuint(_31359)), _31598)) : _31587;
                        }
                        _31630 = uint((0u == _31623) && (4294967295u == _31622));
                        _31631 = _31624;
                        _31632 = _31625;
                    }
                    bool _31635 = 0u != _31630;
                    float _31636 = abs(_30975);
                    float _31637 = 1.0f / _31636;
                    float _31640 = abs(_1139);
                    float _31641 = (-0.0f) - _31640;
                    uint _31745;
                    uint _31746;
                    uint _31747;
                    if (0u != (_31635 ? ((_31635 && (0.0199999995529651641845703125f <= abs(asfloat(_31635 ? asuint(mad(_31641, asfloat(_31635 ? asuint(_31637) : 0u), 1.0f)) : 0u)))) ? _31630 : 0u) : 0u))
                    {
                        float _31655 = 1.0f / abs(asfloat(_30664));
                        float _31656 = asfloat(_30667);
                        float _31657 = 0.25f * _31656;
                        bool _31658 = _31656 == 0.0f;
                        float _31660 = 1.0f / _31640;
                        float _31661 = asfloat(_17455);
                        float _31665 = 1.0f / abs(asfloat(_30655));
                        float _31666 = (-0.0f) - _31636;
                        float _31668 = asfloat(_30665);
                        float _31672 = 1.0f / abs(asfloat(_30659));
                        bool _31675 = 0.02500000037252902984619140625f > abs(mad(_31666, _31655, 1.0f));
                        float _31677 = asfloat(_30666);
                        bool _31682 = 0.02500000037252902984619140625f > abs(mad(_31666, _31660, 1.0f));
                        bool _31685 = 0.02500000037252902984619140625f > abs(mad(_31666, _31665, 1.0f));
                        bool _31689 = 0.02500000037252902984619140625f > abs(mad(_31666, _31672, 1.0f));
                        uint _31691 = _31689 ? 1065353216u : 0u;
                        uint _31741;
                        uint _31742;
                        if (_31675 ? false : (_31682 ? false : (_31685 ? false : (!_31689))))
                        {
                            _31741 = 0u;
                            _31742 = asuint(mad(0.25f, _31677, mad(0.25f, _31668, mad(0.25f, _31661, _31658 ? 0.0f : _31657))));
                        }
                        else
                        {
                            float _31696 = asfloat(_31682 ? 1065353216u : 0u);
                            float _31697 = asfloat(_31675 ? 1065353216u : 0u);
                            float _31698 = _31696 + _31697;
                            float _31699 = asfloat(_31691);
                            float _31700 = asfloat(_31685 ? 1065353216u : 0u);
                            float _31701 = _31699 + _31700;
                            float _31702 = _31698 + _31701;
                            float _31703 = 1.0f / _31702;
                            float _31704 = _31703 * _31697;
                            bool _31705 = _31703 == 0.0f;
                            float _31708 = (_31705 || (_31697 == 0.0f)) ? 0.0f : _31704;
                            float _31709 = _31703 * _31696;
                            float _31712 = (_31705 || (_31696 == 0.0f)) ? 0.0f : _31709;
                            float _31713 = _31703 * _31700;
                            float _31716 = (_31705 || (_31700 == 0.0f)) ? 0.0f : _31713;
                            float _31717 = _31703 * _31699;
                            float _31720 = (_31705 || (_31699 == 0.0f)) ? 0.0f : _31717;
                            float _31721 = _31656 * _31708;
                            bool _31722 = _31708 == 0.0f;
                            float _31725 = asfloat(_30670);
                            float _31726 = _31725 * _31708;
                            _31741 = asuint(mad(asfloat(_30669), _31720, mad(asfloat(_30668), _31716, mad(asfloat(_30643), _31712, ((_31725 == 0.0f) || _31722) ? 0.0f : _31726))));
                            _31742 = asuint(mad(_31677, _31720, mad(_31668, _31716, mad(_31661, _31712, (_31658 || _31722) ? 0.0f : _31721))));
                        }
                        _31745 = uint(asfloat(_31741));
                        _31746 = _31691;
                        _31747 = _31742;
                    }
                    else
                    {
                        _31745 = uint(asfloat(_31631));
                        _31746 = _30633;
                        _31747 = _31632;
                    }
                    uint _31764 = 1u | _409;
                    uint _31776 = _413 + _31764;
                    float4 _31779 = heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((_30678 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_31776, _415), 0u));
                    uint _31797 = asuint(heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((_517 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_31776, _415), 0u)).y);
                    float _31802 = 0.5f + float(_31776);
                    float _31803 = _31779.x + _31802;
                    float _31804 = _30889 - heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((_30642 >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_31776, _415), 0u)).x;
                    float _31806 = _31779.y + _796;
                    float _31808 = _30866 * _31803;
                    float _31812 = 1.0f / _31804;
                    float _31815 = _30874 * _31806;
                    float _31819 = mad(_30850, (_30949 || (_31803 == 0.0f)) ? 0.0f : _31808, -0.5f);
                    uint _31824 = uint(_31819);
                    float _31825 = asfloat((6.103515625e-05f <= asfloat(_31747)) ? _31747 : 0u);
                    float _31827 = ((_30932 == 0.0f) ? 0.0f : _30933) + heap_Texture2DArray_float4(min(asuint(asfloat(table_lists.Load<uint>((_395 >> 2u) * 4 + 0))), 999999u)).Load(int4(uint3(63u & _31764, _407, 0u), 0u)).x;
                    float _31828 = mad(_30858, (_30957 || (_31806 == 0.0f)) ? 0.0f : _31815, -0.5f);
                    float _31829 = _30813 * _31812;
                    float _31832 = (_30939 || (_31812 == 0.0f)) ? 0.0f : _31829;
                    uint _31839 = (_377 ? (_17492 ? false : (_17569 ? false : (_17688 && (1u != _457)))) : false) ? _30637 : _17455;
                    bool _31840 = 1u == _457;
                    float _31842 = _31825 * _31825;
                    float _31845 = frac(_31827);
                    float _31847 = (_31845 >= 1.0f) ? 0.999999940395355224609375f : _31845;
                    float _31850 = (-0.0f) - _31832;
                    float _31851 = ((2u == (7u & _31797)) || ((1u == (3u & _31797)) || (1u == (1u & (_31797 >> 6u))))) ? _31850 : _31832;
                    uint _31852 = uint(_31828);
                    uint _32497;
                    uint _32498;
                    uint _32499;
                    uint _32500;
                    if ((_30927 < _31824) || (_30918 > _31824))
                    {
                        _32497 = _30884;
                        _32498 = _31839;
                        _32499 = 1065353216u;
                        _32500 = 0u;
                    }
                    else
                    {
                        float _31855 = frac(_31819);
                        float _31857 = (_31855 >= 1.0f) ? 0.999999940395355224609375f : _31855;
                        uint _31858 = (_149 << 2u) & 4u;
                        uint _31860 = _150 + 1u;
                        float _31864 = frac(_31828);
                        float _31866 = (_31864 >= 1.0f) ? 0.999999940395355224609375f : _31864;
                        float _31867 = 1.0f - _31857;
                        float _31869 = 1.0f / float(_31860 & 255u);
                        float _31870 = 1.0f - _31866;
                        float _31871 = mad(_31867, _31866, _31870);
                        float _31872 = 4294966784.0f * _31869;
                        float _31875 = mad(_31866, _31857, _31871);
                        uint _31877 = WaveReadLaneFirst(uint((_31869 == 0.0f) ? 0.0f : _31872));
                        uint _31889 = uint((uint64_t(_31824) * uint64_t(_31877 + uint((uint64_t(_31877) * uint64_t((~_150) * _31877)) >> 32ull))) >> 32ull);
                        uint _31891 = _31824 - (_31889 * _31860);
                        uint _31892 = _30899 + _31824;
                        bool _31894 = _31860 <= _31891;
                        uint _31897 = _31894 ? (1u + _31889) : _31889;
                        uint _31906 = _30909 + _31852;
                        bool _31914 = (0.0f < _31875) || (0.0f > _31875);
                        float _31915 = _31870 * _31867;
                        uint _31921 = _31914 ? asuint(((_31870 == 0.0f) || (_31867 == 0.0f)) ? 0.0f : _31915) : asuint(_31867);
                        float _31922 = _31875 * _31847;
                        uint _31929 = _31914 ? 0u : 4294967295u;
                        float _31930 = asfloat(_31914 ? asuint(((_31875 == 0.0f) || (_31847 == 0.0f)) ? 0.0f : _31922) : _31746);
                        bool _31932 = _31930 > asfloat(_31921);
                        bool _31934 = _31914 && _31932;
                        uint _31943 = _31934 ? ((_31914 && (_31932 && (_31930 > _31870))) ? (_31934 ? ((_31914 && (_31932 && (_31930 > _31871))) ? 3u : 2u) : _31929) : 1u) : _31929;
                        uint _31944 = 1u & _31943;
                        uint _31945 = _31943 >> 1u;
                        uint _31946 = _31944 + ((_31858 ^ 7u) & ((_31860 <= (_31894 ? (_31891 - _31860) : _31891)) ? (1u + _31897) : _31897));
                        uint _31947 = _31945 + (7u & _31852);
                        uint _31948 = _31946 >> 3u;
                        bool _31952 = int(7u) < int(_31947);
                        uint _31958 = _31952 ? (_31947 + (_31952 ? ((_31952 ? uint(int(_31947) >> int(31u)) : _31946) >> 29u) : _31946)) : _31946;
                        uint _31960 = _31952 ? (4294967288u & _31958) : _31921;
                        uint _31964 = _31952 ? (_31947 - _31960) : _31947;
                        uint _31984;
                        uint _31985;
                        if (_31952)
                        {
                            _31984 = _31964;
                            _31985 = _31952 ? uint(int(_31958) >> int(3u)) : _31948;
                        }
                        else
                        {
                            bool _31965 = int(0u) > int(_31964);
                            uint _31967 = _31965 ? (1u + _31964) : _31964;
                            uint _31973 = _31965 ? (_31967 + (_31965 ? ((_31965 ? uint(int(_31967) >> int(31u)) : _31958) >> 29u) : _31958)) : _31958;
                            _31984 = _31965 ? (7u + (_31965 ? (_31967 - (_31965 ? (4294967288u & _31973) : _31960)) : _31964)) : _31964;
                            _31985 = _31965 ? (4294967295u + (_31965 ? uint(int(_31973) >> int(3u)) : _31958)) : 0u;
                        }
                        uint _31998 = _31985 + uint(int(_31906 + (uint(int(_31906) >> int(31u)) >> 29u)) >> int(3u));
                        uint _31999 = ((7u < _31946) ? _31948 : 0u) + uint(int(_31892 + (uint(int(_31892) >> int(31u)) >> 29u)) >> int(3u));
                        uint _32003 = asuint(heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_106 + 320u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_31999, _31998), 0u)).x);
                        uint _32121;
                        uint _32122;
                        if (4294967295u != _32003)
                        {
                            float _32017 = 1.0f / 255.0f;
                            float _32018 = float(_32003);
                            float _32019 = _32018 * _32017;
                            uint _35449;
                            uint _35450;
                            if (255u < _32003)
                            {
                                uint _32044 = 4294967040u + _32003;
                                uint _32051 = asuint(asfloat(table_lists.Load<uint>((_117 >> 2u) * 4 + 0)));
                                bool _32053 = (_32051 >> 31u) != 0u;
                                uint _32057 = min((_32053 ? 606783u : _32051), 999999u);
                                uint _32065 = asuint(asfloat(heap_ByteAddressBuffer(_32057).Load<uint>((min(((_32053 ? (_32051 << 4u) : 0u) + 80u), 2147483584u) >> 2u) * 4 + 0)));
                                float _32068 = 1.0f / float(_32065);
                                float _32069 = 4294966784.0f * _32068;
                                uint _32073 = WaveReadLaneFirst(uint((_32068 == 0.0f) ? 0.0f : _32069));
                                uint _32085 = uint((uint64_t(_32044) * uint64_t(_32073 + uint((uint64_t(_32073) * uint64_t((-_32065) * _32073)) >> 32ull))) >> 32ull);
                                uint _32088 = _32044 - (_32085 * _32065);
                                bool _32089 = _32065 <= _32088;
                                uint _32091 = _32089 ? (1u + _32085) : _32085;
                                uint _32095 = (_32065 <= (_32089 ? (_32088 - _32065) : _32088)) ? (1u + _32091) : _32091;
                                uint _32105 = asuint(heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_106 + 224u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2((((_31858 ^ 4u) + 4u) * (_32044 - (_32095 * _32065))) + (7u & _31946), (_32095 << 3u) + _31984), 0u)).x);
                                float _32110 = float((_32105 >> 2u) & 255u);
                                float _32114 = 0.01587301678955554962158203125f * _32110;
                                float _32116 = (_32110 == 0.0f) ? 0.0f : _32114;
                                float _32117 = _32116 * _32116;
                                _35449 = asuint(float((_32105 & 3u) & 255u));
                                _35450 = asuint((_32116 == 0.0f) ? 0.0f : _32117);
                            }
                            else
                            {
                                _35449 = asuint(float(asuint(heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_106 + 352u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).Load(int3(uint2(_31999, _31998), 0u)).x)));
                                _35450 = asuint(((_32018 == 0.0f) || (_32017 == 0.0f)) ? 0.0f : _32019);
                            }
                            _32121 = _35449;
                            _32122 = _35450;
                        }
                        else
                        {
                            _32121 = 0u;
                            _32122 = _31839;
                        }
                        float _32129 = 0.5f + float(int(uint(int(_31819)) + _31944));
                        float _32130 = 0.5f + float(int(uint(int(_31828)) + _31945));
                        float _32131 = _30866 * _32129;
                        float _32134 = (_30949 || (_32129 == 0.0f)) ? 0.0f : _32131;
                        uint _32135 = asuint(_32134);
                        float _32136 = _30874 * _32130;
                        float _32139 = (_30957 || (_32130 == 0.0f)) ? 0.0f : _32136;
                        uint _32140 = asuint(_32139);
                        float _32141 = mad(_32134, 2.0f, -1.0f);
                        bool _32144 = !_31840;
                        uint _32149 = (_377 ? (_17492 ? _32144 : (_17569 ? _32144 : (_17688 ? false : _32144))) : _32144) ? 4294967295u : 0u;
                        bool _32151 = abs(_32141) < 1.0f;
                        bool _32153 = abs(mad(_32139, 2.0f, -1.0f)) < 1.0f;
                        uint _32488;
                        uint _32489;
                        uint _32490;
                        uint _32491;
                        uint _32492;
                        if (_32151 ? (!_32153) : true)
                        {
                            _32488 = _30884;
                            _32489 = _31839;
                            _32490 = _32149;
                            _32491 = 0u;
                            _32492 = 1065353216u;
                        }
                        else
                        {
                            float _32168 = _796 + _796;
                            float _32169 = _31802 + _31802;
                            float _32170 = _30805 + _30805;
                            float _32171 = 1.0f / _30858;
                            float _32173 = (-0.0f) - _32168;
                            float _32174 = mad(_32173, _30874, 1.0f);
                            float _32175 = mad(_32169, _30866, -1.0f);
                            float _32176 = abs(_31851);
                            float _32177 = _32176 * _32170;
                            float _32181 = ((_32176 == 0.0f) || (_32170 == 0.0f)) ? 0.0f : _32177;
                            float _32182 = asfloat(_32121);
                            float _32184 = _32181 * _32171;
                            float _32188 = ((_32181 == 0.0f) || (_32171 == 0.0f)) ? 0.0f : _32184;
                            uint _32191 = WaveGetLaneIndex() & 4294967292u;
                            float _32200 = asfloat(QuadReadLaneAt(_32135, 0u));
                            float _32201 = asfloat(QuadReadLaneAt(_32140, 0u));
                            float _32206 = asfloat(QuadReadLaneAt(_32135, 1u)) - _32200;
                            float _32207 = asfloat(QuadReadLaneAt(_32135, 2u)) - _32200;
                            float _32208 = asfloat(QuadReadLaneAt(_32140, 1u)) - _32201;
                            float _32209 = asfloat(QuadReadLaneAt(_32140, 2u)) - _32201;
                            uint _32220 = asuint(asfloat(table_lists.Load<uint>((_590 >> 2u) * 4 + 0)));
                            uint _32221 = min(_32220, 999999u);
                            uint _32230 = asuint(asfloat(view_shifts.Load<uint>((min((min(_32220, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                            uint _32231 = 16u + _32230;
                            uint _32239 = 20u + _32230;
                            uint _32247 = 24u + _32230;
                            uint _32255 = 28u + _32230;
                            uint _32263 = 32u + _32230;
                            uint _32271 = 36u + _32230;
                            uint _32279 = 40u + _32230;
                            uint _32287 = 44u + _32230;
                            uint _32295 = 48u + _32230;
                            float _32309 = 1.0f - mad(_30874, _32130, _32139);
                            uint _32318 = asuint(asfloat(table_lists.Load<uint>((min((((_110 + 5824u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                            bool _32320 = (_32318 >> 31u) != 0u;
                            uint _32323 = _32320 ? (_32318 << 4u) : 0u;
                            uint _32324 = min((_32320 ? 606783u : _32318), 999999u);
                            uint _32327 = min(_32323, 2147483584u) >> 2u;
                            float3 _32337 = asfloat(uint3(heap_ByteAddressBuffer(_32324).Load<uint>(_32327 * 4 + 0), heap_ByteAddressBuffer(_32324).Load<uint>((_32327 + 1u) * 4 + 0), heap_ByteAddressBuffer(_32324).Load<uint>((_32327 + 2u) * 4 + 0)));
                            uint _32343 = min((_32323 + 16u), 2147483584u) >> 2u;
                            float3 _32353 = asfloat(uint3(heap_ByteAddressBuffer(_32324).Load<uint>(_32343 * 4 + 0), heap_ByteAddressBuffer(_32324).Load<uint>((_32343 + 1u) * 4 + 0), heap_ByteAddressBuffer(_32324).Load<uint>((_32343 + 2u) * 4 + 0)));
                            uint _32359 = min((_32323 + 32u), 2147483584u) >> 2u;
                            float3 _32369 = asfloat(uint3(heap_ByteAddressBuffer(_32324).Load<uint>(_32359 * 4 + 0), heap_ByteAddressBuffer(_32324).Load<uint>((_32359 + 1u) * 4 + 0), heap_ByteAddressBuffer(_32324).Load<uint>((_32359 + 2u) * 4 + 0)));
                            uint _32375 = min((_32323 + 48u), 2147483584u) >> 2u;
                            float3 _32385 = asfloat(uint3(heap_ByteAddressBuffer(_32324).Load<uint>(_32375 * 4 + 0), heap_ByteAddressBuffer(_32324).Load<uint>((_32375 + 1u) * 4 + 0), heap_ByteAddressBuffer(_32324).Load<uint>((_32375 + 2u) * 4 + 0)));
                            float _32392 = mad(_32337.x, _32141, mad(_32337.y, _32309, _32337.z));
                            float _32393 = mad(_32353.x, _32141, mad(_32353.y, _32309, _32353.z));
                            float _32394 = mad(_32369.x, _32141, mad(_32369.y, _32309, _32369.z));
                            float _32395 = abs(heap_Texture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_106 + 256u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u)).SampleGrad(_73, float2(_32134, _32139), float2(_32206, _32208), float2(_32207, _32209)).x);
                            float _32396 = _32392 * _32395;
                            bool _32398 = _32395 == 0.0f;
                            float _32401 = _32393 * _32395;
                            float _32405 = _32394 * _32395;
                            float _32409 = (-0.0f) - (((_32392 == 0.0f) || _32398) ? 0.0f : _32396);
                            float _32411 = (-0.0f) - (((_32393 == 0.0f) || _32398) ? 0.0f : _32401);
                            float _32413 = (-0.0f) - (((_32394 == 0.0f) || _32398) ? 0.0f : _32405);
                            float _32415 = _32385.x + mad(mad(asfloat(heap_ByteAddressBuffer(_32221).Load<uint>((min(((_32231 < _32230) ? 16u : _32231), 2147483584u) >> 2u) * 4 + 0)), _32175, mad(_32174, asfloat(heap_ByteAddressBuffer(_32221).Load<uint>((min(((_32239 < _32230) ? 20u : _32239), 2147483584u) >> 2u) * 4 + 0)), asfloat(heap_ByteAddressBuffer(_32221).Load<uint>((min(((_32247 < _32230) ? 24u : _32247), 2147483584u) >> 2u) * 4 + 0)))), _32176, _32409);
                            float _32416 = _32385.y + mad(mad(asfloat(heap_ByteAddressBuffer(_32221).Load<uint>((min(((_32255 < _32230) ? 28u : _32255), 2147483584u) >> 2u) * 4 + 0)), _32175, mad(_32174, asfloat(heap_ByteAddressBuffer(_32221).Load<uint>((min(((_32263 < _32230) ? 32u : _32263), 2147483584u) >> 2u) * 4 + 0)), asfloat(heap_ByteAddressBuffer(_32221).Load<uint>((min(((_32271 < _32230) ? 36u : _32271), 2147483584u) >> 2u) * 4 + 0)))), _32176, _32411);
                            float _32417 = _32385.z + mad(mad(asfloat(heap_ByteAddressBuffer(_32221).Load<uint>((min(((_32279 < _32230) ? 40u : _32279), 2147483584u) >> 2u) * 4 + 0)), _32175, mad(_32174, asfloat(heap_ByteAddressBuffer(_32221).Load<uint>((min(((_32287 < _32230) ? 44u : _32287), 2147483584u) >> 2u) * 4 + 0)), asfloat(heap_ByteAddressBuffer(_32221).Load<uint>((min(((_32295 < _32230) ? 48u : _32295), 2147483584u) >> 2u) * 4 + 0)))), _32176, _32413);
                            float _32418 = _32416 * _30883;
                            bool _32419 = _32416 == 0.0f;
                            float _32423 = _32416 * _32416;
                            float _32427 = mad(_32417, _30888, mad(_32415, _30880, (_32419 || (_30883 == 0.0f)) ? 0.0f : _32418));
                            float _32430 = (-0.0f) - _32427;
                            float _32436 = asfloat((_32151 && (_32153 && (0.0f > _31851))) ? 1086324736u : 1108344832u);
                            float _32437 = _32188 * _32436;
                            float _32441 = ((_32188 == 0.0f) || (_32436 == 0.0f)) ? 0.0f : _32437;
                            bool _32443 = sqrt(mad(_32430, _32427, mad(_32417, _32417, mad(_32415, _32415, _32419 ? 0.0f : _32423)))) < _32441;
                            uint _32450 = (_32151 && (_32153 && ((0.0f == _32182) && _32443))) ? 0u : uint(_32151 && (_32153 && _32443));
                            bool _32451 = 0u == _32450;
                            bool _32453 = _32151 && (_32153 && _32451);
                            uint _32454 = _32453 ? _31839 : _32122;
                            bool _32456 = !_32451;
                            bool _32457 = _31840 && _32456;
                            bool _32460 = _377 ? (_17492 ? _32457 : (_17569 ? _32457 : _32456)) : _32457;
                            float _32461 = 1.0f + _32182;
                            uint _32463 = _32460 ? asuint(_32461) : _32454;
                            float _32465 = asfloat(_32122);
                            float _32466 = asfloat(_31839) - _32465;
                            uint _32472 = 1077936128u | _32463;
                            uint _32478 = _32460 ? asuint(((_32472 & 2147483647u) == 0u) ? asfloat(_32472) : min(3.0f, asfloat(_32463))) : (_32453 ? 1065353216u : _32121);
                            float _32480 = 1.0f / asfloat(_32478);
                            _32488 = asuint(_32427);
                            _32489 = _32460 ? asuint(mad(asfloat(_32460 ? asuint(_32480) : _32454), asfloat(_32460 ? asuint(_32466) : asuint(_32441)), _32465)) : _32454;
                            _32490 = _32460 ? 0u : _32149;
                            _32491 = _32450;
                            _32492 = _32478;
                        }
                        _32497 = _32488;
                        _32498 = _32489;
                        _32499 = _32492;
                        _32500 = ((0u == _32491) && (4294967295u == _32490)) ? 4294967295u : 0u;
                    }
                    bool _32501 = 4294967295u == _32500;
                    float _32505 = abs(_31851);
                    float _32506 = 1.0f / _32505;
                    uint _32607;
                    uint _32608;
                    if (0u != (_32501 ? ((_32501 && (0.0199999995529651641845703125f <= abs(asfloat(_32501 ? asuint(mad(_31641, asfloat(_32501 ? asuint(_32506) : _32497), 1.0f)) : _32497)))) ? uint(_32501) : 0u) : 0u))
                    {
                        float _32522 = 1.0f / abs(asfloat(_30664));
                        float _32523 = asfloat(_30667);
                        float _32524 = 0.25f * _32523;
                        bool _32525 = _32523 == 0.0f;
                        float _32527 = 1.0f / _31640;
                        float _32528 = asfloat(_17455);
                        float _32532 = 1.0f / abs(asfloat(_30659));
                        float _32533 = (-0.0f) - _32505;
                        float _32535 = asfloat(_30665);
                        float _32539 = 1.0f / abs(asfloat(_30655));
                        bool _32542 = 0.02500000037252902984619140625f > abs(mad(_32533, _32522, 1.0f));
                        float _32543 = asfloat(_30666);
                        bool _32548 = 0.02500000037252902984619140625f > abs(mad(_32533, _32527, 1.0f));
                        bool _32552 = 0.02500000037252902984619140625f > abs(mad(_32533, _32532, 1.0f));
                        bool _32554 = 0.02500000037252902984619140625f > abs(mad(_32533, _32539, 1.0f));
                        uint _35447;
                        uint _35448;
                        if (_32542 ? false : (_32548 ? false : (_32552 ? false : (!_32554))))
                        {
                            _35447 = 0u;
                            _35448 = asuint(mad(0.25f, _32543, mad(0.25f, _32535, mad(0.25f, _32528, _32525 ? 0.0f : _32524))));
                        }
                        else
                        {
                            float _32562 = asfloat(_32548 ? 1065353216u : 0u);
                            float _32563 = asfloat(_32542 ? 1065353216u : 0u);
                            float _32564 = _32562 + _32563;
                            float _32565 = asfloat(_32552 ? 1065353216u : 0u);
                            float _32566 = asfloat(_32554 ? 1065353216u : 0u);
                            float _32567 = _32565 + _32566;
                            float _32568 = _32564 + _32567;
                            float _32569 = 1.0f / _32568;
                            float _32570 = _32569 * _32563;
                            bool _32571 = _32569 == 0.0f;
                            float _32574 = (_32571 || (_32563 == 0.0f)) ? 0.0f : _32570;
                            float _32575 = _32569 * _32562;
                            float _32578 = (_32571 || (_32562 == 0.0f)) ? 0.0f : _32575;
                            float _32579 = _32569 * _32566;
                            float _32582 = (_32571 || (_32566 == 0.0f)) ? 0.0f : _32579;
                            float _32583 = _32569 * _32565;
                            float _32586 = (_32571 || (_32565 == 0.0f)) ? 0.0f : _32583;
                            float _32587 = asfloat(_30670);
                            float _32588 = _32587 * _32574;
                            bool _32590 = _32574 == 0.0f;
                            float _32593 = _32523 * _32574;
                            _35447 = uint(mad(asfloat(_30669), _32586, mad(asfloat(_30668), _32582, mad(asfloat(_30643), _32578, ((_32587 == 0.0f) || _32590) ? 0.0f : _32588))));
                            _35448 = asuint(mad(_32543, _32586, mad(_32535, _32582, mad(_32528, _32578, (_32525 || _32590) ? 0.0f : _32593))));
                        }
                        _32607 = _35447;
                        _32608 = _35448;
                    }
                    else
                    {
                        _32607 = uint(asfloat(_32499));
                        _32608 = _32498;
                    }
                    float _32612 = asfloat((6.103515625e-05f <= asfloat(_32608)) ? _32608 : 0u);
                    float _32614 = _32612 + _31825;
                    _33227 = _32607;
                    _33228 = uint(mad(_31825, 255.0f, 0.5f));
                    _33229 = uint(mad(_32612, 255.0f, 0.5f));
                    _33230 = asuint(mad(_32612, _32612, (_31825 == 0.0f) ? 0.0f : _31842));
                    _33231 = _31745;
                    _33232 = asuint(_32614);
                }
                uint _33258;
                if (countbits(WaveActiveBallot(!(WaveReadLaneAt(_33228, firstbitlow(WaveActiveBallot(true).x)) == _33228)).x) != 0u)
                {
                    _33258 = 0u;
                }
                else
                {
                    _33258 = ((_33229 == _33228) && (((countbits(WaveActiveBallot(!(WaveReadLaneAt(_33229, firstbitlow(WaveActiveBallot(true).x)) == _33229)).x) != 0u) ? 0u : 1u) != 0u)) ? 4294967295u : 0u;
                }
                uint _33284;
                if (countbits(WaveActiveBallot(!(WaveReadLaneAt(_33231, firstbitlow(WaveActiveBallot(true).x)) == _33231)).x) != 0u)
                {
                    _33284 = 0u;
                }
                else
                {
                    _33284 = ((_33227 == _33231) && (((countbits(WaveActiveBallot(!(WaveReadLaneAt(_33227, firstbitlow(WaveActiveBallot(true).x)) == _33227)).x) != 0u) ? 0u : 1u) != 0u)) ? 4294967295u : 0u;
                }
                uint _33291 = WaveActiveMin((_33231 < _33227) ? _33231 : _33227);
                float _33293 = WaveActiveSum(asfloat(_33232));
                float _33295 = WaveActiveSum(asfloat(_33230));
                float _33296 = 1.0f / _17568;
                float _33297 = asfloat(_30634);
                float _33301 = asfloat(_30635);
                float _33302 = _33301 * _33296;
                float _33311 = WaveActiveMin(asfloat((((-1000.0f) < _33297) || ((-1000.0f) > _33297)) ? asuint(((_33301 == 0.0f) || (_33296 == 0.0f)) ? 0.0f : _33302) : 1176256512u));
                bool _33317 = 4294967295u == _33258;
                uint _33318 = ((10000.0f < _33311) || (10000.0f > _33311)) ? asuint(_33311) : 0u;
                float _33319 = asfloat(_33318);
                uint4 _33325 = WaveActiveBallot(_33317 ? false : (4.0f < float(uint(_33319))));
                bool _33330 = uint(countbits(_33325.x) != 0u) != 0u;
                float _33343 = 1.0f / float((_33291 > 1u) ? _33291 : 1u);
                float _33344 = asfloat(_17624 ? asuint((((1077936128u | _33318) & 2147483647u) == 0u) ? asfloat(1077936128u & _33318) : max(3.0f, _33319)) : _33318);
                float _33345 = _33343 * _33344;
                uint _33351 = _33317 ? 0u : asuint(((_33343 == 0.0f) || (_33344 == 0.0f)) ? 0.0f : _33345);
                float _33352 = asfloat(_33351);
                float _33353 = min(_33352, 0.0f);
                uint _33362 = uint(((_33351 & 2147483647u) > 2139095040u) ? min(_33353, 64.0f) : max(_33353, min(max(_33352, 0.0f), 64.0f)));
                heap_RWTexture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_106 + 512u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u))[uint2(_360, _361)] = asfloat(_33362).xxxx;
                uint tile_entry = 0u;
                if (0u == ((_104 << 2u) + _101))
                {
                    uint _33379 = min((((_106 + 384u) >> 5u) << 2u), 2147483584u);
                    float _33380 = 0.015625f * _33293;
                    float _33383 = (_33293 == 0.0f) ? 0.0f : _33380;
                    bool _33384 = 4294967295u == _33284;
                    float _33385 = _33383 * _33383;
                    float _33388 = (-0.0f) - ((_33383 == 0.0f) ? 0.0f : _33385);
                    uint _33403;
                    if (_33384)
                    {
                        _33403 = asuint(heap_RWBuffer_float4(min(asuint(asfloat(table_lists.Load<uint>((_33379 >> 2u) * 4 + 0))), 999999u))[min(3u, 134217727u)].xxxx.x);
                    }
                    else
                    {
                        _33403 = 0u;
                    }
                    uint _33411;
                    uint _33412;
                    uint _33413;
                    uint _33414;
                    if (_33330)
                    {
                        _33411 = _33362 << 24u;
                        _33412 = (_272 << 16u) | _266;
                        _33413 = (_361 << 14u) & 16760832u;
                        _33414 = _360 & 16383u;
                    }
                    else
                    {
                        _33411 = 0u;
                        _33412 = 0u;
                        _33413 = 0u;
                        _33414 = 0u;
                    }
                    bool _33416 = mad(0.015625f, _33295, _33388) > asfloat(_33403);
                    uint _33417 = WaveReadLaneFirst(_33414);
                    uint _33418 = WaveReadLaneFirst(_33413);
                    bool _33419 = !_33416;
                    uint _33607;
                    if (_33384 ? (_33317 || _33419) : _33419)
                    {
                        _33607 = 4294967295u;
                    }
                    else
                    {
                        bool _33430 = _33384 ? (_33317 ? false : _33416) : _33416;
                        uint4 _33431 = WaveActiveBallot(_33430);
                        uint _33432 = _33431.x;
                        bool _33435 = !(firstbitlow(_33432) == countbits((WaveGetLaneIndex() >= 32u) ? 4294967295u : ((1u << (WaveGetLaneIndex() & 31u)) - 1u)));
                        uint _33459;
                        if (_33384 ? (_33317 || _33435) : _33435)
                        {
                            _33459 = 0u;
                        }
                        else
                        {
                            uint _35442;
                            if (_33384 && _33317)
                            {
                                _35442 = 0u;
                            }
                            else
                            {
                                uint _33444 = asuint(asfloat(table_lists.Load<uint>((_33379 >> 2u) * 4 + 0)));
                                uint _33458;
                                heap_RWByteAddressBuffer(min(_33444, 999999u)).InterlockedAdd((min(asuint(asfloat(view_shifts.Load<uint>((min((min(_33444, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 2147483584u) >> 2u) * 4 + 0, countbits(_33432), _33458);
                                _35442 = _33458;
                            }
                            _33459 = _35442;
                        }
                        uint4 _33460 = _33431; // larp#3958: reuse pre-branch ballot
                        uint _33461 = _33460.x;
                        uint _33463 = WaveReadLaneAt(_33459, firstbitlow(_33461));
                        uint _33472 = _33463 + countbits(_33461 & ((WaveGetLaneIndex() >= 32u) ? 4294967295u : ((1u << (WaveGetLaneIndex() & 31u)) - 1u)));
                        bool _33473 = _963 > _33472;
                        bool _33474 = !_33473;
                        uint _35440;
                        if (_33384 ? (_33317 || _33474) : _33474)
                        {
                            _35440 = 4294967295u;
                        }
                        else
                        {
                            bool _33477 = _33384 && _33317;
                            if (!_33477)
                            {
                                uint _33482 = asuint(asfloat(table_lists.Load<uint>((_33379 >> 2u) * 4 + 0)));
                                uint _33490 = asuint(asfloat(view_shifts.Load<uint>((min((min(_33482, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                uint _33491 = 4u + _33490;
                                uint _33499;
                                heap_RWByteAddressBuffer(min(_33482, 999999u)).InterlockedMax((min(((_33491 < _33490) ? 4u : _33491), 2147483584u) >> 2u) * 4 + 0, _33472, _33499);
                            }
                            bool _33501 = _33384 ? (!_33317) : true;
                            if (!(((1u & (_366 >> 4u)) == 1u) ? (_17688 ? (_33330 ? false : _33501) : _33501) : _33501))
                            {
                                bool _33512 = _33416 && _33473;
                                bool _33514 = _33384 ? (_33317 ? false : _33512) : _33512;
                                uint4 _33515 = WaveActiveBallot(_33514);
                                uint _33516 = _33515.x;
                                bool _33519 = !(firstbitlow(_33516) == countbits((WaveGetLaneIndex() >= 32u) ? 4294967295u : ((1u << (WaveGetLaneIndex() & 31u)) - 1u)));
                                uint _33545;
                                if (_33384 ? (_33317 || _33519) : _33519)
                                {
                                    _33545 = 0u;
                                }
                                else
                                {
                                    uint _35441;
                                    if (_33477)
                                    {
                                        _35441 = 0u;
                                    }
                                    else
                                    {
                                        uint _33527 = asuint(asfloat(table_lists.Load<uint>((_33379 >> 2u) * 4 + 0)));
                                        uint _33535 = asuint(asfloat(view_shifts.Load<uint>((min((min(_33527, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                        uint _33536 = 16u + _33535;
                                        uint _33544;
                                        heap_RWByteAddressBuffer(min(_33527, 999999u)).InterlockedAdd((min(((_33536 < _33535) ? 16u : _33536), 2147483584u) >> 2u) * 4 + 0, countbits(_33516), _33544);
                                        _35441 = _33544;
                                    }
                                    _33545 = _35441;
                                }
                                uint4 _33546 = _33515; // larp#3958: reuse pre-branch ballot
                                if (!_33477)
                                {
                                    uint _33565 = asuint(asfloat(table_lists.Load<uint>((min((((_106 + 448u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                    uint _33566 = min(_33565, 999999u);
                                    uint _33575 = asuint(asfloat(view_shifts.Load<uint>((min((min(_33565, 2097151u) << 2u), 2147483584u) >> 2u) * 4 + 0)));
                                    uint _33584 = min(asuint(asfloat(table_lists.Load<uint>((_185 >> 2u) * 4 + 0))), 999999u);
                                    uint _33587 = (WaveReadLaneFirst(_33545) + countbits(_33546.x & ((WaveGetLaneIndex() >= 32u) ? 4294967295u : ((1u << (WaveGetLaneIndex() & 31u)) - 1u)))) * 12u;
                                    uint _33588 = _33587 + _33575;
                                    uint _33592 = min(((_33588 < _33575) ? _33587 : _33588), 2147483584u) >> 2u;
                                    heap_RWByteAddressBuffer(_33566).Store<uint>(_33592 * 4 + 0, (_33418 | _33417) | _33411);
                                    heap_RWByteAddressBuffer(_33566).Store<uint>((_33592 + 1u) * 4 + 0, _33412);
                                    heap_RWByteAddressBuffer(_33566).Store<uint>((_33592 + 2u) * 4 + 0, 0u);
                                    heap_RWTexture2D_float4(_33584)[uint2(_360, _361)] = asfloat(WaveReadLaneFirst(asuint(heap_RWTexture2D_float4(_33584)[uint2(_360, _361)].xxxx.x)) | 1u).x;
                                }
                            }
                            _35440 = _33472;
                        }
                        _33607 = _35440;
                    }
                    bool _33646 = 4294967295u != _33607;
                    uint _33647 = 256u + _33607;
                    uint _33649 = _33646 ? _33647 : _33228;
                    tile_entry = _33649;
                    heap_RWTexture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_106 + 640u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u))[uint2(_360, _361)] = asfloat(_33649).xxxx;
                    heap_RWTexture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_106 + 544u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u))[uint2(_360, _361)] = asfloat(_33646 ? _33647 : _33231).xxxx;
                    heap_RWTexture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((min((((_106 + 480u) >> 5u) << 2u), 2147483584u) >> 2u) * 4 + 0))), 999999u))[uint2(_360, _361)] = asfloat(_330).xxxx;
                }
                uint atlas_entry = shadow_rays_tile_entry(tile_entry, 0u);
                float _33660 = float(_33228);
                uint _33665 = min((((_106 + 576u) >> 5u) << 2u), 2147483584u);
                float _33668 = 0.0039215688593685626983642578125f * _33660;
                uint _33675 = min((((_106 + 608u) >> 5u) << 2u), 2147483584u);
                float _33676 = 0.5f + float(_33231);
                uint _33678 = uint(_33676);
                uint _33683 = 4294967040u + atlas_entry;
                bool _33689 = (255u < atlas_entry) ? (!(_963 > _33683)) : true;
                if (!_33689)
                {
                    uint _33694 = asuint(asfloat(table_lists.Load<uint>((_117 >> 2u) * 4 + 0)));
                    bool _33696 = (_33694 >> 31u) != 0u;
                    uint _33700 = min((_33696 ? 606783u : _33694), 999999u);
                    uint _33708 = asuint(asfloat(heap_ByteAddressBuffer(_33700).Load<uint>((min(((_33696 ? (_33694 << 4u) : 0u) + 80u), 2147483584u) >> 2u) * 4 + 0)));
                    float _33715 = 1.0f / float(_33708);
                    float _33716 = 4294966784.0f * _33715;
                    uint _33720 = WaveReadLaneFirst(uint((_33715 == 0.0f) ? 0.0f : _33716));
                    uint _33732 = uint((uint64_t(_33683) * uint64_t(_33720 + uint((uint64_t(_33720) * uint64_t((-_33708) * _33720)) >> 32ull))) >> 32ull);
                    uint _33735 = _33683 - (_33732 * _33708);
                    bool _33736 = _33708 <= _33735;
                    uint _33738 = WaveReadLaneFirst(_33736 ? (1u + _33732) : _33732);
                    uint _33744 = (_33708 <= WaveReadLaneFirst(_33736 ? (_33735 - _33708) : _33735)) ? (_33738 + 1u) : _33738;
                    uint _33747 = (_33744 << 3u) + _230;
                    uint _33750 = (((4u & (~(_149 << 2u))) + 4u) * (_33683 - (_33744 * _33708))) + _409;
                    float _33751 = asfloat((uint(mad(63.0f, sqrt((_33660 == 0.0f) ? 0.0f : _33668), 0.5f)) << 2u) | ((3u < _33678) ? 3u : _33678));
                    heap_RWTexture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((_33665 >> 2u) * 4 + 0))), 999999u))[uint2(_33750, _33747)] = _33751.xxxx;
                    heap_RWTexture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((_33675 >> 2u) * 4 + 0))), 999999u))[uint2(_33750, _33747)] = _33751.xxxx;
                }
                float _33772 = float(_33229);
                float _33774 = 0.0039215688593685626983642578125f * _33772;
                float _33777 = 0.5f + float(_33227);
                uint _33779 = uint(_33777);
                if (!_33689)
                {
                    uint _33791 = asuint(asfloat(table_lists.Load<uint>((_117 >> 2u) * 4 + 0)));
                    bool _33793 = (_33791 >> 31u) != 0u;
                    uint _33797 = min((_33793 ? 606783u : _33791), 999999u);
                    uint _33805 = asuint(asfloat(heap_ByteAddressBuffer(_33797).Load<uint>((min(((_33793 ? (_33791 << 4u) : 0u) + 80u), 2147483584u) >> 2u) * 4 + 0)));
                    float _33812 = 1.0f / float(_33805);
                    float _33813 = 4294966784.0f * _33812;
                    uint _33817 = WaveReadLaneFirst(uint((_33812 == 0.0f) ? 0.0f : _33813));
                    uint _33829 = uint((uint64_t(_33683) * uint64_t(_33817 + uint((uint64_t(_33817) * uint64_t((-_33805) * _33817)) >> 32ull))) >> 32ull);
                    uint _33832 = _33683 - (_33829 * _33805);
                    bool _33833 = _33805 <= _33832;
                    uint _33835 = WaveReadLaneFirst(_33833 ? (1u + _33829) : _33829);
                    uint _33841 = (_33805 <= WaveReadLaneFirst(_33833 ? (_33832 - _33805) : _33832)) ? (_33835 + 1u) : _33835;
                    uint _33844 = (_33841 << 3u) + _230;
                    uint _33847 = (((4u & (~(_149 << 2u))) + 4u) * (_33683 - (_33841 * _33805))) + (1u | _409);
                    float _33848 = asfloat((uint(mad(63.0f, sqrt((_33772 == 0.0f) ? 0.0f : _33774), 0.5f)) << 2u) | ((3u < _33779) ? 3u : _33779));
                    heap_RWTexture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((_33665 >> 2u) * 4 + 0))), 999999u))[uint2(_33847, _33844)] = _33848.xxxx;
                    heap_RWTexture2D_float4(min(asuint(asfloat(table_lists.Load<uint>((_33675 >> 2u) * 4 + 0))), 999999u))[uint2(_33847, _33844)] = _33848.xxxx;
                }
            }
            _35267 = _36554;
        }
        else
        {
            _35267 = _36543;
        }
        if (_35267)
        {
            return;
        }
    }
}

[WaveSize(32)]
[numthreads(32, 1, 1)]
void main(SPIRV_Cross_Input stage_input)
{
    gl_WorkGroupID = stage_input.gl_WorkGroupID;
    gl_LocalInvocationIndex = stage_input.gl_LocalInvocationIndex;
    comp_main();
}
