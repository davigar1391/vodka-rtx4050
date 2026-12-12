// b1eb5db361c10621, compute (64 x 1 x 1). Offsets are the console program's.
//
// What it does, as its reads and writes show it. A group is one console wave of 64 lanes. It takes s7 + (v0 >> 3),
// v0 below 8: one record a group, of a buffer of 12-byte records (table 1 +0x100, buffer_load_dwordx2 idxen at
// 0x7c): word 0 a coarse cell (bits 0-13 x, 14-23 y) at which single-channel textures of table 1 (+0x20, +0x40,
// +0x60, +0xa0, +0xc0, +0xe0) are read, word 1 a tile in units of 8 pixels. Each lane is a pixel: x = (word1 << 3
// & 0x7fff8) | (v0 & 7), y = (word1 >> 16 << 3) + v1 (0x12c-0x1d8): the group is one 8 x 8 tile, lane l at column
// l % 8, row l / 8. The output, the RWTexture2D of table 1 +0x120, and the texture of table 1 +0x80 are atlases of
// such tiles: a lane's place is x = w ((c - 256) % n) + (v0 & 7) (0x678, 0x2428), y = 8 ((c - 256) / n) + v1, c
// the cell's value at +0xc0, n the dword at +0x50 and w 8, or 4 where bit 0 of the dword at +0x88 is set (table 0
// +0x1640's constants). A lane whose cell value at +0xa0 converts to 0 (0x600) stores at once (0x690): 6 bits
// round(63 sqrt(v)) and above them 2 bits min(round(k), 3), of its own value v and class k (from the cell's
// textures, or from the atlas at +0x80 where c is above 255: 6 bits value, 2 bits class). Every other lane reads
// its pixel's normal (table 0 +0x1240, 12:12 octahedral in three unorm8 channels) and depth (table 0 +0xdc0), and
// takes eight taps at offsets rotated by an angle from a 3 x 3 pattern of nibbles (0x18476352) at its pixel plus
// the dwords at +0x5fc of table 0 +0x300's constants. A tap reads the cell textures at its cell, and the atlas at
// +0x80 where that cell's c is above 255; it counts where the relative difference of its depth to the pixel's
// (with the dwords at +8 of table 1 +0's constants) is below a bound made from the normal. The lane stores the
// weighted means of value and class the same way (0x2464). The lanes whose cell value at +0xa0 is above 10 and
// whose class is 0 (0x21ec, 0x221c, 0x2240) store instead the square root of the sum of their value and the values
// of eight lanes of the wave at dx, dy = +-2 (below, "The eight reads"). The constants' names are not read; the
// arithmetic and the addresses are the console's.
//
// Made from the translation, decompiled, its bindings restored as shaders/replace/README.md states them: heap views
// through ResourceDescriptorHeap typed as the translation's handles (Texture2D<float4>, RWTexture2D<float4>,
// ByteAddressBuffer, the tile records' RWByteAddressBuffer), with its clamps (min 999999; a constant view per
// README "Descriptors"); t252 table_lists, t253 view_shifts; user data b0 space0, 8 dwords (dword 4 table 0, the
// console's s4; dword 5 table 1, s5; dword 7 Other(260)); [WaveSize(32)] and numthreads 64, the translation's. The
// names are the decompiler's SSA numbers. The translation is a register-level one: every thread runs every region,
// its values kept by selects where its lane is not in the console's EXEC.
//
// The eight reads (v_readfirstlane / v_cmpx_eq / v_readlane v5 / s_andn2_wrexec loops, each under the EXEC of
// 0x2240): each gives a lane of that EXEC the v5 of lane 8 clamp(v1 + dy, 0, 7) + clamp(v0 + dx, 0, 7) (v_med3_i32
// .., 0, 7), the lane where the group's thread (v0 + dx, v1 + dy) runs:
//   0x2270-0x2288: dx, dy (-2, 0)
//   0x22b0-0x22c8: dx, dy (+2, 0)
//   0x22f8-0x2310: dx, dy (0, +2)
//   0x2338-0x2350: dx, dy (0, -2)
//   0x2368-0x2380: dx, dy (-2, -2)
//   0x2398-0x23b0: dx, dy (+2, +2)
//   0x23c8-0x23e0: dx, dy (-2, +2)
//   0x23f8-0x2410: dx, dy (+2, -2)
// added in that order to the lane's own v5 (0x2294, 0x22d4, 0x231c, 0x2358, 0x2388, 0x23b8, 0x23e8, 0x2418). A
// readlane reads the register whatever the lane's EXEC: of a lane outside the eight reads' EXEC its v5 as it
// stands, the result at 0x2208 for a lane of the taps, and for a lane that stored at once the value of 0x640-0x644
// (the two halves the ds_write at 0x688 stores). v5 is written in no lane from 0x2208 to the last read (first
// written again at 0x2418), so every read sees the same values: here each thread writes its v5 (the translation's
// value of it, the same in every case above) into xch[lane], one barrier over the group, and the threads of the
// EXEC read their eight dwords. No barrier follows the reads: xch is not written again. The loops' indices are
// below 64 by the clamps; a thread outside the EXEC reads nothing. The translation's loops (a guard of 4096 passes
// each, six barriers a pass inside a loop whose back edge is taken per thread) are taken out with them.
//
// Lanes. The console lane is the thread's SV_GroupIndex (the group is one console wave of 64; v0 = lane % 8, v1 =
// (lane / 8) % 8, the translation's numbering of the console's ids). One barrier, the one above; nothing in the
// file depends on which threads form a host wave.
//
// Wave devices taken out, each with its reason:
// - the translation's count of host waves at the start (a group-shared add and a barrier): the group is one
//   console wave, whose lane is the thread's index;
// - the first-lane read at 0x128 (s89): of v_cvt_u32 (0x4f7ffffe rcp(cvt s)) of a scalar (s_buffer_load at +0x50
//   of table 0 +0x1640's constants), at the program's start with every lane in EXEC: each thread's own value;
// - the first-lane reads of the taps (v_readfirstlane_b32 s2, v32 at 0x874, 0xbd8, 0xf3c, 0x12a0, 0x1608, 0x1974,
//   0x1cdc), each with the translation's exchange of the two host waves (four barriers): v32 is v_rcp_f32 of s2,
//   an s_cselect of 15.0 or 255.0 on bit 0 of the dword at +0x88 of the same constants, written under the EXEC the
//   read runs under; each thread's own value, which the file reads only under the tap's flag (the lane in that
//   EXEC);
// - the barriers before the console's two group-shared writes (ds_write_b32 at 0x688 and 0x2234): each lane writes
//   dword 8 v0 + v1, its own, and no instruction of the program reads group memory.
//
// Slots, bounds and dead writes:
// - each entry of a table's list (t252, at ((ud + K) >> 5) << 2) is read once, at the start (tl_<table>_<K>), with
//   no bound: the offset is below 2^29. The console loads each descriptor once into scalar registers (s_load at
//   the program's start, and table 0 +0x1240 once); the list does not change within a dispatch (larp-gpu
//   draw.rs, table_lists);
// - each shift of a slot (t253) keeps min(e, 2097151) (a root view of the layer's); the min(.., 2147483584) after
//   it goes: min(e, 2097151) << 2 is at most 8388604;
// - a handle's min(entry, 999999) stays;
// - the console's two group-shared writes (0x688, 0x2234) and their dwords go: the listing has no ds_read, no LDS
//   atomic and no other LDS access, and group memory does not outlive the group.
//
// Float forms: the translation's (v_mul_legacy_f32 as (a == 0 || b == 0) ? 0 : a * b, v_min/v_max with the select
// that orders -0 below +0, the clamp modifier as clamp, v_fma as mad; every float value precise), but two kinds,
// each equal for every operand:
// - a value times itself (x == 0 ? 0 : x * x, 16 of them) is x * x: +-0 gives +0 either way, an infinity +inf, a
//   NaN NaN;
// - max(x, x) under its select (0x43c v_max_f32 v18, -v17, -v17 clamp) is x: the select gives x for +-0, the max x
//   for any other x, a NaN included.
//
// Not established (the translation's, kept as it is):
// - every other bound of the translation's: the byte offsets' min(.., 2147483584) and wrap tests through the heap
//   views (the tile record's offset grows with the group; a constant view's e << 4), not bounded by the listing;
// - every other legacy multiply and min/max select (no operand shown finite and not NaN, or the sign of a zero
//   shown unread), precise;
// - the float mode of the adds of the eight reads: a lane that stored at once gives its neighbours a register that
//   is no float of the program's (0x640-0x644), which the host adds with its own denormal handling;
// - the 4 x F32 type of each typed view and the raw view of the tile records are the translation's.

#include "view_heap_layout.hlsli"

static uint _167;

ByteAddressBuffer table_lists : register(t252, space1);
ByteAddressBuffer view_shifts : register(t253, space1);
cbuffer UserData : register(b0, space0) { uint4 ud[2]; };

ByteAddressBuffer heap_ByteAddressBuffer(uint i) { ByteAddressBuffer r = ResourceDescriptorHeap[i]; return r; }
RWByteAddressBuffer heap_RWByteAddressBuffer(uint i) { RWByteAddressBuffer r = ResourceDescriptorHeap[i]; return r; }
Texture2D<float4> heap_Texture2D_float4(uint i) { Texture2D<float4> r = ResourceDescriptorHeap[i]; return r; }
RWTexture2D<float4> heap_RWTexture2D_float4(uint i) { RWTexture2D<float4> r = ResourceDescriptorHeap[i]; return r; }

static uint3 gl_WorkGroupID;
static uint gl_LocalInvocationIndex;
struct SPIRV_Cross_Input
{
    uint3 gl_WorkGroupID : SV_GroupID;
    uint gl_LocalInvocationIndex : SV_GroupIndex;
};

groupshared uint xch[64];
groupshared float xdep[64]; // larp: each lane's linear depth (_923) beside its value, for the wide path's depth test (as the PS5 build's filter keeps them)

void comp_main()
{
    uint4 _55 = ud[1u];
    // The console lane: the group is one console wave of 64 (numthreads 64), its lanes the threads in
    // order; v0 = lane % 8, v1 = (lane / 8) % 8, as the translation numbers them.
    uint _76 = gl_LocalInvocationIndex;
    uint _73 = _76 % 8u;
    uint _78 = (_76 / 8u) % 8u;
    uint _79 = _55.y;
    // Each entry of table 1's list read once (the list does not change within a dispatch: larp-gpu
    // draw.rs, table_lists): tl_<table>_<byte offset of the descriptor>.
    uint tl_1_0 = table_lists.Load((_79 >> 5u) << 2u);
    uint tl_1_32 = table_lists.Load(((_79 + 32u) >> 5u) << 2u);
    uint tl_1_64 = table_lists.Load(((_79 + 64u) >> 5u) << 2u);
    uint tl_1_96 = table_lists.Load(((_79 + 96u) >> 5u) << 2u);
    uint tl_1_128 = table_lists.Load(((_79 + 128u) >> 5u) << 2u);
    uint tl_1_160 = table_lists.Load(((_79 + 160u) >> 5u) << 2u);
    uint tl_1_192 = table_lists.Load(((_79 + 192u) >> 5u) << 2u);
    uint tl_1_224 = table_lists.Load(((_79 + 224u) >> 5u) << 2u);
    uint tl_1_256 = table_lists.Load(((_79 + 256u) >> 5u) << 2u);
    uint tl_1_288 = table_lists.Load(((_79 + 288u) >> 5u) << 2u);
    uint tl_1_320 = table_lists.Load(((_79 + 320u) >> 5u) << 2u);
    uint _82 = ((gl_WorkGroupID.x + _55.w) + (_73 >> 3u)) * 12u;
    uint _97 = tl_1_256;
    uint _112 = ((_97 >> 31u) != 0u) ? (_97 << 4u) : view_shifts.Load(min(_97, 2097151u) << 2u);
    uint _113 = _82 + _112;
    uint _116 = min(_97, NULL_SLOT);
    uint _121 = min(((_113 < _112) ? _82 : _113), 2147483584u) >> 2u;
    uint _123 = heap_RWByteAddressBuffer(_116).Load<uint>(_121 * 4 + 0);
    uint _126 = heap_RWByteAddressBuffer(_116).Load<uint>((_121 + 1u) * 4 + 0);
    float2 _130 = asfloat(uint2(_123, _126));
    uint _132 = asuint(_130.x);
    uint _134 = asuint(_130.y);
    uint _135 = _55.x;
    // Each entry of table 0's list read once (the list does not change within a dispatch: larp-gpu
    // draw.rs, table_lists): tl_<table>_<byte offset of the descriptor>.
    uint tl_0_768 = table_lists.Load(((_135 + 768u) >> 5u) << 2u);
    uint tl_0_3520 = table_lists.Load(((_135 + 3520u) >> 5u) << 2u);
    uint tl_0_4672 = table_lists.Load(((_135 + 4672u) >> 5u) << 2u);
    uint tl_0_5696 = table_lists.Load(((_135 + 5696u) >> 5u) << 2u);
    uint _145 = tl_0_5696;
    bool _147 = (_145 >> 31u) != 0u;
    uint _151 = _147 ? (_145 << 4u) : 0u;
    uint _152 = min((_147 ? HEAP_VIEW_SLOT : _145), NULL_SLOT);
    uint _162 = asuint(asfloat(heap_ByteAddressBuffer(_152).Load<uint>((min((_151 + 80u), 2147483584u) >> 2u) * 4 + 0)));
    uint _175 = asuint(asfloat(uint3(_167, _167, heap_ByteAddressBuffer(_152).Load<uint>(((min((_151 + 128u), 2147483584u) >> 2u) + 2u) * 4 + 0))).z);
    uint _177 = _132 & 16383u;
    uint _181 = (_132 >> 14u) & 1023u;
    uint _201 = asuint(heap_Texture2D_float4(min(tl_1_192, NULL_SLOT)).Load(int3(uint2(_177, _181), 0u)).x);
    uint _235 = asuint(heap_Texture2D_float4(min(tl_1_96, NULL_SLOT)).Load(int3(uint2(_177, _181), 0u)).x);
    precise float _270 = 1.0f / float(_162);
    precise float _272 = 4294966784.0f * _270;
    uint _278 = uint((_270 == 0.0f) ? 0.0f : _272);
    uint _279 = 7u & _73;
    uint _293 = (4u & (~(_175 << 2u))) + 4u;
    uint _294 = 4294967040u + _201;
    bool _297 = 256u > _235;
    uint64_t _299 = uint64_t(_278 + uint((uint64_t(_278) * uint64_t((-_162) * _278)) >> 32ull));
    uint _302 = uint((uint64_t(_294) * _299) >> 32ull);
    uint _306 = _294 - (_302 * _162);
    bool _307 = _162 <= _306;
    uint _309 = _307 ? (1u + _302) : _302;
    uint _313 = (_162 <= (_307 ? (_306 - _162) : _306)) ? (1u + _309) : _309;
    bool _319 = 1u == (1u & (asuint(heap_Texture2D_float4(min(tl_1_64, NULL_SLOT)).Load(int3(uint2(_177, _181), 0u)).x) >> 2u));
    uint _323 = ((_134 << 3u) & 524280u) | _279;
    uint _326 = (((_134 >> 16u) & 65535u) << 3u) + _78;
    uint _327 = _313 << 3u;
    uint _328 = _293 * (_294 - (_313 * _162));
    bool _329 = 4294967295u != _201;
    uint _335 = _76 & 63u;
    precise float _363 = 1.0f / asfloat(((1u & _175) == 1u) ? 1097859072u : 1132396544u);
    uint _364 = asuint(_363);
    float _366 = asfloat(_329 ? asuint(float(_201)) : _313);
    float _367 = asfloat(_329 ? _364 : 0u);
    precise float _368 = _366 * _367;
    uint _418;
    uint _419;
    uint _420;
    if (_329 ? (!(255u < _201)) : true)
    {
        _418 = _329 ? asuint(((_366 == 0.0f) || (_367 == 0.0f)) ? 0.0f : _368) : 0u;
        _419 = _201;
        _420 = _329 ? asuint(float(_329 ? asuint(heap_Texture2D_float4(min(tl_1_32, NULL_SLOT)).Load(int3(uint2(_177, _181), 0u)).x) : 0u)) : 0u;
    }
    else
    {
        uint _400 = asuint(heap_Texture2D_float4(min(tl_1_128, NULL_SLOT)).Load(int3(uint2(_328 + _279, _327 + _78), 0u)).x);
        float _405 = float((63u & _400) & 255u);
        precise float _409 = 0.01587301678955554962158203125f * _405;
        float _412 = (_405 == 0.0f) ? 0.0f : _409;
        precise float _414 = _412 * _412;
        _418 = asuint(_414);
        _419 = asuint(_412);
        _420 = asuint(float(((_400 >> 6u) & 3u) & 255u));
    }
    bool _421 = _297 && _319;
    uint _423 = asuint(float(_235));
    float _426 = asfloat(_421 ? _423 : _419);
    float _427 = asfloat(_421 ? _364 : _418);
    precise float _428 = _426 * _427;
    uint _434 = _421 ? asuint(((_426 == 0.0f) || (_427 == 0.0f)) ? 0.0f : _428) : _418;
    uint _444 = tl_0_768;
    bool _446 = (_444 >> 31u) != 0u;
    uint _449 = min((_446 ? HEAP_VIEW_SLOT : _444), NULL_SLOT);
    uint _459 = _446 ? (_444 << 4u) : view_shifts.Load(min(_444, 2097151u) << 2u);
    uint _460 = 1532u + _459;
    uint _470 = 1536u + _459;
    uint _482 = _421 ? asuint(float(asuint(heap_Texture2D_float4(min(tl_1_224, NULL_SLOT)).Load(int3(uint2(_177, _181), 0u)).x))) : _420;
    float _483 = asfloat(_482);
    uint _484 = uint(_483);
    float _486 = float(asuint(asfloat(heap_ByteAddressBuffer(_449).Load<uint>((min(((_460 < _459) ? 1532u : _460), 2147483584u) >> 2u) * 4 + 0))) + _323);
    precise float _487 = 0.3333333432674407958984375f * _486;
    float _490 = (_486 == 0.0f) ? 0.0f : _487;
    float _491 = frac(_490);
    float _493 = (_491 >= 1.0f) ? 0.999999940395355224609375f : _491;
    precise float _495 = (-0.0f) - _490;
    precise float _498 = (-0.0f) - _493;
    float _499 = (_490 >= _495) ? _493 : _498;
    precise float _501 = 3.0f * _499;
    float _505 = float(asuint(asfloat(heap_ByteAddressBuffer(_449).Load<uint>((min(((_470 < _459) ? 1536u : _470), 2147483584u) >> 2u) * 4 + 0))) + _326);
    precise float _506 = 0.3333333432674407958984375f * _505;
    float _508 = (_505 == 0.0f) ? 0.0f : _506;
    float _509 = frac(_508);
    float _511 = (_509 >= 1.0f) ? 0.999999940395355224609375f : _509;
    precise float _512 = (-0.0f) - _508;
    precise float _514 = (-0.0f) - _511;
    uint _518 = uint(int(mad(9.0f, (_508 >= _512) ? _511 : _514, (_499 == 0.0f) ? 0.0f : _501)));
    bool _519 = 0u != _518;
    float _537 = asfloat(_519 ? asuint(float((_519 ? ((407331666u >> ((_519 ? (28u & (_519 ? ((_518 << 2u) + 28u) : 1063675494u)) : 1063675494u) & 31u)) & 15u) : 1063675494u) & 255u)) : 1063675494u);
    precise float _538 = 0.100000001490116119384765625f * _537;
    float _544 = float(int(asuint(heap_Texture2D_float4(min(tl_1_160, NULL_SLOT)).Load(int3(uint2(_177, _181), 0u)).x)));
    uint _545 = asuint(_544);
    float _548 = mad(asfloat(_519 ? asuint((_537 == 0.0f) ? 0.0f : _538) : 1063675494u), 1.111111164093017578125f, 0.0555555559694766998291015625f);
    float4 _564 = heap_Texture2D_float4(min(tl_0_4672, NULL_SLOT)).Load(int3(uint2(_323, _326), 0u));
    float _566 = _564.y;
    float _567 = _564.z;
    float _568 = _564.w;
    uint _578 = tl_1_320;
    bool _580 = (_578 >> 31u) != 0u;
    uint _583 = _580 ? (_578 << 4u) : 0u;
    uint _584 = min((_580 ? HEAP_VIEW_SLOT : _578), NULL_SLOT);
    uint _588 = min((_583 + 128u), 2147483584u) >> 2u;
    float3 _598 = asfloat(uint3(heap_ByteAddressBuffer(_584).Load<uint>(_588 * 4 + 0), heap_ByteAddressBuffer(_584).Load<uint>((_588 + 1u) * 4 + 0), heap_ByteAddressBuffer(_584).Load<uint>((_588 + 2u) * 4 + 0)));
    float _600 = _598.y;
    uint _605 = min((_583 + 144u), 2147483584u) >> 2u;
    float3 _615 = asfloat(uint3(heap_ByteAddressBuffer(_584).Load<uint>(_605 * 4 + 0), heap_ByteAddressBuffer(_584).Load<uint>((_605 + 1u) * 4 + 0), heap_ByteAddressBuffer(_584).Load<uint>((_605 + 2u) * 4 + 0)));
    float _617 = _615.y;
    precise float _619 = 255.0f * _566;
    precise float _623 = 255.0f * _567;
    precise float _626 = 255.0f * _568;
    uint _633 = (uint((_567 == 0.0f) ? 0.0f : _623) << 8u) | uint((_566 == 0.0f) ? 0.0f : _619);
    float _642 = mad(0.0004884005174972116947174072265625f, float(4095u & _633), -1.0f);
    float _645 = mad(0.0004884005174972116947174072265625f, float((((uint((_568 == 0.0f) ? 0.0f : _626) << 16u) | _633) >> 12u) & 4095u), -1.0f);
    precise float _647 = 1.0f - abs(_642);
    precise float _650 = _647 - abs(_645);
    precise float _651 = (-0.0f) - _650;
    float _658 = clamp(_651, 0.0f, 1.0f);
    precise float _659 = (-0.0f) - _658;
    precise float _662 = ((0.0f <= _645) ? _659 : _658) + _645;
    bool _664 = 0u == _484;
    precise float _665 = _662 * _662;
    bool _666 = _662 == 0.0f;
    precise float _668 = ((0.0f <= _642) ? _659 : _658) + _642;
    precise float _669 = 0.636619746685028076171875f * _544;
    float _672 = (_544 == 0.0f) ? 0.0f : _669;
    float _675 = rsqrt(mad(_650, _650, mad(_668, _668, _665)));
    precise float _676 = _662 * _675;
    bool _677 = _675 == 0.0f;
    float _679 = (_666 || _677) ? 0.0f : _676;
    precise float _680 = _668 * _675;
    float _683 = ((_668 == 0.0f) || _677) ? 0.0f : _680;
    precise float _684 = _675 * _650;
    float _687 = (_677 || (_650 == 0.0f)) ? 0.0f : _684;
    precise float _688 = _600 * _679;
    bool _690 = _679 == 0.0f;
    precise float _693 = _617 * _679;
    float _701 = abs(mad(_598.z, _687, mad(_598.x, _683, ((_600 == 0.0f) || _690) ? 0.0f : _688)));
    precise float _702 = 1.0f - _701;
    float _703 = abs(mad(_615.z, _687, mad(_615.x, _683, ((_617 == 0.0f) || _690) ? 0.0f : _693)));
    precise float _704 = 1.0f - _703;
    precise float _705 = _701 * _701;
    bool _706 = _701 == 0.0f;
    float _707 = _705;
    precise float _711 = _703 * _703;
    bool _712 = _703 == 0.0f;
    float _713 = _711;
    float _715 = sqrt(_702);
    precise float _716 = 0.0187292993068695068359375f * _701;
    precise float _721 = 0.0187292993068695068359375f * _703;
    float _724 = sqrt(_704);
    precise float _725 = (-0.0f) - (_706 ? 0.0f : _716);
    float _726 = mad(_725, _707, mad(0.074261002242565155029296875f, _707, mad(-0.212114393711090087890625f, _701, 1.570728778839111328125f)));
    precise float _727 = (-0.0f) - (_712 ? 0.0f : _721);
    float _728 = mad(_727, _713, mad(0.074261002242565155029296875f, _713, mad(-0.212114393711090087890625f, _703, 1.570728778839111328125f)));
    precise float _729 = _672 * _715;
    bool _730 = _672 == 0.0f;
    float _733 = (_730 || (_715 == 0.0f)) ? 0.0f : _729;
    precise float _734 = 0.15915493667125701904296875f * _548;
    precise float _738 = _672 * _724;
    float _741 = (_730 || (_724 == 0.0f)) ? 0.0f : _738;
    precise float _742 = _733 * _726;
    precise float _747 = (-0.0f) - _733;
    precise float _750 = _741 * _728;
    precise float _755 = (-0.0f) - _741;
    float _757 = mad(0.25f, mad(_726, _747, _544), ((_733 == 0.0f) || (_726 == 0.0f)) ? 0.0f : _742);
    uint _759 = asuint(_757);
    precise float _760 = (-0.0f) - trunc((_548 == 0.0f) ? 0.0f : _734);
    float _761 = mad(_548, 0.15915493667125701904296875f, _760);
    float _762 = mad(0.25f, mad(_728, _755, _544), ((_741 == 0.0f) || (_728 == 0.0f)) ? 0.0f : _750);
    uint _763 = asuint(_762);
    precise float _765 = _761 - round(_761);
    float _767 = (_761 == 0.0f) ? _761 : _765;
    precise float _768 = _767 * 6.283185482025146484375f;
    float _771 = abs(_767);
    float _773 = (_771 == 0.25f) ? 0.0f : cos(_768);
    uint _774 = asuint(_773);
    float _781 = (((_759 | _763) & 2147483647u) == 0u) ? asfloat(_759 & _763) : max(_757, _762);
    float _786 = (_771 == 0.5f) ? 0.0f : sin(_768);
    uint _787 = asuint(_786);
    float _788 = float(_484);
    uint _789 = asuint(_788);
    bool _790 = 3.0f < _781;
    bool _792 = _664 ? false : (!_790);
    precise float _794 = _757 * _757;
    bool _795 = _757 == 0.0f;
    uint _797 = asuint(_794);
    precise float _799 = _762 * _762;
    bool _800 = _762 == 0.0f;
    uint _802 = asuint(_799);
    float _805 = asfloat(_792 ? _797 : _484);
    precise float _806 = (-1.082021236419677734375f) * _805;
    float _812 = asfloat(_792 ? _802 : 1065353216u);
    precise float _813 = (-1.082021236419677734375f) * _812;
    precise float _827 = 1.0f - asfloat(_792 ? asuint(exp2(asfloat(_792 ? asuint((_805 == 0.0f) ? 0.0f : _806) : _484))) : _484);
    uint _829 = _792 ? asuint(_827) : _484;
    precise float _831 = 1.0f - asfloat(_792 ? asuint(exp2(asfloat(_792 ? asuint((_812 == 0.0f) ? 0.0f : _813) : 1065353216u))) : 1065353216u);
    uint _833 = _792 ? asuint(_831) : 1065353216u;
    float _848 = asfloat(_792 ? asuint(((_833 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_833))) : 1065353216u);
    float _849 = asfloat(_792 ? asuint(((_829 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_829))) : _484);
    precise float _850 = _848 * _849;
    uint _856 = _792 ? asuint(((_848 == 0.0f) || (_849 == 0.0f)) ? 0.0f : _850) : 1065353216u;
    float4 _870 = heap_Texture2D_float4(min(tl_0_3520, NULL_SLOT)).Load(int3(uint2(_323, _326), 0u));
    float _872 = _870.x;
    uint _873 = asuint(_872);
    uint _881 = tl_1_0;
    bool _883 = (_881 >> 31u) != 0u;
    uint _886 = min((_883 ? HEAP_VIEW_SLOT : _881), NULL_SLOT);
    uint _896 = _883 ? (_881 << 4u) : view_shifts.Load(min(_881, 2097151u) << 2u);
    uint _897 = 8u + _896;
    uint _905 = 12u + _896;
    uint _913 = uint(_544);
    precise float _914 = asfloat(heap_ByteAddressBuffer(_886).Load<uint>((min(((_905 < _896) ? 12u : _905), 2147483584u) >> 2u) * 4 + 0)) + 1.0f;
    precise float _915 = _914 - _872;
    precise float _916 = 1.0f / _915;
    float _917 = abs(asfloat(heap_ByteAddressBuffer(_886).Load<uint>((min(((_897 < _896) ? 8u : _897), 2147483584u) >> 2u) * 4 + 0)));
    float _918 = abs(_916);
    precise float _919 = _917 * _918;
    bool _920 = _917 == 0.0f;
    float _923 = (_920 || (_918 == 0.0f)) ? 0.0f : _919;
    uint _924 = asuint(_923);
    bool _925 = 0u == _913;
    bool _927 = _297 && (_319 && _925);
    uint _928 = _927 ? _423 : _323;
    float _930 = asfloat(_928);
    float _931 = asfloat(_927 ? _364 : _434);
    precise float _932 = _930 * _931;
    uint _938 = _927 ? asuint(((_930 == 0.0f) || (_931 == 0.0f)) ? 0.0f : _932) : _434;
    precise float _943 = 0.5f + _483;
    uint _951 = _938 & 2147483647u;
    uint _952 = _951 - 939524096u;
    uint _959 = ((_952 + 4095u) + ((_952 >> 13u) & 1u)) >> 13u;
    uint _966 = _951 >> 23u;
    uint _968 = 126u - _966;
    uint _971 = (_968 > 31u) ? 31u : _968;
    uint _977 = (_966 == 0u) ? 0u : ((_951 & 8388607u) | 8388608u);
    uint _978 = _977 >> _971;
    uint _979 = _971 - 1u;
    uint _1008 = _924 & 2147483647u;
    uint _1009 = _1008 - 939524096u;
    uint _1014 = ((_1009 + 4095u) + ((_1009 >> 13u) & 1u)) >> 13u;
    uint _1019 = _1008 >> 23u;
    uint _1020 = 126u - _1019;
    uint _1022 = (_1020 > 31u) ? 31u : _1020;
    uint _1026 = (_1019 == 0u) ? 0u : ((_1008 & 8388607u) | 8388608u);
    uint _1027 = _1026 >> _1022;
    uint _1028 = _1022 - 1u;
    uint _1050 = ((((_1008 > 2139095040u) ? (((_1008 >> 13u) & 1023u) | 32256u) : ((_1008 < 947912704u) ? (_1027 + (((_1026 >> _1028) & 1u) & (uint((_1026 & ((1u << _1028) - 1u)) != 0u) | (_1027 & 1u)))) : ((_1008 == 2139095040u) ? 31744u : ((_1014 >= 31744u) ? 31744u : _1014)))) | ((_924 >> 16u) & 32768u)) & 65535u) << 16u;
    uint _1052 = _925 ? (((_925 ? ((_938 & 4294901760u) | ((((_951 > 2139095040u) ? (((_951 >> 13u) & 1023u) | 32256u) : ((_951 < 947912704u) ? (_978 + (((_977 >> _979) & 1u) & (uint((_977 & ((1u << _979) - 1u)) != 0u) | (_978 & 1u)))) : ((_951 == 2139095040u) ? 31744u : ((_959 >= 31744u) ? 31744u : _959)))) | ((_938 >> 16u) & 32768u)) & 65535u)) : _938) & 65535u) | _1050) : _938;
    uint _1055 = _925 ? uint(asfloat(_925 ? asuint(_943) : _177)) : _177;
    uint _1068 = ((_925 ? ((3u < _1055) ? 3u : _1055) : _177) << 6u) | (_925 ? uint(asfloat(_925 ? asuint(mad(63.0f, asfloat(_925 ? asuint(sqrt(asfloat(_938))) : _928), 0.5f)) : _928)) : _928);
    _1068 = ((1u & _175) == 1u) ? (17u * uint(mad(15.0f, saturate(asfloat(_938)), 0.5f))) : ((uint(mad(63.0f, saturate(asfloat(_938)), 0.5f)) << 2u) | ((3u < _1055) ? 3u : _1055)); // larp (PS5-faithful): round(63 v) << 2 | class (see the trace passes' _lqf): plain visibility to the light draws within 3/255, and the class kept for the next frame's history; round(15 v) in both nibbles with 4-wide tiles
    uint _1069 = _925 ? _1068 : _73;
    uint _1072 = _925 ? ((_78 + (_925 ? (_73 << 3u) : _482)) << 2u) : _928;
    uint _1074 = _925 ? (_327 + _78) : _482;
    uint _1076 = _925 ? (_328 + _279) : _177;
    uint _1077 = _925 ? _1068 : _327;
    uint _1078 = _925 ? _1068 : _279;
    uint _1079 = _925 ? _1068 : _78;
    if (_925)
    {
        heap_RWTexture2D_float4(min(tl_1_288, NULL_SLOT))[uint2(_1076, _1074)] = float4(asfloat(_1069), asfloat(_1079), asfloat(_1078), asfloat(_1077));
    }
    bool _1102 = !_925;
    float _1103 = asfloat(_856);
    float _1104 = asfloat(_1052);
    precise float _1105 = _1103 * _1104;
    bool _1106 = _1103 == 0.0f;
    uint _1111 = _1102 ? asuint((_1106 || (_1104 == 0.0f)) ? 0.0f : _1105) : _913;
    float _1112 = asfloat(_1074);
    precise float _1113 = _1103 * _1112;
    uint _1118 = _1102 ? asuint((_1106 || (_1112 == 0.0f)) ? 0.0f : _1113) : _235;
    precise float _1119 = 0.000624999986030161380767822265625f * _781;
    bool _1126 = _664 ? _1102 : (_790 && _1102);
    precise float _1127 = 0.313111007213592529296875f * _773;
    bool _1129 = _773 == 0.0f;
    precise float _1133 = 0.10134445130825042724609375f * _773;
    precise float _1143 = (-0.0f) - asfloat(_1126 ? asuint(_1129 ? 0.0f : _1133) : 0u);
    float _1147 = asfloat(_1126 ? asuint(mad(0.10134445130825042724609375f, _786, asfloat(_1126 ? asuint(_1129 ? 0.0f : _1127) : _873))) : _873);
    precise float _1148 = _757 * _1147;
    float _1154 = asfloat(_1126 ? asuint(mad(0.313111007213592529296875f, _786, _1143)) : 0u);
    precise float _1155 = _762 * _1154;
    uint _1161 = _1126 ? 1061509495u : _873;
    uint _1168 = _1126 ? uint(int(asfloat(_1126 ? asuint((_800 || (_1154 == 0.0f)) ? 0.0f : _1155) : 0u))) : 0u;
    uint _1169 = _1126 ? 1051230278u : 0u;
    bool _1172 = _664 ? false : (_790 ? false : _1102);
    uint _1175 = _1172 ? 4294967294u : (_1126 ? uint(int(asfloat(_1126 ? asuint((_795 || (_1147 == 0.0f)) ? 0.0f : _1148) : 0u))) : 0u);
    float _1177 = asfloat(_1172 ? _797 : _1161);
    precise float _1178 = (-1.082021236419677734375f) * _1177;
    float _1183 = asfloat(_1172 ? _802 : _1169);
    precise float _1184 = (-1.082021236419677734375f) * _1183;
    precise float _1198 = 0.0497870743274688720703125f - asfloat(_1172 ? asuint(exp2(asfloat(_1172 ? asuint((_1177 == 0.0f) ? 0.0f : _1178) : _1161))) : _1161);
    uint _1201 = _1172 ? asuint(_1198) : _1161;
    precise float _1203 = 1.0f - asfloat(_1172 ? asuint(exp2(asfloat(_1172 ? asuint((_1183 == 0.0f) ? 0.0f : _1184) : _1169))) : _1169);
    uint _1205 = _1172 ? asuint(_1203) : _1169;
    uint _1220 = _1172 ? 1065353216u : _1169;
    float _1221 = asfloat(_1172 ? asuint(((_1205 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_1205))) : _1168);
    float _1222 = asfloat(_1172 ? asuint(((_1201 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_1201))) : _1161);
    precise float _1223 = _1221 * _1222;
    uint _1229 = _1172 ? asuint(((_1221 == 0.0f) || (_1222 == 0.0f)) ? 0.0f : _1223) : _1161;
    uint _1230 = _1172 ? 0u : _1168;
    uint _1232 = _1102 ? (_1175 + _1078) : 0u;
    uint _1234 = _1102 ? (_1230 + _1079) : 0u;
    bool _1235 = int(7u) < int(_1232);
    bool _1236 = _925 ? false : _1235;
    uint _1243 = _1236 ? (_1232 + (_1236 ? ((_1236 ? uint(int(_1232) >> int(31u)) : 0u) >> 29u) : 0u)) : 0u;
    uint _1246 = _1236 ? (4294967288u & _1243) : 0u;
    uint _1250 = _1236 ? (_1232 - _1246) : _1232;
    uint _1253 = (_925 ? false : (!_1235)) ? 0u : (_1236 ? uint(int(_1243) >> int(3u)) : 0u);
    bool _1256 = _925 ? false : (_1235 ? false : (int(0u) > int(_1250)));
    uint _1258 = _1256 ? (1u + _1250) : _1250;
    uint _1264 = _1256 ? (_1258 + (_1256 ? ((_1256 ? uint(int(_1258) >> int(31u)) : _1253) >> 29u) : _1253)) : _1253;
    uint _1266 = _1256 ? (4294967288u & _1264) : _1246;
    uint _1272 = _1256 ? (4294967295u + (_1256 ? uint(int(_1264) >> int(3u)) : _1253)) : _1253;
    uint _1274 = _1256 ? (7u + (_1256 ? (_1258 - _1266) : _1250)) : _1250;
    bool _1275 = int(7u) < int(_1234);
    bool _1276 = _925 ? false : _1275;
    uint _1282 = _1276 ? (_1234 + (_1276 ? ((_1276 ? uint(int(_1234) >> int(31u)) : _1266) >> 29u) : _1266)) : _1266;
    uint _1284 = _1276 ? (4294967288u & _1282) : 0u;
    uint _1288 = _1276 ? (_1234 - _1284) : _1234;
    uint _1291 = (_925 ? false : (!_1275)) ? 0u : (_1276 ? uint(int(_1282) >> int(3u)) : _1266);
    bool _1294 = _925 ? false : (_1275 ? false : (int(0u) > int(_1288)));
    uint _1296 = _1294 ? (1u + _1288) : _1288;
    uint _1302 = _1294 ? (_1296 + (_1294 ? ((_1294 ? uint(int(_1296) >> int(31u)) : _1291) >> 29u) : _1291)) : _1291;
    uint _1304 = _1294 ? (4294967288u & _1302) : _1284;
    uint _1310 = _1294 ? (4294967295u + (_1294 ? uint(int(_1302) >> int(3u)) : _1291)) : _1291;
    uint _1312 = _1294 ? (7u + (_1294 ? (_1296 - _1304) : _1288)) : _1288;
    uint _1314 = _1102 ? (_1272 + _1076) : _1272;
    uint _1316 = _1102 ? (_1310 + _181) : _1310;
    uint _1317 = _1102 ? 0u : _1304;
    uint _1318 = _1102 ? _1052 : 0u;
    uint _1331 = _1102 ? asuint(heap_Texture2D_float4(min(tl_1_192, NULL_SLOT)).Load(int3(uint2(_1314, _1316), 0u)).x) : 0u;
    bool _1332 = 4294967295u != _1331;
    bool _1333 = _925 ? false : _1332;
    uint _1347 = _1333 ? _364 : _1318;
    float _1381 = asfloat(_1347);
    float _1382 = asfloat(_1333 ? asuint(float(_1331)) : _1318);
    precise float _1383 = _1381 * _1382;
    bool _1393 = 255u < _1331;
    uint _1454;
    uint _1455;
    uint _1456;
    uint _1457;
    uint _1458;
    if (_925 || (_1332 ? (!_1393) : true))
    {
        _1454 = _1274;
        _1455 = _1312;
        _1456 = _1333 ? asuint(float(_1333 ? asuint(heap_Texture2D_float4(min(tl_1_32, NULL_SLOT)).Load(int3(uint2(_1314, _1316), 0u)).x) : _1317)) : _1317;
        _1457 = _1333 ? asuint(((_1381 == 0.0f) || (_1382 == 0.0f)) ? 0.0f : _1383) : _1318;
        _1458 = _1331;
    }
    else
    {
        uint _1397 = 4294967040u + _1331;
        uint _1401 = uint((uint64_t(_1397) * _299) >> 32ull);
        uint _1404 = _1397 - (_1401 * _162);
        bool _1407 = _1332 && (_1393 && (_162 <= _1404));
        uint _1408 = _1407 ? (1u + _1401) : _1401;
        uint _1415 = (_1332 && (_1393 && (_162 <= (_1407 ? (_1404 - _162) : _1404)))) ? (1u + _1408) : _1408;
        uint _1416 = _1415 * _162;
        uint _1437 = asuint(heap_Texture2D_float4(min(tl_1_128, NULL_SLOT)).Load(int3(uint2((_293 * (_1397 - _1416)) + _1274, (_1415 << 3u) + _1312), 0u)).x);
        uint _1440 = (_1437 >> 6u) & 3u;
        float _1442 = float((63u & _1437) & 255u);
        precise float _1446 = 0.01587301678955554962158203125f * _1442;
        float _1448 = (_1442 == 0.0f) ? 0.0f : _1446;
        precise float _1450 = _1448 * _1448;
        _1454 = _1440;
        _1455 = asuint(_1448);
        _1456 = asuint(float(_1440 & 255u));
        _1457 = asuint(_1450);
        _1458 = _1416;
    }
    uint _1462 = _1102 ? (_1230 + _326) : _1230;
    float _1463 = asfloat(_1220);
    float _1464 = asfloat(_1102 ? asuint((_781 == 0.0f) ? 0.0f : _1119) : asuint(_781));
    precise float _1465 = _1463 * _1464;
    bool _1467 = _1464 == 0.0f;
    uint _1471 = _1102 ? asuint(((_1463 == 0.0f) || _1467) ? 0.0f : _1465) : _1220;
    precise float _1486 = _914 - asfloat(_1102 ? asuint(heap_Texture2D_float4(min(tl_0_3520, NULL_SLOT)).Load(int3(uint2(_1102 ? (_1175 + _1072) : _1175, _1462), 0u)).x) : _1175);
    precise float _1490 = 1.0f / asfloat(_1102 ? asuint(_1486) : _1175);
    float _1494 = abs(asfloat(_1102 ? asuint(_1490) : _1175));
    precise float _1495 = _917 * _1494;
    precise float _1502 = 1.0f / asfloat(_1102 ? asuint((_920 || (_1494 == 0.0f)) ? 0.0f : _1495) : _1175);
    precise float _1505 = (-0.0f) - _923;
    uint _1509 = _1102 ? asuint(mad(_1505, asfloat(_1102 ? asuint(_1502) : _1175), 1.0f)) : _1175;
    bool _1513 = abs(asfloat(_1509)) < asfloat(_1471);
    bool _1514 = _925 ? false : _1513;
    uint _1540 = _1514 ? asuint(heap_Texture2D_float4(min(tl_1_96, NULL_SLOT)).Load(int3(uint2(_1314, _1316), 0u)).x) : _1509;
    uint _1553 = _1514 ? asuint(heap_Texture2D_float4(min(tl_1_224, NULL_SLOT)).Load(int3(uint2(_1314, _1316), 0u)).x) : _1462;
    bool _1554 = (1u < _484) || _792;
    uint _1556 = _1514 ? (_1554 ? _1229 : 1065353216u) : _1229;
    float _1557 = asfloat(_1556);
    precise float _1558 = _1557 + _1103;
    uint _1560 = _1514 ? asuint(_1558) : _856;
    uint _1565 = _1514 ? asuint(float(_1540)) : _1454;
    float _1573 = asfloat(_1565);
    precise float _1574 = 0.0039215688593685626983642578125f * _1573;
    bool _1582 = _925 ? false : (_1513 && ((256u > _1540) && (1u == (_1514 ? (1u & (_1514 ? ((_1514 ? asuint(heap_Texture2D_float4(min(tl_1_64, NULL_SLOT)).Load(int3(uint2(_1314, _1316), 0u)).x) : _1471) >> 2u) : _1471)) : _1471))));
    uint _1584 = _1514 ? (_1582 ? (_1514 ? asuint(float(_1553)) : _1509) : _1456) : _1509;
    uint _1586 = _1514 ? (_1582 ? (_1514 ? asuint((_1573 == 0.0f) ? 0.0f : _1574) : _1471) : _1457) : _1471;
    float _1587 = asfloat(_1584);
    uint _1591 = _1514 ? asuint(mad(_1587, _1557, asfloat(_1118))) : _1118;
    uint _1596 = _1514 ? asuint(mad(asfloat(_1586), _1557, asfloat(_1111))) : _1111;
    uint _1598 = _1584 | _789;
    uint _1604 = _1514 ? asuint(((_1598 & 2147483647u) == 0u) ? asfloat(_1598) : min(_1587, _788)) : _789;
    precise float _1605 = 0.049870558083057403564453125f * _786;
    bool _1607 = _786 == 0.0f;
    precise float _1611 = (-0.60394322872161865234375f) * _786;
    precise float _1617 = (-0.0f) - asfloat(_1126 ? asuint(_1607 ? 0.0f : _1605) : _1556);
    float _1625 = asfloat(_1126 ? asuint(mad(-0.60394322872161865234375f, _773, _1617)) : _1556);
    precise float _1626 = _757 * _1625;
    float _1632 = asfloat(_1126 ? asuint(mad(0.049870558083057403564453125f, _773, asfloat(_1126 ? asuint(_1607 ? 0.0f : _1611) : _1586))) : _1586);
    precise float _1633 = _762 * _1632;
    uint _1639 = _1126 ? 1056763324u : _1556;
    uint _1646 = _1126 ? uint(int(asfloat(_1126 ? asuint((_800 || (_1632 == 0.0f)) ? 0.0f : _1633) : _1586))) : _1553;
    uint _1647 = _1126 ? 1058742972u : _1586;
    uint _1651 = _1172 ? 2u : (_1126 ? uint(int(asfloat(_1126 ? asuint((_795 || (_1625 == 0.0f)) ? 0.0f : _1626) : _1584))) : _1584);
    float _1652 = asfloat(_1172 ? _797 : _1639);
    precise float _1653 = (-1.082021236419677734375f) * _1652;
    float _1658 = asfloat(_1172 ? _802 : _1647);
    precise float _1659 = (-1.082021236419677734375f) * _1658;
    precise float _1673 = 0.0497870743274688720703125f - asfloat(_1172 ? asuint(exp2(asfloat(_1172 ? asuint((_1652 == 0.0f) ? 0.0f : _1653) : _1639))) : _1639);
    uint _1675 = _1172 ? asuint(_1673) : _1639;
    precise float _1677 = 1.0f - asfloat(_1172 ? asuint(exp2(asfloat(_1172 ? asuint((_1658 == 0.0f) ? 0.0f : _1659) : _1647))) : _1647);
    uint _1679 = _1172 ? asuint(_1677) : _1647;
    uint _1694 = _1172 ? 1065353216u : _1647;
    float _1695 = asfloat(_1172 ? asuint(((_1679 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_1679))) : _1646);
    float _1696 = asfloat(_1172 ? asuint(((_1675 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_1675))) : _1639);
    precise float _1697 = _1695 * _1696;
    uint _1703 = _1172 ? asuint(((_1695 == 0.0f) || (_1696 == 0.0f)) ? 0.0f : _1697) : _1639;
    uint _1704 = _1172 ? 0u : _1646;
    uint _1706 = _1102 ? (_1651 + _1078) : _1565;
    uint _1708 = _1102 ? (_1704 + _1079) : _1455;
    bool _1709 = int(7u) < int(_1706);
    bool _1710 = _925 ? false : _1709;
    uint _1716 = _1710 ? (_1706 + (_1710 ? ((_1710 ? uint(int(_1706) >> int(31u)) : _1314) >> 29u) : _1314)) : _1314;
    uint _1718 = _1710 ? (4294967288u & _1716) : _1316;
    uint _1722 = _1710 ? (_1706 - _1718) : _1706;
    uint _1725 = (_925 ? false : (!_1709)) ? 0u : (_1710 ? uint(int(_1716) >> int(3u)) : _1314);
    bool _1728 = _925 ? false : (_1709 ? false : (int(0u) > int(_1722)));
    uint _1730 = _1728 ? (1u + _1722) : _1722;
    uint _1736 = _1728 ? (_1730 + (_1728 ? ((_1728 ? uint(int(_1730) >> int(31u)) : _1725) >> 29u) : _1725)) : _1725;
    uint _1738 = _1728 ? (4294967288u & _1736) : _1718;
    uint _1744 = _1728 ? (4294967295u + (_1728 ? uint(int(_1736) >> int(3u)) : _1725)) : _1725;
    uint _1746 = _1728 ? (7u + (_1728 ? (_1730 - _1738) : _1722)) : _1722;
    bool _1747 = int(7u) < int(_1708);
    bool _1748 = _925 ? false : _1747;
    uint _1754 = _1748 ? (_1708 + (_1748 ? ((_1748 ? uint(int(_1708) >> int(31u)) : _1738) >> 29u) : _1738)) : _1738;
    uint _1756 = _1748 ? (4294967288u & _1754) : _1456;
    uint _1760 = _1748 ? (_1708 - _1756) : _1708;
    uint _1763 = (_925 ? false : (!_1747)) ? 0u : (_1748 ? uint(int(_1754) >> int(3u)) : _1738);
    bool _1766 = _925 ? false : (_1747 ? false : (int(0u) > int(_1760)));
    uint _1768 = _1766 ? (1u + _1760) : _1760;
    uint _1774 = _1766 ? (_1768 + (_1766 ? ((_1766 ? uint(int(_1768) >> int(31u)) : _1763) >> 29u) : _1763)) : _1763;
    uint _1776 = _1766 ? (4294967288u & _1774) : _1756;
    uint _1782 = _1766 ? (4294967295u + (_1766 ? uint(int(_1774) >> int(3u)) : _1763)) : _1763;
    uint _1784 = _1766 ? (7u + (_1766 ? (_1768 - _1776) : _1760)) : _1760;
    uint _1786 = _1102 ? (_1744 + _1076) : _1744;
    uint _1788 = _1102 ? (_1782 + _181) : _1782;
    uint _1789 = _1102 ? 0u : _1776;
    uint _1790 = _1102 ? _1052 : _1457;
    uint _1803 = _1102 ? asuint(heap_Texture2D_float4(min(tl_1_192, NULL_SLOT)).Load(int3(uint2(_1786, _1788), 0u)).x) : _1458;
    bool _1804 = 4294967295u != _1803;
    bool _1805 = _925 ? false : _1804;
    uint _1819 = _1805 ? _364 : _1790;
    float _1847 = asfloat(_1819);
    float _1848 = asfloat(_1805 ? asuint(float(_1803)) : _1790);
    precise float _1849 = _1847 * _1848;
    bool _1859 = 255u < _1803;
    uint _1920;
    uint _1921;
    uint _1922;
    uint _1923;
    uint _1924;
    if (_925 || (_1804 ? (!_1859) : true))
    {
        _1920 = _1746;
        _1921 = _1784;
        _1922 = _1805 ? asuint(float(_1805 ? asuint(heap_Texture2D_float4(min(tl_1_32, NULL_SLOT)).Load(int3(uint2(_1786, _1788), 0u)).x) : _1789)) : _1789;
        _1923 = _1805 ? asuint(((_1847 == 0.0f) || (_1848 == 0.0f)) ? 0.0f : _1849) : _1790;
        _1924 = _1803;
    }
    else
    {
        uint _1863 = 4294967040u + _1803;
        uint _1867 = uint((uint64_t(_1863) * _299) >> 32ull);
        uint _1870 = _1863 - (_1867 * _162);
        bool _1873 = _1804 && (_1859 && (_162 <= _1870));
        uint _1874 = _1873 ? (1u + _1867) : _1867;
        uint _1881 = (_1804 && (_1859 && (_162 <= (_1873 ? (_1870 - _162) : _1870)))) ? (1u + _1874) : _1874;
        uint _1882 = _1881 * _162;
        uint _1903 = asuint(heap_Texture2D_float4(min(tl_1_128, NULL_SLOT)).Load(int3(uint2((_293 * (_1863 - _1882)) + _1746, (_1881 << 3u) + _1784), 0u)).x);
        uint _1906 = (_1903 >> 6u) & 3u;
        float _1908 = float((63u & _1903) & 255u);
        precise float _1912 = 0.01587301678955554962158203125f * _1908;
        float _1914 = (_1908 == 0.0f) ? 0.0f : _1912;
        precise float _1916 = _1914 * _1914;
        _1920 = _1906;
        _1921 = asuint(_1914);
        _1922 = asuint(float(_1906 & 255u));
        _1923 = asuint(_1916);
        _1924 = _1882;
    }
    uint _1928 = _1102 ? (_1704 + _326) : _1704;
    float _1929 = asfloat(_1694);
    precise float _1930 = _1929 * _1464;
    uint _1935 = _1102 ? asuint(((_1929 == 0.0f) || _1467) ? 0.0f : _1930) : _1694;
    precise float _1950 = _914 - asfloat(_1102 ? asuint(heap_Texture2D_float4(min(tl_0_3520, NULL_SLOT)).Load(int3(uint2(_1102 ? (_1651 + _1072) : _1651, _1928), 0u)).x) : _1651);
    precise float _1954 = 1.0f / asfloat(_1102 ? asuint(_1950) : _1651);
    float _1958 = abs(asfloat(_1102 ? asuint(_1954) : _1651));
    precise float _1959 = _917 * _1958;
    precise float _1966 = 1.0f / asfloat(_1102 ? asuint((_920 || (_1958 == 0.0f)) ? 0.0f : _1959) : _1651);
    uint _1972 = _1102 ? asuint(mad(_1505, asfloat(_1102 ? asuint(_1966) : _1651), 1.0f)) : _1651;
    bool _1976 = abs(asfloat(_1972)) < asfloat(_1935);
    bool _1977 = _925 ? false : _1976;
    uint _2003 = _1977 ? asuint(heap_Texture2D_float4(min(tl_1_96, NULL_SLOT)).Load(int3(uint2(_1786, _1788), 0u)).x) : _1972;
    uint _2016 = _1977 ? asuint(heap_Texture2D_float4(min(tl_1_224, NULL_SLOT)).Load(int3(uint2(_1786, _1788), 0u)).x) : _1928;
    uint _2018 = _1977 ? (_1554 ? _1703 : 1065353216u) : _1703;
    float _2019 = asfloat(_2018);
    precise float _2021 = _2019 + asfloat(_1560);
    uint _2023 = _1977 ? asuint(_2021) : _1560;
    uint _2028 = _1977 ? asuint(float(_2003)) : _1920;
    float _2036 = asfloat(_2028);
    precise float _2037 = 0.0039215688593685626983642578125f * _2036;
    bool _2044 = _925 ? false : (_1976 && ((256u > _2003) && (1u == (_1977 ? (1u & (_1977 ? ((_1977 ? asuint(heap_Texture2D_float4(min(tl_1_64, NULL_SLOT)).Load(int3(uint2(_1786, _1788), 0u)).x) : _1935) >> 2u) : _1935)) : _1935))));
    uint _2046 = _1977 ? (_2044 ? (_1977 ? asuint(float(_2016)) : _1972) : _1922) : _1972;
    uint _2048 = _1977 ? (_2044 ? (_1977 ? asuint((_2036 == 0.0f) ? 0.0f : _2037) : _1935) : _1923) : _1935;
    float _2049 = asfloat(_2046);
    uint _2053 = _1977 ? asuint(mad(_2049, _2019, asfloat(_1591))) : _1591;
    uint _2058 = _1977 ? asuint(mad(asfloat(_2048), _2019, asfloat(_1596))) : _1596;
    uint _2061 = _2046 | _1604;
    uint _2067 = _1977 ? asuint(((_2061 & 2147483647u) == 0u) ? asfloat(_2061) : min(_2049, asfloat(_1604))) : _1604;
    precise float _2068 = 0.52641427516937255859375f * _786;
    precise float _2073 = 0.52641427516937255859375f * _773;
    precise float _2078 = (-0.0f) - asfloat(_1126 ? asuint(_1607 ? 0.0f : _2068) : _2018);
    float _2087 = asfloat(_1126 ? asuint(mad(0.8396389484405517578125f, _773, _2078)) : _2018);
    precise float _2088 = _757 * _2087;
    float _2094 = asfloat(_1126 ? asuint(mad(0.8396389484405517578125f, _786, asfloat(_1126 ? asuint(_1129 ? 0.0f : _2073) : _2048))) : _2048);
    precise float _2095 = _762 * _2094;
    uint _2101 = _1126 ? 1038038256u : _2018;
    uint _2108 = _1126 ? uint(int(asfloat(_1126 ? asuint((_800 || (_2094 == 0.0f)) ? 0.0f : _2095) : _2048))) : _2016;
    uint _2109 = _1126 ? 1065202428u : _2048;
    uint _2113 = _1172 ? 0u : (_1126 ? uint(int(asfloat(_1126 ? asuint((_795 || (_2087 == 0.0f)) ? 0.0f : _2088) : _2046))) : _2046);
    float _2114 = asfloat(_1172 ? _797 : _2101);
    precise float _2115 = (-1.082021236419677734375f) * _2114;
    float _2120 = asfloat(_1172 ? _802 : _2109);
    precise float _2121 = (-1.082021236419677734375f) * _2120;
    precise float _2135 = 1.0f - asfloat(_1172 ? asuint(exp2(asfloat(_1172 ? asuint((_2114 == 0.0f) ? 0.0f : _2115) : _2101))) : _2101);
    uint _2137 = _1172 ? asuint(_2135) : _2101;
    precise float _2139 = 0.0497870743274688720703125f - asfloat(_1172 ? asuint(exp2(asfloat(_1172 ? asuint((_2120 == 0.0f) ? 0.0f : _2121) : _2109))) : _2109);
    uint _2141 = _1172 ? asuint(_2139) : _2109;
    uint _2156 = _1172 ? 1065353216u : _2109;
    float _2157 = asfloat(_1172 ? asuint(((_2141 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_2141))) : _2108);
    float _2158 = asfloat(_1172 ? asuint(((_2137 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_2137))) : _2101);
    precise float _2159 = _2157 * _2158;
    uint _2165 = _1172 ? asuint(((_2157 == 0.0f) || (_2158 == 0.0f)) ? 0.0f : _2159) : _2101;
    uint _2166 = _1172 ? 4294967294u : _2108;
    uint _2168 = _1102 ? (_2113 + _1078) : _2028;
    uint _2170 = _1102 ? (_2166 + _1079) : _1921;
    bool _2171 = int(7u) < int(_2168);
    bool _2172 = _925 ? false : _2171;
    uint _2178 = _2172 ? (_2168 + (_2172 ? ((_2172 ? uint(int(_2168) >> int(31u)) : _1786) >> 29u) : _1786)) : _1786;
    uint _2180 = _2172 ? (4294967288u & _2178) : _1788;
    uint _2184 = _2172 ? (_2168 - _2180) : _2168;
    uint _2187 = (_925 ? false : (!_2171)) ? 0u : (_2172 ? uint(int(_2178) >> int(3u)) : _1786);
    bool _2190 = _925 ? false : (_2171 ? false : (int(0u) > int(_2184)));
    uint _2192 = _2190 ? (1u + _2184) : _2184;
    uint _2198 = _2190 ? (_2192 + (_2190 ? ((_2190 ? uint(int(_2192) >> int(31u)) : _2187) >> 29u) : _2187)) : _2187;
    uint _2200 = _2190 ? (4294967288u & _2198) : _2180;
    uint _2206 = _2190 ? (4294967295u + (_2190 ? uint(int(_2198) >> int(3u)) : _2187)) : _2187;
    uint _2208 = _2190 ? (7u + (_2190 ? (_2192 - _2200) : _2184)) : _2184;
    bool _2209 = int(7u) < int(_2170);
    bool _2210 = _925 ? false : _2209;
    uint _2216 = _2210 ? (_2170 + (_2210 ? ((_2210 ? uint(int(_2170) >> int(31u)) : _2200) >> 29u) : _2200)) : _2200;
    uint _2218 = _2210 ? (4294967288u & _2216) : _1922;
    uint _2222 = _2210 ? (_2170 - _2218) : _2170;
    uint _2225 = (_925 ? false : (!_2209)) ? 0u : (_2210 ? uint(int(_2216) >> int(3u)) : _2200);
    bool _2228 = _925 ? false : (_2209 ? false : (int(0u) > int(_2222)));
    uint _2230 = _2228 ? (1u + _2222) : _2222;
    uint _2236 = _2228 ? (_2230 + (_2228 ? ((_2228 ? uint(int(_2230) >> int(31u)) : _2225) >> 29u) : _2225)) : _2225;
    uint _2238 = _2228 ? (4294967288u & _2236) : _2218;
    uint _2244 = _2228 ? (4294967295u + (_2228 ? uint(int(_2236) >> int(3u)) : _2225)) : _2225;
    uint _2246 = _2228 ? (7u + (_2228 ? (_2230 - _2238) : _2222)) : _2222;
    uint _2248 = _1102 ? (_2206 + _1076) : _2206;
    uint _2250 = _1102 ? (_2244 + _181) : _2244;
    uint _2251 = _1102 ? 0u : _2238;
    uint _2252 = _1102 ? _1052 : _1923;
    uint _2265 = _1102 ? asuint(heap_Texture2D_float4(min(tl_1_192, NULL_SLOT)).Load(int3(uint2(_2248, _2250), 0u)).x) : _1924;
    bool _2266 = 4294967295u != _2265;
    bool _2267 = _925 ? false : _2266;
    uint _2281 = _2267 ? _364 : _2252;
    float _2309 = asfloat(_2281);
    float _2310 = asfloat(_2267 ? asuint(float(_2265)) : _2252);
    precise float _2311 = _2309 * _2310;
    bool _2321 = 255u < _2265;
    uint _2382;
    uint _2383;
    uint _2384;
    uint _2385;
    uint _2386;
    if (_925 || (_2266 ? (!_2321) : true))
    {
        _2382 = _2208;
        _2383 = _2246;
        _2384 = _2267 ? asuint(float(_2267 ? asuint(heap_Texture2D_float4(min(tl_1_32, NULL_SLOT)).Load(int3(uint2(_2248, _2250), 0u)).x) : _2251)) : _2251;
        _2385 = _2267 ? asuint(((_2309 == 0.0f) || (_2310 == 0.0f)) ? 0.0f : _2311) : _2252;
        _2386 = _2265;
    }
    else
    {
        uint _2325 = 4294967040u + _2265;
        uint _2329 = uint((uint64_t(_2325) * _299) >> 32ull);
        uint _2332 = _2325 - (_2329 * _162);
        bool _2335 = _2266 && (_2321 && (_162 <= _2332));
        uint _2336 = _2335 ? (1u + _2329) : _2329;
        uint _2343 = (_2266 && (_2321 && (_162 <= (_2335 ? (_2332 - _162) : _2332)))) ? (1u + _2336) : _2336;
        uint _2344 = _2343 * _162;
        uint _2365 = asuint(heap_Texture2D_float4(min(tl_1_128, NULL_SLOT)).Load(int3(uint2((_293 * (_2325 - _2344)) + _2208, (_2343 << 3u) + _2246), 0u)).x);
        uint _2368 = (_2365 >> 6u) & 3u;
        float _2370 = float((63u & _2365) & 255u);
        precise float _2374 = 0.01587301678955554962158203125f * _2370;
        float _2376 = (_2370 == 0.0f) ? 0.0f : _2374;
        precise float _2378 = _2376 * _2376;
        _2382 = _2368;
        _2383 = asuint(_2376);
        _2384 = asuint(float(_2368 & 255u));
        _2385 = asuint(_2378);
        _2386 = _2344;
    }
    uint _2390 = _1102 ? (_2166 + _326) : _2166;
    float _2391 = asfloat(_2156);
    precise float _2392 = _2391 * _1464;
    uint _2397 = _1102 ? asuint(((_2391 == 0.0f) || _1467) ? 0.0f : _2392) : _2156;
    precise float _2412 = _914 - asfloat(_1102 ? asuint(heap_Texture2D_float4(min(tl_0_3520, NULL_SLOT)).Load(int3(uint2(_1102 ? (_2113 + _1072) : _2113, _2390), 0u)).x) : _2113);
    precise float _2416 = 1.0f / asfloat(_1102 ? asuint(_2412) : _2113);
    float _2420 = abs(asfloat(_1102 ? asuint(_2416) : _2113));
    precise float _2421 = _917 * _2420;
    precise float _2428 = 1.0f / asfloat(_1102 ? asuint((_920 || (_2420 == 0.0f)) ? 0.0f : _2421) : _2113);
    uint _2434 = _1102 ? asuint(mad(_1505, asfloat(_1102 ? asuint(_2428) : _2113), 1.0f)) : _2113;
    bool _2438 = abs(asfloat(_2434)) < asfloat(_2397);
    bool _2439 = _925 ? false : _2438;
    uint _2465 = _2439 ? asuint(heap_Texture2D_float4(min(tl_1_96, NULL_SLOT)).Load(int3(uint2(_2248, _2250), 0u)).x) : _2434;
    uint _2478 = _2439 ? asuint(heap_Texture2D_float4(min(tl_1_224, NULL_SLOT)).Load(int3(uint2(_2248, _2250), 0u)).x) : _2390;
    uint _2480 = _2439 ? (_1554 ? _2165 : 1065353216u) : _2165;
    float _2481 = asfloat(_2480);
    precise float _2483 = _2481 + asfloat(_2023);
    uint _2485 = _2439 ? asuint(_2483) : _2023;
    uint _2490 = _2439 ? asuint(float(_2465)) : _2382;
    float _2498 = asfloat(_2490);
    precise float _2499 = 0.0039215688593685626983642578125f * _2498;
    bool _2506 = _925 ? false : (_2438 && ((256u > _2465) && (1u == (_2439 ? (1u & (_2439 ? ((_2439 ? asuint(heap_Texture2D_float4(min(tl_1_64, NULL_SLOT)).Load(int3(uint2(_2248, _2250), 0u)).x) : _2397) >> 2u) : _2397)) : _2397))));
    uint _2508 = _2439 ? (_2506 ? (_2439 ? asuint(float(_2478)) : _2434) : _2384) : _2434;
    uint _2510 = _2439 ? (_2506 ? (_2439 ? asuint((_2498 == 0.0f) ? 0.0f : _2499) : _2397) : _2385) : _2397;
    float _2511 = asfloat(_2508);
    uint _2515 = _2439 ? asuint(mad(_2511, _2481, asfloat(_2053))) : _2053;
    uint _2520 = _2439 ? asuint(mad(asfloat(_2510), _2481, asfloat(_2058))) : _2058;
    uint _2523 = _2508 | _2067;
    uint _2529 = _2439 ? asuint(((_2523 & 2147483647u) == 0u) ? asfloat(_2523) : min(_2511, asfloat(_2067))) : _2067;
    precise float _2530 = 0.4471255838871002197265625f * _773;
    precise float _2535 = 0.875667273998260498046875f * _773;
    precise float _2545 = (-0.0f) - asfloat(_1126 ? asuint(_1129 ? 0.0f : _2535) : _2510);
    float _2549 = asfloat(_1126 ? asuint(mad(0.875667273998260498046875f, _786, asfloat(_1126 ? asuint(_1129 ? 0.0f : _2530) : _2480))) : _2480);
    precise float _2550 = _757 * _2549;
    float _2556 = asfloat(_1126 ? asuint(mad(0.4471255838871002197265625f, _786, _2545)) : _2510);
    precise float _2557 = _762 * _2556;
    uint _2563 = _1126 ? 1039084608u : _2480;
    uint _2570 = _1126 ? uint(int(asfloat(_1126 ? asuint((_800 || (_2556 == 0.0f)) ? 0.0f : _2557) : _2510))) : _2478;
    uint _2571 = _1126 ? 1065071634u : _2510;
    uint _2575 = _1172 ? 0u : (_1126 ? uint(int(asfloat(_1126 ? asuint((_795 || (_2549 == 0.0f)) ? 0.0f : _2550) : _2508))) : _2508);
    float _2576 = asfloat(_1172 ? _797 : _2563);
    precise float _2577 = (-1.082021236419677734375f) * _2576;
    float _2582 = asfloat(_1172 ? _802 : _2571);
    precise float _2583 = (-1.082021236419677734375f) * _2582;
    precise float _2597 = 1.0f - asfloat(_1172 ? asuint(exp2(asfloat(_1172 ? asuint((_2576 == 0.0f) ? 0.0f : _2577) : _2563))) : _2563);
    uint _2599 = _1172 ? asuint(_2597) : _2563;
    precise float _2601 = 0.0497870743274688720703125f - asfloat(_1172 ? asuint(exp2(asfloat(_1172 ? asuint((_2582 == 0.0f) ? 0.0f : _2583) : _2571))) : _2571);
    uint _2603 = _1172 ? asuint(_2601) : _2571;
    uint _2618 = _1172 ? 1065353216u : _2571;
    float _2619 = asfloat(_1172 ? asuint(((_2603 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_2603))) : _2570);
    float _2620 = asfloat(_1172 ? asuint(((_2599 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_2599))) : _2563);
    precise float _2621 = _2619 * _2620;
    uint _2627 = _1172 ? asuint(((_2619 == 0.0f) || (_2620 == 0.0f)) ? 0.0f : _2621) : _2563;
    uint _2628 = _1172 ? 2u : _2570;
    uint _2630 = _1102 ? (_2575 + _1078) : _2490;
    uint _2632 = _1102 ? (_2628 + _1079) : _2383;
    bool _2633 = int(7u) < int(_2630);
    bool _2634 = _925 ? false : _2633;
    uint _2640 = _2634 ? (_2630 + (_2634 ? ((_2634 ? uint(int(_2630) >> int(31u)) : _2248) >> 29u) : _2248)) : _2248;
    uint _2642 = _2634 ? (4294967288u & _2640) : _2250;
    uint _2646 = _2634 ? (_2630 - _2642) : _2630;
    uint _2649 = (_925 ? false : (!_2633)) ? 0u : (_2634 ? uint(int(_2640) >> int(3u)) : _2248);
    bool _2652 = _925 ? false : (_2633 ? false : (int(0u) > int(_2646)));
    uint _2654 = _2652 ? (1u + _2646) : _2646;
    uint _2660 = _2652 ? (_2654 + (_2652 ? ((_2652 ? uint(int(_2654) >> int(31u)) : _2649) >> 29u) : _2649)) : _2649;
    uint _2662 = _2652 ? (4294967288u & _2660) : _2642;
    uint _2668 = _2652 ? (4294967295u + (_2652 ? uint(int(_2660) >> int(3u)) : _2649)) : _2649;
    uint _2670 = _2652 ? (7u + (_2652 ? (_2654 - _2662) : _2646)) : _2646;
    bool _2671 = int(7u) < int(_2632);
    bool _2672 = _925 ? false : _2671;
    uint _2678 = _2672 ? (_2632 + (_2672 ? ((_2672 ? uint(int(_2632) >> int(31u)) : _2662) >> 29u) : _2662)) : _2662;
    uint _2680 = _2672 ? (4294967288u & _2678) : _2384;
    uint _2684 = _2672 ? (_2632 - _2680) : _2632;
    uint _2687 = (_925 ? false : (!_2671)) ? 0u : (_2672 ? uint(int(_2678) >> int(3u)) : _2662);
    bool _2690 = _925 ? false : (_2671 ? false : (int(0u) > int(_2684)));
    uint _2692 = _2690 ? (1u + _2684) : _2684;
    uint _2698 = _2690 ? (_2692 + (_2690 ? ((_2690 ? uint(int(_2692) >> int(31u)) : _2687) >> 29u) : _2687)) : _2687;
    uint _2700 = _2690 ? (4294967288u & _2698) : _2680;
    uint _2706 = _2690 ? (4294967295u + (_2690 ? uint(int(_2698) >> int(3u)) : _2687)) : _2687;
    uint _2708 = _2690 ? (7u + (_2690 ? (_2692 - _2700) : _2684)) : _2684;
    uint _2710 = _1102 ? (_2668 + _1076) : _2668;
    uint _2712 = _1102 ? (_2706 + _181) : _2706;
    uint _2713 = _1102 ? 0u : _2700;
    uint _2714 = _1102 ? _1052 : _2385;
    uint _2727 = _1102 ? asuint(heap_Texture2D_float4(min(tl_1_192, NULL_SLOT)).Load(int3(uint2(_2710, _2712), 0u)).x) : _2386;
    bool _2728 = 4294967295u != _2727;
    bool _2729 = _925 ? false : _2728;
    uint _2743 = _2729 ? _364 : _2714;
    float _2771 = asfloat(_2743);
    float _2772 = asfloat(_2729 ? asuint(float(_2727)) : _2714);
    precise float _2773 = _2771 * _2772;
    bool _2783 = 255u < _2727;
    uint _2844;
    uint _2845;
    uint _2846;
    uint _2847;
    uint _2848;
    if (_925 || (_2728 ? (!_2783) : true))
    {
        _2844 = _2670;
        _2845 = _2708;
        _2846 = _2729 ? asuint(float(_2729 ? asuint(heap_Texture2D_float4(min(tl_1_32, NULL_SLOT)).Load(int3(uint2(_2710, _2712), 0u)).x) : _2713)) : _2713;
        _2847 = _2729 ? asuint(((_2771 == 0.0f) || (_2772 == 0.0f)) ? 0.0f : _2773) : _2714;
        _2848 = _2727;
    }
    else
    {
        uint _2787 = 4294967040u + _2727;
        uint _2791 = uint((uint64_t(_2787) * _299) >> 32ull);
        uint _2794 = _2787 - (_2791 * _162);
        bool _2797 = _2728 && (_2783 && (_162 <= _2794));
        uint _2798 = _2797 ? (1u + _2791) : _2791;
        uint _2805 = (_2728 && (_2783 && (_162 <= (_2797 ? (_2794 - _162) : _2794)))) ? (1u + _2798) : _2798;
        uint _2806 = _2805 * _162;
        uint _2827 = asuint(heap_Texture2D_float4(min(tl_1_128, NULL_SLOT)).Load(int3(uint2((_293 * (_2787 - _2806)) + _2670, (_2805 << 3u) + _2708), 0u)).x);
        uint _2830 = (_2827 >> 6u) & 3u;
        float _2832 = float((63u & _2827) & 255u);
        precise float _2836 = 0.01587301678955554962158203125f * _2832;
        float _2838 = (_2832 == 0.0f) ? 0.0f : _2836;
        precise float _2840 = _2838 * _2838;
        _2844 = _2830;
        _2845 = asuint(_2838);
        _2846 = asuint(float(_2830 & 255u));
        _2847 = asuint(_2840);
        _2848 = _2806;
    }
    uint _2852 = _1102 ? (_2628 + _326) : _2628;
    float _2853 = asfloat(_2618);
    precise float _2854 = _2853 * _1464;
    uint _2859 = _1102 ? asuint(((_2853 == 0.0f) || _1467) ? 0.0f : _2854) : _2618;
    precise float _2874 = _914 - asfloat(_1102 ? asuint(heap_Texture2D_float4(min(tl_0_3520, NULL_SLOT)).Load(int3(uint2(_1102 ? (_2575 + _1072) : _2575, _2852), 0u)).x) : _2575);
    precise float _2878 = 1.0f / asfloat(_1102 ? asuint(_2874) : _2575);
    float _2882 = abs(asfloat(_1102 ? asuint(_2878) : _2575));
    precise float _2883 = _917 * _2882;
    precise float _2890 = 1.0f / asfloat(_1102 ? asuint((_920 || (_2882 == 0.0f)) ? 0.0f : _2883) : _2575);
    uint _2896 = _1102 ? asuint(mad(_1505, asfloat(_1102 ? asuint(_2890) : _2575), 1.0f)) : _2575;
    bool _2900 = abs(asfloat(_2896)) < asfloat(_2859);
    bool _2901 = _925 ? false : _2900;
    uint _2927 = _2901 ? asuint(heap_Texture2D_float4(min(tl_1_96, NULL_SLOT)).Load(int3(uint2(_2710, _2712), 0u)).x) : _2896;
    uint _2940 = _2901 ? asuint(heap_Texture2D_float4(min(tl_1_224, NULL_SLOT)).Load(int3(uint2(_2710, _2712), 0u)).x) : _2852;
    uint _2942 = _2901 ? (_1554 ? _2627 : 1065353216u) : _2627;
    float _2943 = asfloat(_2942);
    precise float _2945 = _2943 + asfloat(_2485);
    uint _2947 = _2901 ? asuint(_2945) : _2485;
    uint _2952 = _2901 ? asuint(float(_2927)) : _2844;
    float _2960 = asfloat(_2952);
    precise float _2961 = 0.0039215688593685626983642578125f * _2960;
    bool _2968 = _925 ? false : (_2900 && ((256u > _2927) && (1u == (_2901 ? (1u & (_2901 ? ((_2901 ? asuint(heap_Texture2D_float4(min(tl_1_64, NULL_SLOT)).Load(int3(uint2(_2710, _2712), 0u)).x) : _2859) >> 2u) : _2859)) : _2859))));
    uint _2970 = _2901 ? (_2968 ? (_2901 ? asuint(float(_2940)) : _2896) : _2846) : _2896;
    uint _2971 = _2968 ? (_2901 ? asuint((_2960 == 0.0f) ? 0.0f : _2961) : _2859) : _2847;
    uint _2972 = _2901 ? _2971 : _2859;
    float _2973 = asfloat(_2970);
    uint _2977 = _2901 ? asuint(mad(_2973, _2943, asfloat(_2515))) : _2515;
    uint _2982 = _2901 ? asuint(mad(asfloat(_2972), _2943, asfloat(_2520))) : _2520;
    uint _2985 = _2970 | _2529;
    uint _2991 = _2901 ? asuint(((_2985 & 2147483647u) == 0u) ? asfloat(_2985) : min(_2973, asfloat(_2529))) : _2529;
    precise float _2992 = 0.79643714427947998046875f * _786;
    precise float _2997 = (-0.02762223966419696807861328125f) * _786;
    precise float _3003 = (-0.0f) - asfloat(_1126 ? asuint(_1607 ? 0.0f : _2992) : _2942);
    float _3011 = asfloat(_1126 ? asuint(mad(-0.02762223966419696807861328125f, _773, _3003)) : _2942);
    precise float _3012 = _757 * _3011;
    float _3018 = asfloat(_1126 ? asuint(mad(0.79643714427947998046875f, _773, asfloat(_1126 ? asuint(_1607 ? 0.0f : _2997) : _2972))) : _2972);
    precise float _3019 = _762 * _3018;
    uint _3025 = _1126 ? 1050357204u : _2942;
    uint _3029 = _1126 ? uint(int(asfloat(_1126 ? asuint((_795 || (_3011 == 0.0f)) ? 0.0f : _3012) : _2970))) : _2940;
    uint _3033 = _1126 ? 1061946032u : _2972;
    uint _3037 = _1172 ? 4294967295u : (_1126 ? uint(int(asfloat(_1126 ? asuint((_800 || (_3018 == 0.0f)) ? 0.0f : _3019) : _2972))) : _2970);
    float _3038 = asfloat(_1172 ? _797 : _3025);
    precise float _3039 = (-1.082021236419677734375f) * _3038;
    float _3044 = asfloat(_1172 ? _802 : _3033);
    precise float _3045 = (-1.082021236419677734375f) * _3044;
    precise float _3059 = 0.4723665714263916015625f - asfloat(_1172 ? asuint(exp2(asfloat(_1172 ? asuint((_3038 == 0.0f) ? 0.0f : _3039) : _3025))) : _3025);
    uint _3062 = _1172 ? asuint(_3059) : _3025;
    precise float _3064 = 0.4723665714263916015625f - asfloat(_1172 ? asuint(exp2(asfloat(_1172 ? asuint((_3044 == 0.0f) ? 0.0f : _3045) : _3033))) : _3033);
    uint _3066 = _1172 ? asuint(_3064) : _3033;
    uint _3081 = _1172 ? 1065353216u : _3033;
    float _3082 = asfloat(_1172 ? asuint(((_3066 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_3066))) : _3029);
    float _3083 = asfloat(_1172 ? asuint(((_3062 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_3062))) : _3025);
    precise float _3084 = _3082 * _3083;
    uint _3090 = _1172 ? asuint(((_3082 == 0.0f) || (_3083 == 0.0f)) ? 0.0f : _3084) : _3025;
    uint _3091 = _1172 ? 4294967295u : _3029;
    uint _3093 = _1102 ? (_3091 + _1078) : _2952;
    uint _3095 = _1102 ? (_3037 + _1079) : _2845;
    bool _3096 = int(7u) < int(_3093);
    bool _3097 = _925 ? false : _3096;
    uint _3103 = _3097 ? (_3093 + (_3097 ? ((_3097 ? uint(int(_3093) >> int(31u)) : _2710) >> 29u) : _2710)) : _2710;
    uint _3105 = _3097 ? (4294967288u & _3103) : _2712;
    uint _3109 = _3097 ? (_3093 - _3105) : _3093;
    uint _3112 = (_925 ? false : (!_3096)) ? 0u : (_3097 ? uint(int(_3103) >> int(3u)) : _2710);
    bool _3115 = _925 ? false : (_3096 ? false : (int(0u) > int(_3109)));
    uint _3117 = _3115 ? (1u + _3109) : _3109;
    uint _3123 = _3115 ? (_3117 + (_3115 ? ((_3115 ? uint(int(_3117) >> int(31u)) : _3112) >> 29u) : _3112)) : _3112;
    uint _3125 = _3115 ? (4294967288u & _3123) : _3105;
    uint _3131 = _3115 ? (4294967295u + (_3115 ? uint(int(_3123) >> int(3u)) : _3112)) : _3112;
    uint _3133 = _3115 ? (7u + (_3115 ? (_3117 - _3125) : _3109)) : _3109;
    bool _3134 = int(7u) < int(_3095);
    bool _3135 = _925 ? false : _3134;
    uint _3141 = _3135 ? (_3095 + (_3135 ? ((_3135 ? uint(int(_3095) >> int(31u)) : _3125) >> 29u) : _3125)) : _3125;
    uint _3143 = _3135 ? (4294967288u & _3141) : _2846;
    uint _3147 = _3135 ? (_3095 - _3143) : _3095;
    uint _3150 = (_925 ? false : (!_3134)) ? 0u : (_3135 ? uint(int(_3141) >> int(3u)) : _3125);
    bool _3153 = _925 ? false : (_3134 ? false : (int(0u) > int(_3147)));
    uint _3155 = _3153 ? (1u + _3147) : _3147;
    uint _3161 = _3153 ? (_3155 + (_3153 ? ((_3153 ? uint(int(_3155) >> int(31u)) : _3150) >> 29u) : _3150)) : _3150;
    uint _3163 = _3153 ? (4294967288u & _3161) : _3143;
    uint _3169 = _3153 ? (4294967295u + (_3153 ? uint(int(_3161) >> int(3u)) : _3150)) : _3150;
    uint _3171 = _3153 ? (7u + (_3153 ? (_3155 - _3163) : _3147)) : _3147;
    uint _3173 = _1102 ? (_3131 + _1076) : _3131;
    uint _3175 = _1102 ? (_3169 + _181) : _3169;
    uint _3176 = _1102 ? 0u : _3163;
    uint _3177 = _1102 ? _1052 : _2847;
    uint _3190 = _1102 ? asuint(heap_Texture2D_float4(min(tl_1_192, NULL_SLOT)).Load(int3(uint2(_3173, _3175), 0u)).x) : _2848;
    bool _3191 = 4294967295u != _3190;
    bool _3192 = _925 ? false : _3191;
    uint _3206 = _3192 ? _364 : _3177;
    float _3234 = asfloat(_3206);
    float _3235 = asfloat(_3192 ? asuint(float(_3190)) : _3177);
    precise float _3236 = _3234 * _3235;
    bool _3246 = 255u < _3190;
    uint _3307;
    uint _3308;
    uint _3309;
    uint _3310;
    uint _3311;
    if (_925 || (_3191 ? (!_3246) : true))
    {
        _3307 = _3133;
        _3308 = _3171;
        _3309 = _3192 ? asuint(float(_3192 ? asuint(heap_Texture2D_float4(min(tl_1_32, NULL_SLOT)).Load(int3(uint2(_3173, _3175), 0u)).x) : _3176)) : _3176;
        _3310 = _3192 ? asuint(((_3234 == 0.0f) || (_3235 == 0.0f)) ? 0.0f : _3236) : _3177;
        _3311 = _3190;
    }
    else
    {
        uint _3250 = 4294967040u + _3190;
        uint _3254 = uint((uint64_t(_3250) * _299) >> 32ull);
        uint _3257 = _3250 - (_3254 * _162);
        bool _3260 = _3191 && (_3246 && (_162 <= _3257));
        uint _3261 = _3260 ? (1u + _3254) : _3254;
        uint _3268 = (_3191 && (_3246 && (_162 <= (_3260 ? (_3257 - _162) : _3257)))) ? (1u + _3261) : _3261;
        uint _3269 = _3268 * _162;
        uint _3290 = asuint(heap_Texture2D_float4(min(tl_1_128, NULL_SLOT)).Load(int3(uint2((_293 * (_3250 - _3269)) + _3133, (_3268 << 3u) + _3171), 0u)).x);
        uint _3293 = (_3290 >> 6u) & 3u;
        float _3295 = float((63u & _3290) & 255u);
        precise float _3299 = 0.01587301678955554962158203125f * _3295;
        float _3301 = (_3295 == 0.0f) ? 0.0f : _3299;
        precise float _3303 = _3301 * _3301;
        _3307 = _3293;
        _3308 = asuint(_3301);
        _3309 = asuint(float(_3293 & 255u));
        _3310 = asuint(_3303);
        _3311 = _3269;
    }
    uint _3313 = _1102 ? (_3091 + _1072) : _3091;
    float _3316 = asfloat(_3081);
    precise float _3317 = _3316 * _1464;
    uint _3322 = _1102 ? asuint(((_3316 == 0.0f) || _1467) ? 0.0f : _3317) : _3081;
    precise float _3337 = _914 - asfloat(_1102 ? asuint(heap_Texture2D_float4(min(tl_0_3520, NULL_SLOT)).Load(int3(uint2(_3313, _1102 ? (_3037 + _326) : _3037), 0u)).x) : _3037);
    precise float _3341 = 1.0f / asfloat(_1102 ? asuint(_3337) : _3037);
    float _3345 = abs(asfloat(_1102 ? asuint(_3341) : _3037));
    precise float _3346 = _917 * _3345;
    precise float _3353 = 1.0f / asfloat(_1102 ? asuint((_920 || (_3345 == 0.0f)) ? 0.0f : _3346) : _3037);
    uint _3359 = _1102 ? asuint(mad(_1505, asfloat(_1102 ? asuint(_3353) : _3037), 1.0f)) : _3037;
    bool _3363 = abs(asfloat(_3359)) < asfloat(_3322);
    bool _3364 = _925 ? false : _3363;
    uint _3390 = _3364 ? asuint(heap_Texture2D_float4(min(tl_1_96, NULL_SLOT)).Load(int3(uint2(_3173, _3175), 0u)).x) : _3359;
    uint _3403 = _3364 ? asuint(heap_Texture2D_float4(min(tl_1_224, NULL_SLOT)).Load(int3(uint2(_3173, _3175), 0u)).x) : _3313;
    uint _3405 = _3364 ? (_1554 ? _3090 : 1065353216u) : _3090;
    float _3406 = asfloat(_3405);
    precise float _3408 = _3406 + asfloat(_2947);
    uint _3410 = _3364 ? asuint(_3408) : _2947;
    uint _3415 = _3364 ? asuint(float(_3390)) : _3307;
    float _3423 = asfloat(_3415);
    precise float _3424 = 0.0039215688593685626983642578125f * _3423;
    bool _3431 = _925 ? false : (_3363 && ((256u > _3390) && (1u == (_3364 ? (1u & (_3364 ? ((_3364 ? asuint(heap_Texture2D_float4(min(tl_1_64, NULL_SLOT)).Load(int3(uint2(_3173, _3175), 0u)).x) : _3322) >> 2u) : _3322)) : _3322))));
    uint _3432 = _3431 ? (_3364 ? asuint(float(_3403)) : _3359) : _3309;
    uint _3433 = _3364 ? _3432 : _3359;
    uint _3435 = _3364 ? (_3431 ? (_3364 ? asuint((_3423 == 0.0f) ? 0.0f : _3424) : _3322) : _3310) : _3322;
    float _3436 = asfloat(_3433);
    uint _3440 = _3364 ? asuint(mad(_3436, _3406, asfloat(_2977))) : _2977;
    uint _3445 = _3364 ? asuint(mad(asfloat(_3435), _3406, asfloat(_2982))) : _2982;
    uint _3448 = _3433 | _2991;
    uint _3454 = _3364 ? asuint(((_3448 & 2147483647u) == 0u) ? asfloat(_3448) : min(_3436, asfloat(_2991))) : _2991;
    precise float _3455 = 0.468128502368927001953125f * _773;
    precise float _3460 = 0.468128502368927001953125f * _786;
    precise float _3465 = (-0.0f) - asfloat(_1126 ? asuint(_1129 ? 0.0f : _3455) : _3405);
    precise float _3471 = (-0.0f) - asfloat(_1126 ? asuint(_1607 ? 0.0f : _3460) : _3435);
    float _3476 = asfloat(_1126 ? asuint(mad(0.56900775432586669921875f, _786, _3465)) : _3405);
    precise float _3477 = _757 * _3476;
    float _3483 = asfloat(_1126 ? asuint(mad(-0.56900775432586669921875f, _773, _3471)) : _3435);
    precise float _3484 = _762 * _3483;
    uint _3490 = _1126 ? 1052373454u : _3405;
    uint _3494 = _1126 ? uint(int(asfloat(_1126 ? asuint((_795 || (_3476 == 0.0f)) ? 0.0f : _3477) : _3433))) : _3403;
    uint _3498 = _1126 ? 1060937907u : _3435;
    uint _3502 = _1172 ? 1u : (_1126 ? uint(int(asfloat(_1126 ? asuint((_800 || (_3483 == 0.0f)) ? 0.0f : _3484) : _3435))) : _3433);
    float _3503 = asfloat(_1172 ? _797 : _3490);
    precise float _3504 = (-1.082021236419677734375f) * _3503;
    float _3509 = asfloat(_1172 ? _802 : _3498);
    precise float _3510 = (-1.082021236419677734375f) * _3509;
    precise float _3524 = 0.4723665714263916015625f - asfloat(_1172 ? asuint(exp2(asfloat(_1172 ? asuint((_3503 == 0.0f) ? 0.0f : _3504) : _3490))) : _3490);
    uint _3526 = _1172 ? asuint(_3524) : _3490;
    precise float _3528 = 0.4723665714263916015625f - asfloat(_1172 ? asuint(exp2(asfloat(_1172 ? asuint((_3509 == 0.0f) ? 0.0f : _3510) : _3498))) : _3498);
    uint _3530 = _1172 ? asuint(_3528) : _3498;
    uint _3545 = _1172 ? 1065353216u : _3498;
    float _3546 = asfloat(_1172 ? asuint(((_3530 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_3530))) : _3494);
    float _3547 = asfloat(_1172 ? asuint(((_3526 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_3526))) : _3490);
    precise float _3548 = _3546 * _3547;
    uint _3554 = _1172 ? asuint(((_3546 == 0.0f) || (_3547 == 0.0f)) ? 0.0f : _3548) : _3490;
    uint _3555 = _1172 ? 1u : _3494;
    uint _3557 = _1102 ? (_3555 + _1078) : _3415;
    uint _3559 = _1102 ? (_3502 + _1079) : _3308;
    bool _3560 = int(7u) < int(_3557);
    bool _3561 = _925 ? false : _3560;
    uint _3567 = _3561 ? (_3557 + (_3561 ? ((_3561 ? uint(int(_3557) >> int(31u)) : _3173) >> 29u) : _3173)) : _3173;
    uint _3569 = _3561 ? (4294967288u & _3567) : _3175;
    uint _3573 = _3561 ? (_3557 - _3569) : _3557;
    uint _3576 = (_925 ? false : (!_3560)) ? 0u : (_3561 ? uint(int(_3567) >> int(3u)) : _3173);
    bool _3579 = _925 ? false : (_3560 ? false : (int(0u) > int(_3573)));
    uint _3581 = _3579 ? (1u + _3573) : _3573;
    uint _3587 = _3579 ? (_3581 + (_3579 ? ((_3579 ? uint(int(_3581) >> int(31u)) : _3576) >> 29u) : _3576)) : _3576;
    uint _3589 = _3579 ? (4294967288u & _3587) : _3569;
    uint _3595 = _3579 ? (4294967295u + (_3579 ? uint(int(_3587) >> int(3u)) : _3576)) : _3576;
    uint _3597 = _3579 ? (7u + (_3579 ? (_3581 - _3589) : _3573)) : _3573;
    bool _3598 = int(7u) < int(_3559);
    bool _3599 = _925 ? false : _3598;
    uint _3605 = _3599 ? (_3559 + (_3599 ? ((_3599 ? uint(int(_3559) >> int(31u)) : _3589) >> 29u) : _3589)) : _3589;
    uint _3607 = _3599 ? (4294967288u & _3605) : _3309;
    uint _3611 = _3599 ? (_3559 - _3607) : _3559;
    uint _3614 = (_925 ? false : (!_3598)) ? 0u : (_3599 ? uint(int(_3605) >> int(3u)) : _3589);
    bool _3617 = _925 ? false : (_3598 ? false : (int(0u) > int(_3611)));
    uint _3619 = _3617 ? (1u + _3611) : _3611;
    uint _3625 = _3617 ? (_3619 + (_3617 ? ((_3617 ? uint(int(_3619) >> int(31u)) : _3614) >> 29u) : _3614)) : _3614;
    uint _3627 = _3617 ? (4294967288u & _3625) : _3607;
    uint _3633 = _3617 ? (4294967295u + (_3617 ? uint(int(_3625) >> int(3u)) : _3614)) : _3614;
    uint _3635 = _3617 ? (7u + (_3617 ? (_3619 - _3627) : _3611)) : _3611;
    uint _3637 = _1102 ? (_3595 + _1076) : _3595;
    uint _3639 = _1102 ? (_3633 + _181) : _3633;
    uint _3640 = _1102 ? 0u : _3627;
    uint _3641 = _1102 ? _1052 : _3310;
    uint _3654 = _1102 ? asuint(heap_Texture2D_float4(min(tl_1_192, NULL_SLOT)).Load(int3(uint2(_3637, _3639), 0u)).x) : _3311;
    bool _3655 = 4294967295u != _3654;
    bool _3656 = _925 ? false : _3655;
    uint _3670 = _3656 ? _364 : _3641;
    float _3698 = asfloat(_3670);
    float _3699 = asfloat(_3656 ? asuint(float(_3654)) : _3641);
    precise float _3700 = _3698 * _3699;
    bool _3710 = 255u < _3654;
    uint _3771;
    uint _3772;
    uint _3773;
    uint _3774;
    uint _3775;
    if (_925 || (_3655 ? (!_3710) : true))
    {
        _3771 = _3597;
        _3772 = _3635;
        _3773 = _3656 ? asuint(float(_3656 ? asuint(heap_Texture2D_float4(min(tl_1_32, NULL_SLOT)).Load(int3(uint2(_3637, _3639), 0u)).x) : _3640)) : _3640;
        _3774 = _3656 ? asuint(((_3698 == 0.0f) || (_3699 == 0.0f)) ? 0.0f : _3700) : _3641;
        _3775 = _3654;
    }
    else
    {
        uint _3714 = 4294967040u + _3654;
        uint _3718 = uint((uint64_t(_3714) * _299) >> 32ull);
        uint _3721 = _3714 - (_3718 * _162);
        bool _3724 = _3655 && (_3710 && (_162 <= _3721));
        uint _3725 = _3724 ? (1u + _3718) : _3718;
        uint _3732 = (_3655 && (_3710 && (_162 <= (_3724 ? (_3721 - _162) : _3721)))) ? (1u + _3725) : _3725;
        uint _3733 = _3732 * _162;
        uint _3754 = asuint(heap_Texture2D_float4(min(tl_1_128, NULL_SLOT)).Load(int3(uint2((_293 * (_3714 - _3733)) + _3597, (_3732 << 3u) + _3635), 0u)).x);
        uint _3757 = (_3754 >> 6u) & 3u;
        float _3759 = float((63u & _3754) & 255u);
        precise float _3763 = 0.01587301678955554962158203125f * _3759;
        float _3765 = (_3759 == 0.0f) ? 0.0f : _3763;
        precise float _3767 = _3765 * _3765;
        _3771 = _3757;
        _3772 = asuint(_3765);
        _3773 = asuint(float(_3757 & 255u));
        _3774 = asuint(_3767);
        _3775 = _3733;
    }
    uint _3777 = _1102 ? (_3555 + _1072) : _3555;
    float _3780 = asfloat(_3545);
    precise float _3781 = _3780 * _1464;
    uint _3786 = _1102 ? asuint(((_3780 == 0.0f) || _1467) ? 0.0f : _3781) : _3545;
    precise float _3801 = _914 - asfloat(_1102 ? asuint(heap_Texture2D_float4(min(tl_0_3520, NULL_SLOT)).Load(int3(uint2(_3777, _1102 ? (_3502 + _326) : _3502), 0u)).x) : _3502);
    precise float _3805 = 1.0f / asfloat(_1102 ? asuint(_3801) : _3502);
    float _3809 = abs(asfloat(_1102 ? asuint(_3805) : _3502));
    precise float _3810 = _917 * _3809;
    precise float _3817 = 1.0f / asfloat(_1102 ? asuint((_920 || (_3809 == 0.0f)) ? 0.0f : _3810) : _3502);
    uint _3823 = _1102 ? asuint(mad(_1505, asfloat(_1102 ? asuint(_3817) : _3502), 1.0f)) : _3502;
    bool _3827 = abs(asfloat(_3823)) < asfloat(_3786);
    bool _3828 = _925 ? false : _3827;
    uint _3854 = _3828 ? asuint(heap_Texture2D_float4(min(tl_1_96, NULL_SLOT)).Load(int3(uint2(_3637, _3639), 0u)).x) : _3823;
    uint _3867 = _3828 ? asuint(heap_Texture2D_float4(min(tl_1_224, NULL_SLOT)).Load(int3(uint2(_3637, _3639), 0u)).x) : _3777;
    uint _3869 = _3828 ? (_1554 ? _3554 : 1065353216u) : _3554;
    float _3870 = asfloat(_3869);
    precise float _3872 = _3870 + asfloat(_3410);
    uint _3874 = _3828 ? asuint(_3872) : _3410;
    uint _3879 = _3828 ? asuint(float(_3854)) : _3771;
    float _3887 = asfloat(_3879);
    precise float _3888 = 0.0039215688593685626983642578125f * _3887;
    bool _3895 = _925 ? false : (_3827 && ((256u > _3854) && (1u == (_3828 ? (1u & (_3828 ? ((_3828 ? asuint(heap_Texture2D_float4(min(tl_1_64, NULL_SLOT)).Load(int3(uint2(_3637, _3639), 0u)).x) : _3786) >> 2u) : _3786)) : _3786))));
    uint _3896 = _3895 ? (_3828 ? asuint(float(_3867)) : _3823) : _3773;
    uint _3897 = _3828 ? _3896 : _3823;
    uint _3899 = _3828 ? (_3895 ? (_3828 ? asuint((_3887 == 0.0f) ? 0.0f : _3888) : _3786) : _3774) : _3786;
    float _3900 = asfloat(_3897);
    uint _3904 = _3828 ? asuint(mad(_3900, _3870, asfloat(_3440))) : _3440;
    uint _3909 = _3828 ? asuint(mad(asfloat(_3899), _3870, asfloat(_3445))) : _3445;
    uint _3912 = _3897 | _3454;
    uint _3918 = _3828 ? asuint(((_3912 & 2147483647u) == 0u) ? asfloat(_3912) : min(_3900, asfloat(_3454))) : _3454;
    precise float _3919 = 0.8035190105438232421875f * _786;
    precise float _3924 = (-0.547572433948516845703125f) * _786;
    precise float _3930 = (-0.0f) - asfloat(_1126 ? asuint(_1607 ? 0.0f : _3919) : _3869);
    float _3938 = asfloat(_1126 ? asuint(mad(-0.547572433948516845703125f, _773, _3930)) : _3869);
    precise float _3939 = _757 * _3938;
    float _3945 = asfloat(_1126 ? asuint(mad(0.8035190105438232421875f, _773, asfloat(_1126 ? asuint(_1607 ? 0.0f : _3924) : _3899))) : _3899);
    precise float _3946 = _762 * _3945;
    uint _3952 = _1126 ? 1040364752u : _3869;
    uint _3959 = _1126 ? uint(int(asfloat(_1126 ? asuint((_800 || (_3945 == 0.0f)) ? 0.0f : _3946) : _3899))) : _3867;
    uint _3960 = _1126 ? 1064889446u : _3899;
    uint _3964 = _1172 ? 1u : (_1126 ? uint(int(asfloat(_1126 ? asuint((_795 || (_3938 == 0.0f)) ? 0.0f : _3939) : _3897))) : _3897);
    float _3965 = asfloat(_1172 ? _797 : _3952);
    precise float _3966 = (-1.082021236419677734375f) * _3965;
    float _3971 = asfloat(_1172 ? _802 : _3960);
    precise float _3972 = (-1.082021236419677734375f) * _3971;
    precise float _3986 = 0.4723665714263916015625f - asfloat(_1172 ? asuint(exp2(asfloat(_1172 ? asuint((_3965 == 0.0f) ? 0.0f : _3966) : _3952))) : _3952);
    uint _3988 = _1172 ? asuint(_3986) : _3952;
    precise float _3990 = 0.4723665714263916015625f - asfloat(_1172 ? asuint(exp2(asfloat(_1172 ? asuint((_3971 == 0.0f) ? 0.0f : _3972) : _3960))) : _3960);
    uint _3992 = _1172 ? asuint(_3990) : _3960;
    uint _4007 = _1172 ? 1065353216u : _3960;
    float _4008 = asfloat(_1172 ? asuint(((_3992 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_3992))) : _3959);
    float _4009 = asfloat(_1172 ? asuint(((_3988 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_3988))) : _3952);
    precise float _4010 = _4008 * _4009;
    uint _4016 = _1172 ? asuint(((_4008 == 0.0f) || (_4009 == 0.0f)) ? 0.0f : _4010) : _3952;
    uint _4017 = _1172 ? 4294967295u : _3959;
    uint _4019 = _1102 ? (_3964 + _1078) : _3879;
    uint _4021 = _1102 ? (_4017 + _1079) : _3772;
    bool _4022 = int(7u) < int(_4019);
    bool _4023 = _925 ? false : _4022;
    uint _4029 = _4023 ? (_4019 + (_4023 ? ((_4023 ? uint(int(_4019) >> int(31u)) : _3637) >> 29u) : _3637)) : _3637;
    uint _4031 = _4023 ? (4294967288u & _4029) : _3639;
    uint _4035 = _4023 ? (_4019 - _4031) : _4019;
    uint _4038 = (_925 ? false : (!_4022)) ? 0u : (_4023 ? uint(int(_4029) >> int(3u)) : _3637);
    bool _4041 = _925 ? false : (_4022 ? false : (int(0u) > int(_4035)));
    uint _4043 = _4041 ? (1u + _4035) : _4035;
    uint _4049 = _4041 ? (_4043 + (_4041 ? ((_4041 ? uint(int(_4043) >> int(31u)) : _4038) >> 29u) : _4038)) : _4038;
    uint _4051 = _4041 ? (4294967288u & _4049) : _4031;
    uint _4057 = _4041 ? (4294967295u + (_4041 ? uint(int(_4049) >> int(3u)) : _4038)) : _4038;
    uint _4059 = _4041 ? (7u + (_4041 ? (_4043 - _4051) : _4035)) : _4035;
    bool _4060 = int(7u) < int(_4021);
    bool _4061 = _925 ? false : _4060;
    uint _4067 = _4061 ? (_4021 + (_4061 ? ((_4061 ? uint(int(_4021) >> int(31u)) : _4051) >> 29u) : _4051)) : _4051;
    uint _4069 = _4061 ? (4294967288u & _4067) : _3773;
    uint _4073 = _4061 ? (_4021 - _4069) : _4021;
    uint _4076 = (_925 ? false : (!_4060)) ? 0u : (_4061 ? uint(int(_4067) >> int(3u)) : _4051);
    bool _4079 = _925 ? false : (_4060 ? false : (int(0u) > int(_4073)));
    uint _4081 = _4079 ? (1u + _4073) : _4073;
    uint _4087 = _4079 ? (_4081 + (_4079 ? ((_4079 ? uint(int(_4081) >> int(31u)) : _4076) >> 29u) : _4076)) : _4076;
    uint _4089 = _4079 ? (4294967288u & _4087) : _4069;
    uint _4095 = _4079 ? (4294967295u + (_4079 ? uint(int(_4087) >> int(3u)) : _4076)) : _4076;
    uint _4097 = _4079 ? (7u + (_4079 ? (_4081 - _4089) : _4073)) : _4073;
    uint _4099 = _1102 ? (_4057 + _1076) : _4057;
    uint _4101 = _1102 ? (_4095 + _181) : _4095;
    uint _4102 = _1102 ? 0u : _4089;
    uint _4103 = _1102 ? _1052 : _3774;
    uint _4116 = _1102 ? asuint(heap_Texture2D_float4(min(tl_1_192, NULL_SLOT)).Load(int3(uint2(_4099, _4101), 0u)).x) : _3775;
    bool _4117 = 4294967295u != _4116;
    bool _4118 = _925 ? false : _4117;
    uint _4132 = _4118 ? _364 : _4103;
    float _4160 = asfloat(_4132);
    float _4161 = asfloat(_4118 ? asuint(float(_4116)) : _4103);
    precise float _4162 = _4160 * _4161;
    bool _4172 = 255u < _4116;
    uint _4233;
    uint _4234;
    uint _4235;
    uint _4236;
    if (_925 || (_4117 ? (!_4172) : true))
    {
        _4233 = _4059;
        _4234 = _4097;
        _4235 = _4118 ? asuint(float(_4118 ? asuint(heap_Texture2D_float4(min(tl_1_32, NULL_SLOT)).Load(int3(uint2(_4099, _4101), 0u)).x) : _4102)) : _4102;
        _4236 = _4118 ? asuint(((_4160 == 0.0f) || (_4161 == 0.0f)) ? 0.0f : _4162) : _4103;
    }
    else
    {
        uint _4176 = 4294967040u + _4116;
        uint _4180 = uint((uint64_t(_4176) * _299) >> 32ull);
        uint _4183 = _4176 - (_4180 * _162);
        bool _4186 = _4117 && (_4172 && (_162 <= _4183));
        uint _4187 = _4186 ? (1u + _4180) : _4180;
        uint _4194 = (_4117 && (_4172 && (_162 <= (_4186 ? (_4183 - _162) : _4183)))) ? (1u + _4187) : _4187;
        uint _4216 = asuint(heap_Texture2D_float4(min(tl_1_128, NULL_SLOT)).Load(int3(uint2((_293 * (_4176 - (_4194 * _162))) + _4059, (_4194 << 3u) + _4097), 0u)).x);
        uint _4219 = (_4216 >> 6u) & 3u;
        float _4221 = float((63u & _4216) & 255u);
        precise float _4225 = 0.01587301678955554962158203125f * _4221;
        float _4227 = (_4221 == 0.0f) ? 0.0f : _4225;
        precise float _4229 = _4227 * _4227;
        _4233 = _4219;
        _4234 = asuint(_4227);
        _4235 = asuint(float(_4219 & 255u));
        _4236 = asuint(_4229);
    }
    uint _4240 = _1102 ? (_4017 + _326) : _4017;
    float _4241 = asfloat(_4007);
    precise float _4242 = _4241 * _1464;
    uint _4247 = _1102 ? asuint(((_4241 == 0.0f) || _1467) ? 0.0f : _4242) : _4007;
    precise float _4262 = _914 - asfloat(_1102 ? asuint(heap_Texture2D_float4(min(tl_0_3520, NULL_SLOT)).Load(int3(uint2(_1102 ? (_3964 + _1072) : _3964, _4240), 0u)).x) : _3964);
    precise float _4266 = 1.0f / asfloat(_1102 ? asuint(_4262) : _3964);
    float _4270 = abs(asfloat(_1102 ? asuint(_4266) : _3964));
    precise float _4271 = _917 * _4270;
    precise float _4278 = 1.0f / asfloat(_1102 ? asuint((_920 || (_4270 == 0.0f)) ? 0.0f : _4271) : _3964);
    uint _4284 = _1102 ? asuint(mad(_1505, asfloat(_1102 ? asuint(_4278) : _3964), 1.0f)) : _3964;
    bool _4288 = abs(asfloat(_4284)) < asfloat(_4247);
    bool _4289 = _925 ? false : _4288;
    uint _4315 = _4289 ? asuint(heap_Texture2D_float4(min(tl_1_96, NULL_SLOT)).Load(int3(uint2(_4099, _4101), 0u)).x) : _4284;
    uint _4328 = _4289 ? asuint(heap_Texture2D_float4(min(tl_1_224, NULL_SLOT)).Load(int3(uint2(_4099, _4101), 0u)).x) : _4240;
    uint _4330 = _4289 ? (_1554 ? _4016 : 1065353216u) : _4016;
    float _4331 = asfloat(_4330);
    precise float _4333 = _4331 + asfloat(_3874);
    uint _4335 = _4289 ? asuint(_4333) : _3874;
    uint _4340 = _4289 ? asuint(float(_4315)) : _4233;
    float _4348 = asfloat(_4340);
    precise float _4349 = 0.0039215688593685626983642578125f * _4348;
    bool _4356 = _925 ? false : (_4288 && ((256u > _4315) && (1u == (_4289 ? (1u & (_4289 ? ((_4289 ? asuint(heap_Texture2D_float4(min(tl_1_64, NULL_SLOT)).Load(int3(uint2(_4099, _4101), 0u)).x) : _4247) >> 2u) : _4247)) : _4247))));
    uint _4358 = _4289 ? (_4356 ? (_4289 ? asuint(float(_4328)) : _4284) : _4235) : _4284;
    uint _4360 = _4289 ? (_4356 ? (_4289 ? asuint((_4348 == 0.0f) ? 0.0f : _4349) : _4247) : _4236) : _4247;
    float _4361 = asfloat(_4358);
    uint _4365 = _4289 ? asuint(mad(_4361, _4331, asfloat(_3904))) : _3904;
    uint _4370 = _4289 ? asuint(mad(asfloat(_4360), _4331, asfloat(_3909))) : _3909;
    uint _4373 = _4358 | _3918;
    uint _4379 = _4289 ? asuint(((_4373 & 2147483647u) == 0u) ? asfloat(_4373) : min(_4361, asfloat(_3918))) : _3918;
    precise float _4380 = 0.0500929355621337890625f * _773;
    precise float _4385 = 0.537361204624176025390625f * _773;
    uint _4393 = _1126 ? asuint(mad(0.537361204624176025390625f, _786, asfloat(_1126 ? asuint(_1129 ? 0.0f : _4380) : _4330))) : _4330;
    precise float _4395 = (-0.0f) - asfloat(_1126 ? asuint(_1129 ? 0.0f : _4385) : _774);
    float _4399 = asfloat(_4393);
    precise float _4400 = _757 * _4399;
    float _4406 = asfloat(_1126 ? asuint(mad(0.0500929355621337890625f, _786, _4395)) : _774);
    precise float _4407 = _762 * _4406;
    uint _4413 = _1126 ? 1057976426u : _763;
    uint _4420 = _1126 ? uint(int(asfloat(_1126 ? asuint((_800 || (_4406 == 0.0f)) ? 0.0f : _4407) : _787))) : _787;
    uint _4421 = _1126 ? 1057630512u : _759;
    float _4423 = asfloat(_4421);
    precise float _4424 = _4423 * _4423;
    float _4429 = asfloat(_4413);
    precise float _4430 = _4429 * _4429;
    uint _4435 = _1172 ? 4294967295u : (_1126 ? uint(int(asfloat(_1126 ? asuint((_795 || (_4399 == 0.0f)) ? 0.0f : _4400) : _759))) : _774);
    float _4436 = asfloat(_1172 ? asuint(_4424) : _4421);
    precise float _4437 = (-1.082021236419677734375f) * _4436;
    float _4442 = asfloat(_1172 ? asuint(_4430) : _4413);
    precise float _4443 = (-1.082021236419677734375f) * _4442;
    precise float _4457 = 0.4723665714263916015625f - asfloat(_1172 ? asuint(exp2(asfloat(_1172 ? asuint((_4436 == 0.0f) ? 0.0f : _4437) : _4421))) : _4421);
    uint _4459 = _1172 ? asuint(_4457) : _4421;
    precise float _4461 = 0.4723665714263916015625f - asfloat(_1172 ? asuint(exp2(asfloat(_1172 ? asuint((_4442 == 0.0f) ? 0.0f : _4443) : _4413))) : _4413);
    uint _4463 = _1172 ? asuint(_4461) : _4413;
    float _4479 = asfloat(_1172 ? asuint(((_4463 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_4463))) : _4413);
    float _4480 = asfloat(_1172 ? asuint(((_4459 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_4459))) : _4420);
    precise float _4481 = _4479 * _4480;
    uint _4488 = _1172 ? 1u : _4420;
    uint _4490 = _1102 ? (_4435 + _1078) : _4393;
    uint _4492 = _1102 ? (_4488 + _1079) : _4360;
    bool _4493 = int(7u) < int(_4490);
    bool _4494 = _925 ? false : _4493;
    uint _4500 = _4494 ? (_4490 + (_4494 ? ((_4494 ? uint(int(_4490) >> int(31u)) : _4358) >> 29u) : _4358)) : _4358;
    uint _4502 = _4494 ? (4294967288u & _4500) : _4328;
    uint _4506 = _4494 ? (_4490 - _4502) : _4490;
    uint _4509 = (_925 ? false : (!_4493)) ? 0u : (_4494 ? uint(int(_4500) >> int(3u)) : _4358);
    bool _4512 = _925 ? false : (_4493 ? false : (int(0u) > int(_4506)));
    uint _4514 = _4512 ? (1u + _4506) : _4506;
    uint _4520 = _4512 ? (_4514 + (_4512 ? ((_4512 ? uint(int(_4514) >> int(31u)) : _4509) >> 29u) : _4509)) : _4509;
    uint _4522 = _4512 ? (4294967288u & _4520) : _4502;
    uint _4528 = _4512 ? (4294967295u + (_4512 ? uint(int(_4520) >> int(3u)) : _4509)) : _4509;
    uint _4530 = _4512 ? (7u + (_4512 ? (_4514 - _4522) : _4506)) : _4506;
    bool _4531 = int(7u) < int(_4492);
    bool _4532 = _925 ? false : _4531;
    uint _4538 = _4532 ? (_4492 + (_4532 ? ((_4532 ? uint(int(_4492) >> int(31u)) : _4522) >> 29u) : _4522)) : _4522;
    uint _4540 = _4532 ? (4294967288u & _4538) : _4340;
    uint _4544 = _4532 ? (_4492 - _4540) : _4492;
    uint _4547 = (_925 ? false : (!_4531)) ? 0u : (_4532 ? uint(int(_4538) >> int(3u)) : _4522);
    bool _4550 = _925 ? false : (_4531 ? false : (int(0u) > int(_4544)));
    uint _4552 = _4550 ? (1u + _4544) : _4544;
    uint _4558 = _4550 ? (_4552 + (_4550 ? ((_4550 ? uint(int(_4552) >> int(31u)) : _4547) >> 29u) : _4547)) : _4547;
    uint _4560 = _4550 ? (4294967288u & _4558) : _4540;
    uint _4566 = _4550 ? (4294967295u + (_4550 ? uint(int(_4558) >> int(3u)) : _4547)) : _4547;
    uint _4570 = _1102 ? (_4528 + _1076) : _1076;
    uint _4572 = _1102 ? (_4566 + _181) : _181;
    uint _4573 = _1102 ? 0u : _4528;
    uint _4574 = _1102 ? _1052 : _4566;
    uint _4587 = _1102 ? asuint(heap_Texture2D_float4(min(tl_1_192, NULL_SLOT)).Load(int3(uint2(_4570, _4572), 0u)).x) : _4560;
    bool _4588 = 4294967295u != _4587;
    bool _4589 = _925 ? false : _4588;
    float _4607 = asfloat(_4589 ? asuint(float(_4587)) : _4234);
    float _4608 = asfloat(_4589 ? _364 : _4574);
    precise float _4609 = _4607 * _4608;
    bool _4619 = 255u < _4587;
    uint _4679;
    uint _4680;
    uint _4681;
    if (_925 || (_4588 ? (!_4619) : true))
    {
        _4679 = _4530;
        _4680 = _4589 ? asuint(float(_4589 ? asuint(heap_Texture2D_float4(min(tl_1_32, NULL_SLOT)).Load(int3(uint2(_4570, _4572), 0u)).x) : _4573)) : _4573;
        _4681 = _4589 ? asuint(((_4607 == 0.0f) || (_4608 == 0.0f)) ? 0.0f : _4609) : _4574;
    }
    else
    {
        uint _4623 = 4294967040u + _4587;
        uint _4627 = uint((uint64_t(_4623) * _299) >> 32ull);
        uint _4630 = _4623 - (_4627 * _162);
        bool _4634 = _4588 && (_4619 && (_162 <= _4630));
        uint _4635 = _4634 ? (1u + _4627) : _4627;
        uint _4641 = (_4588 && (_4619 && (_162 <= (_4634 ? (_4630 - _162) : _4630)))) ? (1u + _4635) : _4635;
        uint _4663 = asuint(heap_Texture2D_float4(min(tl_1_128, NULL_SLOT)).Load(int3(uint2((_293 * (_4623 - (_4641 * _162))) + _4530, (_4641 << 3u) + (_4550 ? (7u + (_4550 ? (_4552 - _4560) : _4544)) : _4544)), 0u)).x);
        uint _4666 = (_4663 >> 6u) & 3u;
        float _4668 = float((63u & _4663) & 255u);
        precise float _4672 = 0.01587301678955554962158203125f * _4668;
        float _4674 = (_4668 == 0.0f) ? 0.0f : _4672;
        precise float _4675 = _4674 * _4674;
        _4679 = _4666;
        _4680 = asuint(float(_4666 & 255u));
        _4681 = asuint(_4675);
    }
    float _4686 = asfloat(_1172 ? 1065353216u : _4421);
    precise float _4687 = _4686 * _1464;
    uint _4692 = _1102 ? asuint(((_4686 == 0.0f) || _1467) ? 0.0f : _4687) : _4679;
    precise float _4707 = _914 - asfloat(_1102 ? asuint(heap_Texture2D_float4(min(tl_0_3520, NULL_SLOT)).Load(int3(uint2(_1102 ? (_4435 + _1072) : _4435, _1102 ? (_4488 + _326) : _4488), 0u)).x) : _1072);
    precise float _4711 = 1.0f / asfloat(_1102 ? asuint(_4707) : _1072);
    float _4715 = abs(asfloat(_1102 ? asuint(_4711) : _1072));
    precise float _4716 = _917 * _4715;
    precise float _4723 = 1.0f / asfloat(_1102 ? asuint((_920 || (_4715 == 0.0f)) ? 0.0f : _4716) : _1072);
    uint _4729 = _1102 ? asuint(mad(_1505, asfloat(_1102 ? asuint(_4723) : _1072), 1.0f)) : _1072;
    bool _4733 = abs(asfloat(_4729)) < asfloat(_4692);
    bool _4734 = _925 ? false : _4733;
    uint _4760 = _4734 ? asuint(heap_Texture2D_float4(min(tl_1_96, NULL_SLOT)).Load(int3(uint2(_4570, _4572), 0u)).x) : _326;
    uint _4782 = _4734 ? asuint(float(_4734 ? asuint(heap_Texture2D_float4(min(tl_1_224, NULL_SLOT)).Load(int3(uint2(_4570, _4572), 0u)).x) : _4570)) : _4570;
    float _4785 = asfloat(_4734 ? asuint(float(_4760)) : _4572);
    precise float _4786 = 0.0039215688593685626983642578125f * _4785;
    uint _4792 = _4734 ? (_1554 ? (_1172 ? asuint(((_4479 == 0.0f) || (_4480 == 0.0f)) ? 0.0f : _4481) : _4413) : 1065353216u) : _4572;
    float _4794 = asfloat(_4792);
    precise float _4796 = _4794 + asfloat(_4335);
    bool _4801 = _925 ? false : (_4733 && ((256u > _4760) && (1u == (_4734 ? (1u & (_4734 ? ((_4734 ? asuint(heap_Texture2D_float4(min(tl_1_64, NULL_SLOT)).Load(int3(uint2(_4570, _4572), 0u)).x) : _4729) >> 2u) : _4729)) : _4729))));
    uint _4803 = _4734 ? (_4801 ? _4782 : _4680) : _326;
    uint _4804 = _4801 ? (_4734 ? asuint((_4785 == 0.0f) ? 0.0f : _4786) : _4692) : _4681;
    uint _4805 = _4734 ? _4804 : _4729;
    float _4806 = asfloat(_4803);
    uint _4818 = _4803 | _4379;
    uint _4824 = _4734 ? asuint(((_4818 & 2147483647u) == 0u) ? asfloat(_4818) : min(_4806, asfloat(_4379))) : _4379;
    float _4825 = asfloat(_4734 ? asuint(_4796) : _4335);
    precise float _4826 = 1.0f / _4825;
    float _4834 = asfloat(_1102 ? asuint(_4826) : _4805);
    float _4835 = asfloat(_4734 ? asuint(mad(asfloat(_4805), _4794, asfloat(_4370))) : _4370);
    precise float _4836 = _4834 * _4835;
    bool _4837 = _4834 == 0.0f;
    float _4843 = asfloat(_4734 ? asuint(mad(_4806, _4794, asfloat(_4365))) : _4365);
    precise float _4844 = _4834 * _4843;
    bool _4850 = _925 ? false : (0.0f == _4825);
    uint _4852 = _1102 ? (_4850 ? _1052 : (_1102 ? asuint((_4837 || (_4835 == 0.0f)) ? 0.0f : _4836) : _4782)) : _1052;
    uint _4860 = _4852 & 2147483647u;
    uint _4861 = _4860 - 939524096u;
    uint _4866 = ((_4861 + 4095u) + ((_4861 >> 13u) & 1u)) >> 13u;
    uint _4871 = _4860 >> 23u;
    uint _4872 = 126u - _4871;
    uint _4874 = (_4872 > 31u) ? 31u : _4872;
    uint _4878 = (_4871 == 0u) ? 0u : ((_4860 & 8388607u) | 8388608u);
    uint _4879 = _4878 >> _4874;
    uint _4880 = _4874 - 1u;
    uint _4906 = _1102 ? ((_1079 + (_1102 ? (_1069 << 3u) : _4782)) << 2u) : _4782;
    uint _4909 = _1102 ? (((_1102 ? ((_4792 & 4294901760u) | ((((_4860 > 2139095040u) ? (((_4860 >> 13u) & 1023u) | 32256u) : ((_4860 < 947912704u) ? (_4879 + (((_4878 >> _4880) & 1u) & (uint((_4878 & ((1u << _4880) - 1u)) != 0u) | (_4879 & 1u)))) : ((_4860 == 2139095040u) ? 31744u : ((_4866 >= 31744u) ? 31744u : _4866)))) | ((_4852 >> 16u) & 32768u)) & 65535u)) : _4792) & 65535u) | _1050) : _4792;
    bool _4913 = _664 && (_925 ? false : (10.0f < _544));
    uint _4915 = _4913 ? (4294967294u + _1069) : _4906;
    uint _4917 = (int(_1079) < int(0u)) ? _1079 : 0u;
    uint _4919 = (int(_1079) > int(0u)) ? _1079 : 0u;
    uint _4921 = (int(_4919) < int(7u)) ? _4919 : 7u;
    uint _4926 = (int(_4915) < int(0u)) ? _4915 : 0u;
    uint _4928 = (int(_4915) > int(0u)) ? _4915 : 0u;
    uint _4930 = (int(_4928) < int(7u)) ? _4928 : 7u;
    uint _4933 = _4913 ? ((int(_4926) > int(_4930)) ? _4926 : _4930) : _4906;
    uint _4935 = _4913 ? ((_4913 ? ((int(_4917) > int(_4921)) ? _4917 : _4921) : _1074) << 3u) : _4803;
    uint _4937 = _4913 ? (_4935 + _4933) : _1074;
    // 0x2240-0x241c: eight reads of v5 at a lane of the wave's 8 x 8
    // (v_readlane at 8 clamp(v1 + dy, 0, 7) + clamp(v0 + dx, 0, 7)). v5 is not written in any lane
    // from before the first read to after the last, so each lane writes it once into its dword, one
    // barrier, and the lanes of the loops' EXEC read it.
    xch[_335] = _4852;
    xdep[_335] = abs(_923);
    GroupMemoryBarrierWithGroupSync();
    uint _4941 = _545;
    if (_4913)
    {
        _4941 = xch[_4937];
    }
    uint _4979 = _4913 ? (2u + _1069) : _1074;
    precise float _4981 = asfloat(_4941) + asfloat(_4852);
    uint _4985 = (int(_4979) < int(0u)) ? _4979 : 0u;
    uint _4987 = (int(_4979) > int(0u)) ? _4979 : 0u;
    uint _4989 = (int(_4987) < int(7u)) ? _4987 : 7u;
    uint _4992 = _4913 ? ((int(_4985) > int(_4989)) ? _4985 : _4989) : _1074;
    uint _4994 = _4913 ? (_4935 + _4992) : _4803;
    uint _4998 = _4941;
    if (_4913)
    {
        _4998 = xch[_4994];
    }
    uint _5035 = _4913 ? (2u + _1079) : _4803;
    precise float _5038 = asfloat(_4998) + asfloat(_4913 ? asuint(_4981) : _4909);
    uint _5042 = (int(_5035) < int(0u)) ? _5035 : 0u;
    uint _5044 = (int(_5035) > int(0u)) ? _5035 : 0u;
    uint _5046 = (int(_5044) < int(7u)) ? _5044 : 7u;
    uint _5049 = _4913 ? ((int(_5042) > int(_5046)) ? _5042 : _5046) : _4824;
    uint _5051 = (int(_1069) < int(0u)) ? _1069 : 0u;
    uint _5053 = (int(_1069) > int(0u)) ? _1069 : 0u;
    uint _5055 = (int(_5053) < int(7u)) ? _5053 : 7u;
    uint _5058 = _4913 ? ((int(_5051) > int(_5055)) ? _5051 : _5055) : _4803;
    uint _5060 = _4913 ? (_5049 << 3u) : _924;
    uint _5062 = _4913 ? (_5060 + _5058) : _4909;
    uint _5066 = _5049;
    if (_4913)
    {
        _5066 = xch[_5062];
    }
    uint _5103 = _4913 ? (4294967294u + _1079) : _4909;
    precise float _5106 = asfloat(_5066) + asfloat(_4913 ? asuint(_5038) : _4998);
    uint _5110 = (int(_5103) < int(0u)) ? _5103 : 0u;
    uint _5112 = (int(_5103) > int(0u)) ? _5103 : 0u;
    uint _5114 = (int(_5112) < int(7u)) ? _5112 : 7u;
    uint _5119 = _4913 ? ((_4913 ? ((int(_5110) > int(_5114)) ? _5110 : _5114) : _4909) << 3u) : _4909;
    uint _5121 = _4913 ? (_5119 + _5058) : _4803;
    uint _5125 = _5066;
    if (_4913)
    {
        _5125 = xch[_5121];
    }
    precise float _5163 = asfloat(_5125) + asfloat(_4913 ? asuint(_5106) : _4998);
    uint _5167 = _4913 ? (_5119 + _4933) : _4998;
    uint _5171 = _5125;
    if (_4913)
    {
        _5171 = xch[_5167];
    }
    precise float _5209 = asfloat(_5171) + asfloat(_4913 ? asuint(_5163) : _4803);
    uint _5213 = _4913 ? (_5060 + _4992) : _4998;
    uint _5217 = _5171;
    if (_4913)
    {
        _5217 = xch[_5213];
    }
    precise float _5255 = asfloat(_5217) + asfloat(_4913 ? asuint(_5209) : _4803);
    uint _5259 = _4913 ? (_5060 + _4933) : _1069;
    uint _5263 = _4933;
    if (_4913)
    {
        _5263 = xch[_5259];
    }
    precise float _5301 = asfloat(_5263) + asfloat(_4913 ? asuint(_5255) : _4803);
    uint _5303 = _4913 ? asuint(_5301) : _1069;
    uint _5305 = _4913 ? (_5119 + _4992) : _5263;
    uint _5309 = _5213;
    if (_4913)
    {
        _5309 = xch[_5305];
    }
    precise float _5347 = asfloat(_5309) + asfloat(_5303);
    uint _5349 = _4913 ? asuint(_5347) : _4852;
    precise float _5355 = 0.5f + asfloat(_1102 ? (_4850 ? _1074 : (_1102 ? asuint((_4837 || (_4843 == 0.0f)) ? 0.0f : _4844) : _4805)) : _4805);
    uint _5369 = _1102 ? ((_925 ? false : (0.0f == asfloat(_4824))) ? 0u : (_1102 ? uint(asfloat(_1102 ? asuint(_5355) : _5349)) : _5349)) : _5349;
    uint _5377 = ((_1102 ? ((3u < _5369) ? 3u : _5369) : _5349) << 6u) | (_1102 ? uint(asfloat(_1102 ? asuint(mad(63.0f, asfloat(_1102 ? asuint(sqrt(asfloat(_5349))) : _5303), 0.5f)) : _5303)) : _5303);
    // larp: the wide path (width above 10, class 0: _4913) as the PS5 build's filter takes it: the mean of the lane's
    // value and those of its eight lanes at dx, dy = +-2 whose linear depth is within 0.25% of its own (|1 - d/d0| < 0.0025),
    // divided by how many were taken. This build's console code adds the nine values with no test and no division and
    // stores the square root of the sum (over 63 once the sum passes 1: into the class bits); the plain store here then
    // saturated it to fully lit.
    float _lqwide = asfloat(_5349);
    if (_4913)
    {
        int _lqx = int(_335 & 7u);
        int _lqy = int(_335 >> 3u);
        float _lqd0 = abs(_923);
        float _lqr0 = (_lqd0 == 0.0f) ? 0.0f : (1.0f / _lqd0);
        float _lqs = asfloat(_4852);
        float _lqn = 1.0f;
        const int2 _lqo[8] = { int2(-2, 0), int2(2, 0), int2(0, 2), int2(0, -2), int2(-2, -2), int2(2, 2), int2(-2, 2), int2(2, -2) }; // the eight lanes the console code adds, in its order
        [unroll] for (int _lqk = 0; _lqk < 8; _lqk++)
        {
            uint _lqi = uint(clamp(_lqy + _lqo[_lqk].y, 0, 7) * 8 + clamp(_lqx + _lqo[_lqk].x, 0, 7));
            if (abs(1.0f - xdep[_lqi] * _lqr0) < 0.0025f)
            {
                _lqs += asfloat(xch[_lqi]);
                _lqn += 1.0f;
            }
        }
        _lqwide = _lqs / _lqn;
    }
    _5377 = ((1u & _175) == 1u) ? (17u * uint(mad(15.0f, saturate(_lqwide), 0.5f))) : ((uint(mad(63.0f, saturate(_lqwide), 0.5f)) << 2u) | ((3u < _5369) ? 3u : _5369)); // larp (PS5-faithful): round(63 v) << 2 | class (see the trace passes' _lqf): plain visibility to the light draws within 3/255, and the class kept for the next frame's history; round(15 v) in both nibbles with 4-wide tiles
    if (_1102)
    {
        heap_RWTexture2D_float4(min(tl_1_288, NULL_SLOT))[uint2(_1102 ? (_328 + _1078) : _328, _1102 ? (_1077 + _1079) : _5349)] = float4(asfloat(_1102 ? _5377 : _5303), asfloat(_1102 ? _5377 : _1079), asfloat(_1102 ? _5377 : _1078), asfloat(_1102 ? _5377 : _1077));
    }
}

[WaveSize(32)]
[numthreads(64, 1, 1)]
void main(SPIRV_Cross_Input stage_input)
{
    gl_WorkGroupID = stage_input.gl_WorkGroupID;
    gl_LocalInvocationIndex = stage_input.gl_LocalInvocationIndex;
    comp_main();
}
