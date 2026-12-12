// c07823591d4c66c0, compute (64 x 1 x 1). Offsets are the console program's.
//
// What it does, as its reads and writes show it. A group is one console wave of 64 lanes. It takes (s7 << 1) + (v0
// >> 2): two records a group, lanes with v0 < 4 the first, v0 >= 4 the second, of a buffer of 12-byte records
// (table 1 +0x100, buffer_load_dwordx2 idxen at 0xa4): word 0 a coarse cell (bits 0-13 x, 14-23 y) at which
// single-channel textures of table 1 (+0x20, +0x40, +0x60, +0xa0, +0xc0, +0xe0) are read, word 1 a tile in units
// of 8 pixels. Each lane is a pixel: x = (word1 << 3 & 0x7fff8) | ((v0 & 3) << 1), y = (word1 >> 16 << 3) + v1
// (0x9c-0xfc): a group is two tiles, each 4 lanes wide (every second column of 8) and 8 rows. The output, the
// RWTexture2D of table 1 +0x120, and the texture of table 1 +0x80 are atlases of such tiles: a lane's place is x =
// w ((c - 256) % n) | (v0 & 3) (0x658, 0x23f0), y = 8 ((c - 256) / n) + v1, c the cell's value at +0xc0, n the
// dword at +0x50 and w 8, or 4 where bit 0 of the dword at +0x88 is set (table 0 +0x1640's constants). A lane
// whose cell value at +0xa0 converts to 0 (0x5e0) stores at once (0x670): 6 bits round(63 sqrt(v)) and above them
// 2 bits min(round(k), 3), of its own value v and class k (from the cell's textures, or from the atlas at +0x80
// where c is above 255: 6 bits value, 2 bits class). Every other lane reads its pixel's normal (table 0 +0x1240,
// 12:12 octahedral in three unorm8 channels) and depth (table 0 +0xdc0), and takes eight taps at offsets rotated
// by an angle from a 3 x 3 pattern of nibbles (0x18476352) at its pixel plus the dwords at +0x5fc of table 0
// +0x300's constants. A tap reads the cell textures at its cell, and the atlas at +0x80 where that cell's c is
// above 255; it counts where the relative difference of its depth to the pixel's (with the dwords at +8 of table 1
// +0's constants) is below a bound made from the normal. The lane stores the weighted means of value and class the
// same way (0x242c). The lanes whose cell value at +0xa0 is above 10 and whose class is 0 (0x21b8, 0x21e8, 0x220c)
// store instead the square root of the sum of their value and the values of eight lanes of the wave at dx, dy =
// +-2 (below, "The eight reads"). The constants' names are not read; the arithmetic and the addresses are the
// console's.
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
// 0x220c): each gives a lane of that EXEC the v5 of lane 8 clamp(v1 + dy, 0, 7) + clamp(v0 + dx, 0, 7) (v_med3_i32
// .., 0, 7), the lane where the group's thread (v0 + dx, v1 + dy) runs:
//   0x2238-0x2250: dx, dy (-2, 0)
//   0x2278-0x2290: dx, dy (+2, 0)
//   0x22c0-0x22d8: dx, dy (0, +2)
//   0x2300-0x2318: dx, dy (0, -2)
//   0x2330-0x2348: dx, dy (-2, -2)
//   0x2360-0x2378: dx, dy (+2, +2)
//   0x2390-0x23a8: dx, dy (-2, +2)
//   0x23c0-0x23d8: dx, dy (+2, -2)
// added in that order to the lane's own v5 (0x225c, 0x229c, 0x22e4, 0x2320, 0x2350, 0x2380, 0x23b0, 0x23e0). A
// readlane reads the register whatever the lane's EXEC: of a lane outside the eight reads' EXEC its v5 as it
// stands, the result at 0x21d4 for a lane of the taps, and for a lane that stored at once the value of 0x650
// (v_add_lshl_u32 v5, v1, v8, 2: the byte address the ds_write at 0x668 writes to, an integer below 256 read as a
// float). v5 is written in no lane from 0x21d4 to the last read (first written again at 0x23e0), so every read
// sees the same values: here each thread writes its v5 (the translation's value of it, the same in every case
// above) into xch[lane], one barrier over the group, and the threads of the EXEC read their eight dwords. No
// barrier follows the reads: xch is not written again. The loops' indices are below 64 by the clamps; a thread
// outside the EXEC reads nothing. The translation's loops (a guard of 4096 passes each, six barriers a pass inside
// a loop whose back edge is taken per thread) are taken out with them.
//
// Lanes. The console lane is the thread's SV_GroupIndex (the group is one console wave of 64; v0 = lane % 8, v1 =
// (lane / 8) % 8, the translation's numbering of the console's ids). One barrier, the one above; nothing in the
// file depends on which threads form a host wave.
//
// Wave devices taken out, each with its reason:
// - the translation's count of host waves at the start (a group-shared add and a barrier): the group is one
//   console wave, whose lane is the thread's index;
// - the first-lane read at 0x134 (s76): of v_cvt_u32 (0x4f7ffffe rcp(cvt s)) of a scalar (s_buffer_load at +0x50
//   of table 0 +0x1640's constants), at the program's start with every lane in EXEC: each thread's own value;
// - the first-lane reads of the taps (v_readfirstlane_b32 s2, v32 at 0x854, 0xbb8, 0xf1c, 0x1280, 0x15e8, 0x1954,
//   0x1cbc), each with the translation's exchange of the two host waves (four barriers): v32 is v_rcp_f32 of s2,
//   an s_cselect of 15.0 or 255.0 on bit 0 of the dword at +0x88 of the same constants, written under the EXEC the
//   read runs under; each thread's own value, which the file reads only under the tap's flag (the lane in that
//   EXEC);
// - the barriers before the console's two group-shared writes (ds_write_b32 at 0x668 and 0x2200): each lane writes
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
// - the console's two group-shared writes (0x668, 0x2200) and their dwords go: the listing has no ds_read, no LDS
//   atomic and no other LDS access, and group memory does not outlive the group.
//
// Float forms: the translation's (v_mul_legacy_f32 as (a == 0 || b == 0) ? 0 : a * b, v_min/v_max with the select
// that orders -0 below +0, the clamp modifier as clamp, v_fma as mad; every float value precise), but two kinds,
// each equal for every operand:
// - a value times itself (x == 0 ? 0 : x * x, 16 of them) is x * x: +-0 gives +0 either way, an infinity +inf, a
//   NaN NaN;
// - max(x, x) under its select (0x41c v_max_f32 v18, -v17, -v17 clamp) is x: the select gives x for +-0, the max x
//   for any other x, a NaN included.
//
// Not established (the translation's, kept as it is):
// - every other bound of the translation's: the byte offsets' min(.., 2147483584) and wrap tests through the heap
//   views (the tile record's offset grows with the group; a constant view's e << 4), not bounded by the listing;
// - every other legacy multiply and min/max select (no operand shown finite and not NaN, or the sign of a zero
//   shown unread), precise;
// - the float mode of the adds of the eight reads: a lane that stored at once gives its neighbours a register that
//   is no float of the program's (0x650), which the host adds with its own denormal handling;
// - the 4 x F32 type of each typed view and the raw view of the tile records are the translation's.

#include "view_heap_layout.hlsli"

static uint _170;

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
groupshared float xdep[64]; // larp: each lane's linear depth (_924) beside its value, for the wide path's depth test (as the PS5 build's filter keeps them)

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
    uint _83 = 3u & _73;
    uint _84 = (((gl_WorkGroupID.x + _55.w) << 1u) + (_73 >> 2u)) * 12u;
    uint _99 = tl_1_256;
    uint _114 = ((_99 >> 31u) != 0u) ? (_99 << 4u) : view_shifts.Load(min(_99, 2097151u) << 2u);
    uint _115 = _84 + _114;
    uint _118 = min(_99, NULL_SLOT);
    uint _123 = min(((_115 < _114) ? _84 : _115), 2147483584u) >> 2u;
    uint _125 = heap_RWByteAddressBuffer(_118).Load<uint>(_123 * 4 + 0);
    uint _128 = heap_RWByteAddressBuffer(_118).Load<uint>((_123 + 1u) * 4 + 0);
    float2 _132 = asfloat(uint2(_125, _128));
    uint _134 = asuint(_132.x);
    uint _136 = asuint(_132.y);
    uint _138 = _55.x;
    // Each entry of table 0's list read once (the list does not change within a dispatch: larp-gpu
    // draw.rs, table_lists): tl_<table>_<byte offset of the descriptor>.
    uint tl_0_768 = table_lists.Load(((_138 + 768u) >> 5u) << 2u);
    uint tl_0_3520 = table_lists.Load(((_138 + 3520u) >> 5u) << 2u);
    uint tl_0_4672 = table_lists.Load(((_138 + 4672u) >> 5u) << 2u);
    uint tl_0_5696 = table_lists.Load(((_138 + 5696u) >> 5u) << 2u);
    uint _148 = tl_0_5696;
    bool _150 = (_148 >> 31u) != 0u;
    uint _154 = _150 ? (_148 << 4u) : 0u;
    uint _155 = min((_150 ? HEAP_VIEW_SLOT : _148), NULL_SLOT);
    uint _165 = asuint(asfloat(heap_ByteAddressBuffer(_155).Load<uint>((min((_154 + 80u), 2147483584u) >> 2u) * 4 + 0)));
    uint _178 = asuint(asfloat(uint3(_170, _170, heap_ByteAddressBuffer(_155).Load<uint>(((min((_154 + 128u), 2147483584u) >> 2u) + 2u) * 4 + 0))).z);
    uint _179 = _134 & 16383u;
    uint _183 = (_134 >> 14u) & 1023u;
    uint _207 = asuint(heap_Texture2D_float4(min(tl_1_96, NULL_SLOT)).Load(int3(uint2(_179, _183), 0u)).x);
    uint _227 = ((_136 << 3u) & 524280u) | (_83 << 1u);
    uint _229 = (((_136 >> 16u) & 65535u) << 3u) + _78;
    uint _246 = asuint(heap_Texture2D_float4(min(tl_1_192, NULL_SLOT)).Load(int3(uint2(_179, _183), 0u)).x);
    precise float _282 = 1.0f / float(_165);
    precise float _284 = 4294966784.0f * _282;
    uint _290 = uint((_282 == 0.0f) ? 0.0f : _284);
    bool _291 = 256u > _207;
    bool _294 = 1u == (1u & (asuint(heap_Texture2D_float4(min(tl_1_64, NULL_SLOT)).Load(int3(uint2(_179, _183), 0u)).x) >> 2u));
    uint _295 = 4294967040u + _246;
    uint _301 = (4u & (~(_178 << 2u))) + 4u;
    uint64_t _312 = uint64_t(_290 + uint((uint64_t(_290) * uint64_t((-_165) * _290)) >> 32ull));
    uint _315 = uint((uint64_t(_295) * _312) >> 32ull);
    uint _316 = _315 * _165;
    uint _318 = _295 - _316;
    bool _319 = _165 <= _318;
    uint _320 = _319 ? (1u + _315) : _315;
    uint _325 = (_165 <= (_319 ? (_318 - _165) : _318)) ? (1u + _320) : _320;
    uint _328 = _301 * (_295 - (_325 * _165));
    uint _329 = _325 << 3u;
    bool _330 = 4294967295u != _246;
    uint _336 = _76 & 63u;
    precise float _364 = 1.0f / asfloat(((1u & _178) == 1u) ? 1097859072u : 1132396544u);
    uint _365 = asuint(_364);
    float _367 = asfloat(_330 ? asuint(float(_246)) : _316);
    float _368 = asfloat(_330 ? _365 : 0u);
    precise float _369 = _367 * _368;
    uint _419;
    uint _420;
    uint _421;
    if (_330 ? (!(255u < _246)) : true)
    {
        _419 = _330 ? asuint(((_367 == 0.0f) || (_368 == 0.0f)) ? 0.0f : _369) : 0u;
        _420 = _246;
        _421 = _330 ? asuint(float(_330 ? asuint(heap_Texture2D_float4(min(tl_1_32, NULL_SLOT)).Load(int3(uint2(_179, _183), 0u)).x) : 0u)) : 0u;
    }
    else
    {
        uint _401 = asuint(heap_Texture2D_float4(min(tl_1_128, NULL_SLOT)).Load(int3(uint2(_328 | _83, _329 + _78), 0u)).x);
        float _406 = float((63u & _401) & 255u);
        precise float _410 = 0.01587301678955554962158203125f * _406;
        float _413 = (_406 == 0.0f) ? 0.0f : _410;
        precise float _415 = _413 * _413;
        _419 = asuint(_415);
        _420 = asuint(_413);
        _421 = asuint(float(((_401 >> 6u) & 3u) & 255u));
    }
    bool _422 = _291 && _294;
    uint _424 = asuint(float(_207));
    float _427 = asfloat(_422 ? _424 : _420);
    float _428 = asfloat(_422 ? _365 : _419);
    precise float _429 = _427 * _428;
    uint _445 = tl_0_768;
    bool _447 = (_445 >> 31u) != 0u;
    uint _450 = min((_447 ? HEAP_VIEW_SLOT : _445), NULL_SLOT);
    uint _460 = _447 ? (_445 << 4u) : view_shifts.Load(min(_445, 2097151u) << 2u);
    uint _461 = 1532u + _460;
    uint _471 = 1536u + _460;
    uint _483 = _422 ? asuint(float(asuint(heap_Texture2D_float4(min(tl_1_224, NULL_SLOT)).Load(int3(uint2(_179, _183), 0u)).x))) : _421;
    float _484 = asfloat(_483);
    uint _485 = uint(_484);
    float _487 = float(asuint(asfloat(heap_ByteAddressBuffer(_450).Load<uint>((min(((_461 < _460) ? 1532u : _461), 2147483584u) >> 2u) * 4 + 0))) + _227);
    precise float _488 = 0.3333333432674407958984375f * _487;
    float _491 = (_487 == 0.0f) ? 0.0f : _488;
    float _492 = frac(_491);
    float _494 = (_492 >= 1.0f) ? 0.999999940395355224609375f : _492;
    precise float _496 = (-0.0f) - _491;
    precise float _499 = (-0.0f) - _494;
    float _500 = (_491 >= _496) ? _494 : _499;
    precise float _502 = 3.0f * _500;
    float _506 = float(asuint(asfloat(heap_ByteAddressBuffer(_450).Load<uint>((min(((_471 < _460) ? 1536u : _471), 2147483584u) >> 2u) * 4 + 0))) + _229);
    precise float _507 = 0.3333333432674407958984375f * _506;
    float _509 = (_506 == 0.0f) ? 0.0f : _507;
    float _510 = frac(_509);
    float _512 = (_510 >= 1.0f) ? 0.999999940395355224609375f : _510;
    precise float _513 = (-0.0f) - _509;
    precise float _515 = (-0.0f) - _512;
    uint _519 = uint(int(mad(9.0f, (_509 >= _513) ? _512 : _515, (_500 == 0.0f) ? 0.0f : _502)));
    bool _520 = 0u != _519;
    float _538 = asfloat(_520 ? asuint(float((_520 ? ((407331666u >> ((_520 ? (28u & (_520 ? ((_519 << 2u) + 28u) : 1063675494u)) : 1063675494u) & 31u)) & 15u) : 1063675494u) & 255u)) : 1063675494u);
    precise float _539 = 0.100000001490116119384765625f * _538;
    float _545 = float(int(asuint(heap_Texture2D_float4(min(tl_1_160, NULL_SLOT)).Load(int3(uint2(_179, _183), 0u)).x)));
    uint _546 = asuint(_545);
    float _549 = mad(asfloat(_520 ? asuint((_538 == 0.0f) ? 0.0f : _539) : 1063675494u), 1.111111164093017578125f, 0.0555555559694766998291015625f);
    float4 _565 = heap_Texture2D_float4(min(tl_0_4672, NULL_SLOT)).Load(int3(uint2(_227, _229), 0u));
    float _567 = _565.y;
    float _568 = _565.z;
    float _569 = _565.w;
    uint _579 = tl_1_320;
    bool _581 = (_579 >> 31u) != 0u;
    uint _584 = _581 ? (_579 << 4u) : 0u;
    uint _585 = min((_581 ? HEAP_VIEW_SLOT : _579), NULL_SLOT);
    uint _589 = min((_584 + 128u), 2147483584u) >> 2u;
    float3 _599 = asfloat(uint3(heap_ByteAddressBuffer(_585).Load<uint>(_589 * 4 + 0), heap_ByteAddressBuffer(_585).Load<uint>((_589 + 1u) * 4 + 0), heap_ByteAddressBuffer(_585).Load<uint>((_589 + 2u) * 4 + 0)));
    float _601 = _599.y;
    uint _606 = min((_584 + 144u), 2147483584u) >> 2u;
    float3 _616 = asfloat(uint3(heap_ByteAddressBuffer(_585).Load<uint>(_606 * 4 + 0), heap_ByteAddressBuffer(_585).Load<uint>((_606 + 1u) * 4 + 0), heap_ByteAddressBuffer(_585).Load<uint>((_606 + 2u) * 4 + 0)));
    float _618 = _616.y;
    precise float _620 = 255.0f * _567;
    precise float _624 = 255.0f * _568;
    precise float _627 = 255.0f * _569;
    uint _634 = (uint((_568 == 0.0f) ? 0.0f : _624) << 8u) | uint((_567 == 0.0f) ? 0.0f : _620);
    float _643 = mad(0.0004884005174972116947174072265625f, float(4095u & _634), -1.0f);
    float _646 = mad(0.0004884005174972116947174072265625f, float((((uint((_569 == 0.0f) ? 0.0f : _627) << 16u) | _634) >> 12u) & 4095u), -1.0f);
    precise float _648 = 1.0f - abs(_643);
    precise float _651 = _648 - abs(_646);
    precise float _652 = (-0.0f) - _651;
    float _659 = clamp(_652, 0.0f, 1.0f);
    precise float _660 = (-0.0f) - _659;
    precise float _663 = ((0.0f <= _646) ? _660 : _659) + _646;
    bool _665 = 0u == _485;
    precise float _666 = _663 * _663;
    bool _667 = _663 == 0.0f;
    precise float _669 = ((0.0f <= _643) ? _660 : _659) + _643;
    precise float _670 = 0.636619746685028076171875f * _545;
    float _673 = (_545 == 0.0f) ? 0.0f : _670;
    float _676 = rsqrt(mad(_651, _651, mad(_669, _669, _666)));
    precise float _677 = _663 * _676;
    bool _678 = _676 == 0.0f;
    float _680 = (_667 || _678) ? 0.0f : _677;
    precise float _681 = _669 * _676;
    float _684 = ((_669 == 0.0f) || _678) ? 0.0f : _681;
    precise float _685 = _676 * _651;
    float _688 = (_678 || (_651 == 0.0f)) ? 0.0f : _685;
    precise float _689 = _601 * _680;
    bool _691 = _680 == 0.0f;
    precise float _694 = _618 * _680;
    float _702 = abs(mad(_599.z, _688, mad(_599.x, _684, ((_601 == 0.0f) || _691) ? 0.0f : _689)));
    precise float _703 = 1.0f - _702;
    float _704 = abs(mad(_616.z, _688, mad(_616.x, _684, ((_618 == 0.0f) || _691) ? 0.0f : _694)));
    precise float _705 = 1.0f - _704;
    precise float _706 = _702 * _702;
    bool _707 = _702 == 0.0f;
    float _708 = _706;
    precise float _712 = _704 * _704;
    bool _713 = _704 == 0.0f;
    float _714 = _712;
    float _716 = sqrt(_703);
    precise float _717 = 0.0187292993068695068359375f * _702;
    precise float _722 = 0.0187292993068695068359375f * _704;
    float _725 = sqrt(_705);
    precise float _726 = (-0.0f) - (_707 ? 0.0f : _717);
    float _727 = mad(_726, _708, mad(0.074261002242565155029296875f, _708, mad(-0.212114393711090087890625f, _702, 1.570728778839111328125f)));
    precise float _728 = (-0.0f) - (_713 ? 0.0f : _722);
    float _729 = mad(_728, _714, mad(0.074261002242565155029296875f, _714, mad(-0.212114393711090087890625f, _704, 1.570728778839111328125f)));
    precise float _730 = _673 * _716;
    bool _731 = _673 == 0.0f;
    float _734 = (_731 || (_716 == 0.0f)) ? 0.0f : _730;
    precise float _735 = 0.15915493667125701904296875f * _549;
    precise float _739 = _673 * _725;
    float _742 = (_731 || (_725 == 0.0f)) ? 0.0f : _739;
    precise float _743 = _734 * _727;
    precise float _748 = (-0.0f) - _734;
    precise float _751 = _742 * _729;
    precise float _756 = (-0.0f) - _742;
    float _758 = mad(0.25f, mad(_727, _748, _545), ((_734 == 0.0f) || (_727 == 0.0f)) ? 0.0f : _743);
    uint _760 = asuint(_758);
    precise float _761 = (-0.0f) - trunc((_549 == 0.0f) ? 0.0f : _735);
    float _762 = mad(_549, 0.15915493667125701904296875f, _761);
    float _763 = mad(0.25f, mad(_729, _756, _545), ((_742 == 0.0f) || (_729 == 0.0f)) ? 0.0f : _751);
    uint _764 = asuint(_763);
    precise float _766 = _762 - round(_762);
    float _768 = (_762 == 0.0f) ? _762 : _766;
    precise float _769 = _768 * 6.283185482025146484375f;
    float _772 = abs(_768);
    float _774 = (_772 == 0.25f) ? 0.0f : cos(_769);
    uint _775 = asuint(_774);
    float _782 = (((_760 | _764) & 2147483647u) == 0u) ? asfloat(_760 & _764) : max(_758, _763);
    float _787 = (_772 == 0.5f) ? 0.0f : sin(_769);
    uint _788 = asuint(_787);
    float _789 = float(_485);
    uint _790 = asuint(_789);
    bool _791 = 3.0f < _782;
    bool _793 = _665 ? false : (!_791);
    precise float _795 = _758 * _758;
    bool _796 = _758 == 0.0f;
    uint _798 = asuint(_795);
    precise float _800 = _763 * _763;
    bool _801 = _763 == 0.0f;
    uint _803 = asuint(_800);
    float _806 = asfloat(_793 ? _798 : _485);
    precise float _807 = (-1.082021236419677734375f) * _806;
    float _813 = asfloat(_793 ? _803 : 1065353216u);
    precise float _814 = (-1.082021236419677734375f) * _813;
    precise float _828 = 1.0f - asfloat(_793 ? asuint(exp2(asfloat(_793 ? asuint((_806 == 0.0f) ? 0.0f : _807) : _485))) : _485);
    uint _830 = _793 ? asuint(_828) : _485;
    precise float _832 = 1.0f - asfloat(_793 ? asuint(exp2(asfloat(_793 ? asuint((_813 == 0.0f) ? 0.0f : _814) : 1065353216u))) : 1065353216u);
    uint _834 = _793 ? asuint(_832) : 1065353216u;
    float _849 = asfloat(_793 ? asuint(((_834 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_834))) : 1065353216u);
    float _850 = asfloat(_793 ? asuint(((_830 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_830))) : _485);
    precise float _851 = _849 * _850;
    uint _857 = _793 ? asuint(((_849 == 0.0f) || (_850 == 0.0f)) ? 0.0f : _851) : 1065353216u;
    float4 _871 = heap_Texture2D_float4(min(tl_0_3520, NULL_SLOT)).Load(int3(uint2(_227, _229), 0u));
    float _873 = _871.x;
    uint _874 = asuint(_873);
    uint _882 = tl_1_0;
    bool _884 = (_882 >> 31u) != 0u;
    uint _887 = min((_884 ? HEAP_VIEW_SLOT : _882), NULL_SLOT);
    uint _897 = _884 ? (_882 << 4u) : view_shifts.Load(min(_882, 2097151u) << 2u);
    uint _898 = 8u + _897;
    uint _906 = 12u + _897;
    uint _914 = uint(_545);
    precise float _915 = asfloat(heap_ByteAddressBuffer(_887).Load<uint>((min(((_906 < _897) ? 12u : _906), 2147483584u) >> 2u) * 4 + 0)) + 1.0f;
    precise float _916 = _915 - _873;
    precise float _917 = 1.0f / _916;
    float _918 = abs(asfloat(heap_ByteAddressBuffer(_887).Load<uint>((min(((_898 < _897) ? 8u : _898), 2147483584u) >> 2u) * 4 + 0)));
    float _919 = abs(_917);
    precise float _920 = _918 * _919;
    bool _921 = _918 == 0.0f;
    float _924 = (_921 || (_919 == 0.0f)) ? 0.0f : _920;
    uint _925 = asuint(_924);
    bool _926 = 0u == _914;
    bool _928 = _291 && (_294 && _926);
    uint _929 = _928 ? _424 : _227;
    uint _930 = _928 ? _365 : _229;
    float _931 = asfloat(_929);
    float _932 = asfloat(_930);
    precise float _933 = _931 * _932;
    uint _939 = _928 ? asuint(((_931 == 0.0f) || (_932 == 0.0f)) ? 0.0f : _933) : (_422 ? asuint(((_427 == 0.0f) || (_428 == 0.0f)) ? 0.0f : _429) : _419);
    precise float _944 = 0.5f + _484;
    uint _952 = _939 & 2147483647u;
    uint _953 = _952 - 939524096u;
    uint _960 = ((_953 + 4095u) + ((_953 >> 13u) & 1u)) >> 13u;
    uint _967 = _952 >> 23u;
    uint _969 = 126u - _967;
    uint _972 = (_969 > 31u) ? 31u : _969;
    uint _978 = (_967 == 0u) ? 0u : ((_952 & 8388607u) | 8388608u);
    uint _979 = _978 >> _972;
    uint _980 = _972 - 1u;
    uint _1009 = _925 & 2147483647u;
    uint _1010 = _1009 - 939524096u;
    uint _1015 = ((_1010 + 4095u) + ((_1010 >> 13u) & 1u)) >> 13u;
    uint _1020 = _1009 >> 23u;
    uint _1021 = 126u - _1020;
    uint _1023 = (_1021 > 31u) ? 31u : _1021;
    uint _1027 = (_1020 == 0u) ? 0u : ((_1009 & 8388607u) | 8388608u);
    uint _1028 = _1027 >> _1023;
    uint _1029 = _1023 - 1u;
    uint _1051 = ((((_1009 > 2139095040u) ? (((_1009 >> 13u) & 1023u) | 32256u) : ((_1009 < 947912704u) ? (_1028 + (((_1027 >> _1029) & 1u) & (uint((_1027 & ((1u << _1029) - 1u)) != 0u) | (_1028 & 1u)))) : ((_1009 == 2139095040u) ? 31744u : ((_1015 >= 31744u) ? 31744u : _1015)))) | ((_925 >> 16u) & 32768u)) & 65535u) << 16u;
    uint _1053 = _926 ? (((_926 ? ((_939 & 4294901760u) | ((((_952 > 2139095040u) ? (((_952 >> 13u) & 1023u) | 32256u) : ((_952 < 947912704u) ? (_979 + (((_978 >> _980) & 1u) & (uint((_978 & ((1u << _980) - 1u)) != 0u) | (_979 & 1u)))) : ((_952 == 2139095040u) ? 31744u : ((_960 >= 31744u) ? 31744u : _960)))) | ((_939 >> 16u) & 32768u)) & 65535u)) : _939) & 65535u) | _1051) : _939;
    uint _1055 = _926 ? (_329 + _78) : _179;
    uint _1058 = _926 ? uint(asfloat(_926 ? asuint(_944) : _929)) : _929;
    uint _1066 = _926 ? ((3u < _1058) ? 3u : _1058) : _929;
    uint _1071 = (_1066 << 6u) | (_926 ? uint(asfloat(_926 ? asuint(mad(63.0f, asfloat(_926 ? asuint(sqrt(asfloat(_939))) : _930), 0.5f)) : _930)) : _930);
    _1071 = ((1u & _178) == 1u) ? (17u * uint(mad(15.0f, saturate(asfloat(_939)), 0.5f))) : ((uint(mad(63.0f, saturate(asfloat(_939)), 0.5f)) << 2u) | ((3u < _1066) ? 3u : _1066)); // larp (PS5-faithful): round(63 v) << 2 | class (see the trace passes' _lqf): plain visibility to the light draws within 3/255, and the class kept for the next frame's history; round(15 v) in both nibbles with 4-wide tiles
    uint _1072 = _926 ? _1071 : _73;
    uint _1075 = _926 ? ((_78 + (_926 ? (_73 << 3u) : _483)) << 2u) : _930;
    uint _1077 = _926 ? (_328 | _83) : _483;
    uint _1078 = _926 ? _1071 : _329;
    uint _1079 = _926 ? _1071 : _83;
    uint _1080 = _926 ? _1071 : _78;
    if (_926)
    {
        heap_RWTexture2D_float4(min(tl_1_288, NULL_SLOT))[uint2(_1077, _1055)] = float4(asfloat(_1072), asfloat(_1080), asfloat(_1079), asfloat(_1078));
    }
    bool _1103 = !_926;
    float _1104 = asfloat(_857);
    float _1105 = asfloat(_1053);
    precise float _1106 = _1104 * _1105;
    bool _1107 = _1104 == 0.0f;
    uint _1112 = _1103 ? asuint((_1107 || (_1105 == 0.0f)) ? 0.0f : _1106) : _914;
    float _1113 = asfloat(_1077);
    precise float _1114 = _1104 * _1113;
    uint _1119 = _1103 ? asuint((_1107 || (_1113 == 0.0f)) ? 0.0f : _1114) : _207;
    precise float _1120 = 0.000624999986030161380767822265625f * _782;
    bool _1127 = _665 ? _1103 : (_791 && _1103);
    precise float _1128 = 0.313111007213592529296875f * _774;
    bool _1130 = _774 == 0.0f;
    precise float _1134 = 0.10134445130825042724609375f * _774;
    precise float _1144 = (-0.0f) - asfloat(_1127 ? asuint(_1130 ? 0.0f : _1134) : 0u);
    float _1148 = asfloat(_1127 ? asuint(mad(0.10134445130825042724609375f, _787, asfloat(_1127 ? asuint(_1130 ? 0.0f : _1128) : _874))) : _874);
    precise float _1149 = _758 * _1148;
    float _1155 = asfloat(_1127 ? asuint(mad(0.313111007213592529296875f, _787, _1144)) : 0u);
    precise float _1156 = _763 * _1155;
    uint _1162 = _1127 ? 1061509495u : _874;
    uint _1169 = _1127 ? uint(int(asfloat(_1127 ? asuint((_801 || (_1155 == 0.0f)) ? 0.0f : _1156) : 0u))) : 0u;
    uint _1170 = _1127 ? 1051230278u : 0u;
    bool _1173 = _665 ? false : (_791 ? false : _1103);
    uint _1176 = _1173 ? 4294967294u : (_1127 ? uint(int(asfloat(_1127 ? asuint((_796 || (_1148 == 0.0f)) ? 0.0f : _1149) : 0u))) : 0u);
    float _1178 = asfloat(_1173 ? _798 : _1162);
    precise float _1179 = (-1.082021236419677734375f) * _1178;
    float _1184 = asfloat(_1173 ? _803 : _1170);
    precise float _1185 = (-1.082021236419677734375f) * _1184;
    precise float _1199 = 0.0497870743274688720703125f - asfloat(_1173 ? asuint(exp2(asfloat(_1173 ? asuint((_1178 == 0.0f) ? 0.0f : _1179) : _1162))) : _1162);
    uint _1202 = _1173 ? asuint(_1199) : _1162;
    precise float _1204 = 1.0f - asfloat(_1173 ? asuint(exp2(asfloat(_1173 ? asuint((_1184 == 0.0f) ? 0.0f : _1185) : _1170))) : _1170);
    uint _1206 = _1173 ? asuint(_1204) : _1170;
    uint _1221 = _1173 ? 1065353216u : _1170;
    float _1222 = asfloat(_1173 ? asuint(((_1206 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_1206))) : _1169);
    float _1223 = asfloat(_1173 ? asuint(((_1202 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_1202))) : _1162);
    precise float _1224 = _1222 * _1223;
    uint _1230 = _1173 ? asuint(((_1222 == 0.0f) || (_1223 == 0.0f)) ? 0.0f : _1224) : _1162;
    uint _1231 = _1173 ? 0u : _1169;
    uint _1233 = _1103 ? (_1176 + _1079) : 0u;
    uint _1235 = _1103 ? (_1231 + _1080) : 0u;
    bool _1236 = int(7u) < int(_1233);
    bool _1238 = _926 ? false : _1236;
    uint _1245 = _1238 ? (_1233 + (_1238 ? ((_1238 ? uint(int(_1233) >> int(31u)) : 0u) >> 29u) : 0u)) : 0u;
    uint _1248 = _1238 ? (4294967288u & _1245) : 0u;
    uint _1252 = _1238 ? (_1233 - _1248) : _1233;
    uint _1255 = (_926 ? false : (!_1236)) ? 0u : (_1238 ? uint(int(_1245) >> int(3u)) : 0u);
    bool _1258 = _926 ? false : (_1236 ? false : (int(0u) > int(_1252)));
    uint _1260 = _1258 ? (1u + _1252) : _1252;
    uint _1266 = _1258 ? (_1260 + (_1258 ? ((_1258 ? uint(int(_1260) >> int(31u)) : _1255) >> 29u) : _1255)) : _1255;
    uint _1268 = _1258 ? (4294967288u & _1266) : _1248;
    uint _1274 = _1258 ? (4294967295u + (_1258 ? uint(int(_1266) >> int(3u)) : _1255)) : _1255;
    uint _1276 = _1258 ? (7u + (_1258 ? (_1260 - _1268) : _1252)) : _1252;
    bool _1277 = int(7u) < int(_1235);
    bool _1278 = _926 ? false : _1277;
    uint _1284 = _1278 ? (_1235 + (_1278 ? ((_1278 ? uint(int(_1235) >> int(31u)) : _1268) >> 29u) : _1268)) : _1268;
    uint _1286 = _1278 ? (4294967288u & _1284) : 0u;
    uint _1290 = _1278 ? (_1235 - _1286) : _1235;
    uint _1293 = (_926 ? false : (!_1277)) ? 0u : (_1278 ? uint(int(_1284) >> int(3u)) : _1268);
    bool _1296 = _926 ? false : (_1277 ? false : (int(0u) > int(_1290)));
    uint _1298 = _1296 ? (1u + _1290) : _1290;
    uint _1304 = _1296 ? (_1298 + (_1296 ? ((_1296 ? uint(int(_1298) >> int(31u)) : _1293) >> 29u) : _1293)) : _1293;
    uint _1306 = _1296 ? (4294967288u & _1304) : _1286;
    uint _1312 = _1296 ? (4294967295u + (_1296 ? uint(int(_1304) >> int(3u)) : _1293)) : _1293;
    uint _1314 = _1296 ? (7u + (_1296 ? (_1298 - _1306) : _1290)) : _1290;
    uint _1316 = _1103 ? (_1274 + _1055) : _1274;
    uint _1318 = _1103 ? (_1312 + _183) : _1312;
    uint _1319 = _1103 ? 0u : _1306;
    uint _1320 = _1103 ? _1053 : 0u;
    uint _1333 = _1103 ? asuint(heap_Texture2D_float4(min(tl_1_192, NULL_SLOT)).Load(int3(uint2(_1316, _1318), 0u)).x) : 0u;
    bool _1334 = 4294967295u != _1333;
    bool _1335 = _926 ? false : _1334;
    uint _1349 = _1335 ? _365 : _1320;
    float _1383 = asfloat(_1349);
    float _1384 = asfloat(_1335 ? asuint(float(_1333)) : _1320);
    precise float _1385 = _1383 * _1384;
    bool _1395 = 255u < _1333;
    uint _1456;
    uint _1457;
    uint _1458;
    uint _1459;
    uint _1460;
    if (_926 || (_1334 ? (!_1395) : true))
    {
        _1456 = _1276;
        _1457 = _1314;
        _1458 = _1335 ? asuint(float(_1335 ? asuint(heap_Texture2D_float4(min(tl_1_32, NULL_SLOT)).Load(int3(uint2(_1316, _1318), 0u)).x) : _1319)) : _1319;
        _1459 = _1335 ? asuint(((_1383 == 0.0f) || (_1384 == 0.0f)) ? 0.0f : _1385) : _1320;
        _1460 = _1333;
    }
    else
    {
        uint _1399 = 4294967040u + _1333;
        uint _1403 = uint((uint64_t(_1399) * _312) >> 32ull);
        uint _1406 = _1399 - (_1403 * _165);
        bool _1409 = _1334 && (_1395 && (_165 <= _1406));
        uint _1410 = _1409 ? (1u + _1403) : _1403;
        uint _1417 = (_1334 && (_1395 && (_165 <= (_1409 ? (_1406 - _165) : _1406)))) ? (1u + _1410) : _1410;
        uint _1418 = _1417 * _165;
        uint _1439 = asuint(heap_Texture2D_float4(min(tl_1_128, NULL_SLOT)).Load(int3(uint2((_301 * (_1399 - _1418)) + _1276, (_1417 << 3u) + _1314), 0u)).x);
        uint _1442 = (_1439 >> 6u) & 3u;
        float _1444 = float((63u & _1439) & 255u);
        precise float _1448 = 0.01587301678955554962158203125f * _1444;
        float _1450 = (_1444 == 0.0f) ? 0.0f : _1448;
        precise float _1452 = _1450 * _1450;
        _1456 = _1442;
        _1457 = asuint(_1450);
        _1458 = asuint(float(_1442 & 255u));
        _1459 = asuint(_1452);
        _1460 = _1418;
    }
    uint _1464 = _1103 ? (_1231 + _1075) : _1231;
    float _1465 = asfloat(_1221);
    float _1466 = asfloat(_1103 ? asuint((_782 == 0.0f) ? 0.0f : _1120) : asuint(_782));
    precise float _1467 = _1465 * _1466;
    bool _1469 = _1466 == 0.0f;
    uint _1473 = _1103 ? asuint(((_1465 == 0.0f) || _1469) ? 0.0f : _1467) : _1221;
    precise float _1488 = _915 - asfloat(_1103 ? asuint(heap_Texture2D_float4(min(tl_0_3520, NULL_SLOT)).Load(int3(uint2(_1103 ? (_1176 + _1066) : _1176, _1464), 0u)).x) : _1176);
    precise float _1492 = 1.0f / asfloat(_1103 ? asuint(_1488) : _1176);
    float _1496 = abs(asfloat(_1103 ? asuint(_1492) : _1176));
    precise float _1497 = _918 * _1496;
    precise float _1504 = 1.0f / asfloat(_1103 ? asuint((_921 || (_1496 == 0.0f)) ? 0.0f : _1497) : _1176);
    precise float _1507 = (-0.0f) - _924;
    uint _1511 = _1103 ? asuint(mad(_1507, asfloat(_1103 ? asuint(_1504) : _1176), 1.0f)) : _1176;
    bool _1515 = abs(asfloat(_1511)) < asfloat(_1473);
    bool _1516 = _926 ? false : _1515;
    uint _1542 = _1516 ? asuint(heap_Texture2D_float4(min(tl_1_96, NULL_SLOT)).Load(int3(uint2(_1316, _1318), 0u)).x) : _1511;
    uint _1555 = _1516 ? asuint(heap_Texture2D_float4(min(tl_1_224, NULL_SLOT)).Load(int3(uint2(_1316, _1318), 0u)).x) : _1464;
    bool _1556 = (1u < _485) || _793;
    uint _1558 = _1516 ? (_1556 ? _1230 : 1065353216u) : _1230;
    float _1559 = asfloat(_1558);
    precise float _1560 = _1559 + _1104;
    uint _1562 = _1516 ? asuint(_1560) : _857;
    uint _1567 = _1516 ? asuint(float(_1542)) : _1456;
    float _1575 = asfloat(_1567);
    precise float _1576 = 0.0039215688593685626983642578125f * _1575;
    bool _1584 = _926 ? false : (_1515 && ((256u > _1542) && (1u == (_1516 ? (1u & (_1516 ? ((_1516 ? asuint(heap_Texture2D_float4(min(tl_1_64, NULL_SLOT)).Load(int3(uint2(_1316, _1318), 0u)).x) : _1473) >> 2u) : _1473)) : _1473))));
    uint _1586 = _1516 ? (_1584 ? (_1516 ? asuint(float(_1555)) : _1511) : _1458) : _1511;
    uint _1588 = _1516 ? (_1584 ? (_1516 ? asuint((_1575 == 0.0f) ? 0.0f : _1576) : _1473) : _1459) : _1473;
    float _1589 = asfloat(_1586);
    uint _1593 = _1516 ? asuint(mad(_1589, _1559, asfloat(_1119))) : _1119;
    uint _1598 = _1516 ? asuint(mad(asfloat(_1588), _1559, asfloat(_1112))) : _1112;
    uint _1600 = _1586 | _790;
    uint _1606 = _1516 ? asuint(((_1600 & 2147483647u) == 0u) ? asfloat(_1600) : min(_1589, _789)) : _790;
    precise float _1607 = 0.049870558083057403564453125f * _787;
    bool _1609 = _787 == 0.0f;
    precise float _1613 = (-0.60394322872161865234375f) * _787;
    precise float _1619 = (-0.0f) - asfloat(_1127 ? asuint(_1609 ? 0.0f : _1607) : _1558);
    float _1627 = asfloat(_1127 ? asuint(mad(-0.60394322872161865234375f, _774, _1619)) : _1558);
    precise float _1628 = _758 * _1627;
    float _1634 = asfloat(_1127 ? asuint(mad(0.049870558083057403564453125f, _774, asfloat(_1127 ? asuint(_1609 ? 0.0f : _1613) : _1588))) : _1588);
    precise float _1635 = _763 * _1634;
    uint _1641 = _1127 ? 1056763324u : _1558;
    uint _1648 = _1127 ? uint(int(asfloat(_1127 ? asuint((_801 || (_1634 == 0.0f)) ? 0.0f : _1635) : _1588))) : _1555;
    uint _1649 = _1127 ? 1058742972u : _1588;
    uint _1653 = _1173 ? 2u : (_1127 ? uint(int(asfloat(_1127 ? asuint((_796 || (_1627 == 0.0f)) ? 0.0f : _1628) : _1586))) : _1586);
    float _1654 = asfloat(_1173 ? _798 : _1641);
    precise float _1655 = (-1.082021236419677734375f) * _1654;
    float _1660 = asfloat(_1173 ? _803 : _1649);
    precise float _1661 = (-1.082021236419677734375f) * _1660;
    precise float _1675 = 0.0497870743274688720703125f - asfloat(_1173 ? asuint(exp2(asfloat(_1173 ? asuint((_1654 == 0.0f) ? 0.0f : _1655) : _1641))) : _1641);
    uint _1677 = _1173 ? asuint(_1675) : _1641;
    precise float _1679 = 1.0f - asfloat(_1173 ? asuint(exp2(asfloat(_1173 ? asuint((_1660 == 0.0f) ? 0.0f : _1661) : _1649))) : _1649);
    uint _1681 = _1173 ? asuint(_1679) : _1649;
    uint _1696 = _1173 ? 1065353216u : _1649;
    float _1697 = asfloat(_1173 ? asuint(((_1681 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_1681))) : _1648);
    float _1698 = asfloat(_1173 ? asuint(((_1677 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_1677))) : _1641);
    precise float _1699 = _1697 * _1698;
    uint _1705 = _1173 ? asuint(((_1697 == 0.0f) || (_1698 == 0.0f)) ? 0.0f : _1699) : _1641;
    uint _1706 = _1173 ? 0u : _1648;
    uint _1708 = _1103 ? (_1653 + _1079) : _1567;
    uint _1710 = _1103 ? (_1706 + _1080) : _1457;
    bool _1711 = int(7u) < int(_1708);
    bool _1712 = _926 ? false : _1711;
    uint _1718 = _1712 ? (_1708 + (_1712 ? ((_1712 ? uint(int(_1708) >> int(31u)) : _1316) >> 29u) : _1316)) : _1316;
    uint _1720 = _1712 ? (4294967288u & _1718) : _1318;
    uint _1724 = _1712 ? (_1708 - _1720) : _1708;
    uint _1727 = (_926 ? false : (!_1711)) ? 0u : (_1712 ? uint(int(_1718) >> int(3u)) : _1316);
    bool _1730 = _926 ? false : (_1711 ? false : (int(0u) > int(_1724)));
    uint _1732 = _1730 ? (1u + _1724) : _1724;
    uint _1738 = _1730 ? (_1732 + (_1730 ? ((_1730 ? uint(int(_1732) >> int(31u)) : _1727) >> 29u) : _1727)) : _1727;
    uint _1740 = _1730 ? (4294967288u & _1738) : _1720;
    uint _1746 = _1730 ? (4294967295u + (_1730 ? uint(int(_1738) >> int(3u)) : _1727)) : _1727;
    uint _1748 = _1730 ? (7u + (_1730 ? (_1732 - _1740) : _1724)) : _1724;
    bool _1749 = int(7u) < int(_1710);
    bool _1750 = _926 ? false : _1749;
    uint _1756 = _1750 ? (_1710 + (_1750 ? ((_1750 ? uint(int(_1710) >> int(31u)) : _1740) >> 29u) : _1740)) : _1740;
    uint _1758 = _1750 ? (4294967288u & _1756) : _1458;
    uint _1762 = _1750 ? (_1710 - _1758) : _1710;
    uint _1765 = (_926 ? false : (!_1749)) ? 0u : (_1750 ? uint(int(_1756) >> int(3u)) : _1740);
    bool _1768 = _926 ? false : (_1749 ? false : (int(0u) > int(_1762)));
    uint _1770 = _1768 ? (1u + _1762) : _1762;
    uint _1776 = _1768 ? (_1770 + (_1768 ? ((_1768 ? uint(int(_1770) >> int(31u)) : _1765) >> 29u) : _1765)) : _1765;
    uint _1778 = _1768 ? (4294967288u & _1776) : _1758;
    uint _1784 = _1768 ? (4294967295u + (_1768 ? uint(int(_1776) >> int(3u)) : _1765)) : _1765;
    uint _1786 = _1768 ? (7u + (_1768 ? (_1770 - _1778) : _1762)) : _1762;
    uint _1788 = _1103 ? (_1746 + _1055) : _1746;
    uint _1790 = _1103 ? (_1784 + _183) : _1784;
    uint _1791 = _1103 ? 0u : _1778;
    uint _1792 = _1103 ? _1053 : _1459;
    uint _1805 = _1103 ? asuint(heap_Texture2D_float4(min(tl_1_192, NULL_SLOT)).Load(int3(uint2(_1788, _1790), 0u)).x) : _1460;
    bool _1806 = 4294967295u != _1805;
    bool _1807 = _926 ? false : _1806;
    uint _1821 = _1807 ? _365 : _1792;
    float _1849 = asfloat(_1821);
    float _1850 = asfloat(_1807 ? asuint(float(_1805)) : _1792);
    precise float _1851 = _1849 * _1850;
    bool _1861 = 255u < _1805;
    uint _1922;
    uint _1923;
    uint _1924;
    uint _1925;
    uint _1926;
    if (_926 || (_1806 ? (!_1861) : true))
    {
        _1922 = _1748;
        _1923 = _1786;
        _1924 = _1807 ? asuint(float(_1807 ? asuint(heap_Texture2D_float4(min(tl_1_32, NULL_SLOT)).Load(int3(uint2(_1788, _1790), 0u)).x) : _1791)) : _1791;
        _1925 = _1807 ? asuint(((_1849 == 0.0f) || (_1850 == 0.0f)) ? 0.0f : _1851) : _1792;
        _1926 = _1805;
    }
    else
    {
        uint _1865 = 4294967040u + _1805;
        uint _1869 = uint((uint64_t(_1865) * _312) >> 32ull);
        uint _1872 = _1865 - (_1869 * _165);
        bool _1875 = _1806 && (_1861 && (_165 <= _1872));
        uint _1876 = _1875 ? (1u + _1869) : _1869;
        uint _1883 = (_1806 && (_1861 && (_165 <= (_1875 ? (_1872 - _165) : _1872)))) ? (1u + _1876) : _1876;
        uint _1884 = _1883 * _165;
        uint _1905 = asuint(heap_Texture2D_float4(min(tl_1_128, NULL_SLOT)).Load(int3(uint2((_301 * (_1865 - _1884)) + _1748, (_1883 << 3u) + _1786), 0u)).x);
        uint _1908 = (_1905 >> 6u) & 3u;
        float _1910 = float((63u & _1905) & 255u);
        precise float _1914 = 0.01587301678955554962158203125f * _1910;
        float _1916 = (_1910 == 0.0f) ? 0.0f : _1914;
        precise float _1918 = _1916 * _1916;
        _1922 = _1908;
        _1923 = asuint(_1916);
        _1924 = asuint(float(_1908 & 255u));
        _1925 = asuint(_1918);
        _1926 = _1884;
    }
    uint _1930 = _1103 ? (_1706 + _1075) : _1706;
    float _1931 = asfloat(_1696);
    precise float _1932 = _1931 * _1466;
    uint _1937 = _1103 ? asuint(((_1931 == 0.0f) || _1469) ? 0.0f : _1932) : _1696;
    precise float _1952 = _915 - asfloat(_1103 ? asuint(heap_Texture2D_float4(min(tl_0_3520, NULL_SLOT)).Load(int3(uint2(_1103 ? (_1653 + _1066) : _1653, _1930), 0u)).x) : _1653);
    precise float _1956 = 1.0f / asfloat(_1103 ? asuint(_1952) : _1653);
    float _1960 = abs(asfloat(_1103 ? asuint(_1956) : _1653));
    precise float _1961 = _918 * _1960;
    precise float _1968 = 1.0f / asfloat(_1103 ? asuint((_921 || (_1960 == 0.0f)) ? 0.0f : _1961) : _1653);
    uint _1974 = _1103 ? asuint(mad(_1507, asfloat(_1103 ? asuint(_1968) : _1653), 1.0f)) : _1653;
    bool _1978 = abs(asfloat(_1974)) < asfloat(_1937);
    bool _1979 = _926 ? false : _1978;
    uint _2005 = _1979 ? asuint(heap_Texture2D_float4(min(tl_1_96, NULL_SLOT)).Load(int3(uint2(_1788, _1790), 0u)).x) : _1974;
    uint _2018 = _1979 ? asuint(heap_Texture2D_float4(min(tl_1_224, NULL_SLOT)).Load(int3(uint2(_1788, _1790), 0u)).x) : _1930;
    uint _2020 = _1979 ? (_1556 ? _1705 : 1065353216u) : _1705;
    float _2021 = asfloat(_2020);
    precise float _2023 = _2021 + asfloat(_1562);
    uint _2025 = _1979 ? asuint(_2023) : _1562;
    uint _2030 = _1979 ? asuint(float(_2005)) : _1922;
    float _2038 = asfloat(_2030);
    precise float _2039 = 0.0039215688593685626983642578125f * _2038;
    bool _2046 = _926 ? false : (_1978 && ((256u > _2005) && (1u == (_1979 ? (1u & (_1979 ? ((_1979 ? asuint(heap_Texture2D_float4(min(tl_1_64, NULL_SLOT)).Load(int3(uint2(_1788, _1790), 0u)).x) : _1937) >> 2u) : _1937)) : _1937))));
    uint _2048 = _1979 ? (_2046 ? (_1979 ? asuint(float(_2018)) : _1974) : _1924) : _1974;
    uint _2050 = _1979 ? (_2046 ? (_1979 ? asuint((_2038 == 0.0f) ? 0.0f : _2039) : _1937) : _1925) : _1937;
    float _2051 = asfloat(_2048);
    uint _2055 = _1979 ? asuint(mad(_2051, _2021, asfloat(_1593))) : _1593;
    uint _2060 = _1979 ? asuint(mad(asfloat(_2050), _2021, asfloat(_1598))) : _1598;
    uint _2063 = _2048 | _1606;
    uint _2069 = _1979 ? asuint(((_2063 & 2147483647u) == 0u) ? asfloat(_2063) : min(_2051, asfloat(_1606))) : _1606;
    precise float _2070 = 0.52641427516937255859375f * _787;
    precise float _2075 = 0.52641427516937255859375f * _774;
    precise float _2080 = (-0.0f) - asfloat(_1127 ? asuint(_1609 ? 0.0f : _2070) : _2020);
    float _2089 = asfloat(_1127 ? asuint(mad(0.8396389484405517578125f, _774, _2080)) : _2020);
    precise float _2090 = _758 * _2089;
    float _2096 = asfloat(_1127 ? asuint(mad(0.8396389484405517578125f, _787, asfloat(_1127 ? asuint(_1130 ? 0.0f : _2075) : _2050))) : _2050);
    precise float _2097 = _763 * _2096;
    uint _2103 = _1127 ? 1038038256u : _2020;
    uint _2110 = _1127 ? uint(int(asfloat(_1127 ? asuint((_801 || (_2096 == 0.0f)) ? 0.0f : _2097) : _2050))) : _2018;
    uint _2111 = _1127 ? 1065202428u : _2050;
    uint _2115 = _1173 ? 0u : (_1127 ? uint(int(asfloat(_1127 ? asuint((_796 || (_2089 == 0.0f)) ? 0.0f : _2090) : _2048))) : _2048);
    float _2116 = asfloat(_1173 ? _798 : _2103);
    precise float _2117 = (-1.082021236419677734375f) * _2116;
    float _2122 = asfloat(_1173 ? _803 : _2111);
    precise float _2123 = (-1.082021236419677734375f) * _2122;
    precise float _2137 = 1.0f - asfloat(_1173 ? asuint(exp2(asfloat(_1173 ? asuint((_2116 == 0.0f) ? 0.0f : _2117) : _2103))) : _2103);
    uint _2139 = _1173 ? asuint(_2137) : _2103;
    precise float _2141 = 0.0497870743274688720703125f - asfloat(_1173 ? asuint(exp2(asfloat(_1173 ? asuint((_2122 == 0.0f) ? 0.0f : _2123) : _2111))) : _2111);
    uint _2143 = _1173 ? asuint(_2141) : _2111;
    uint _2158 = _1173 ? 1065353216u : _2111;
    float _2159 = asfloat(_1173 ? asuint(((_2143 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_2143))) : _2110);
    float _2160 = asfloat(_1173 ? asuint(((_2139 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_2139))) : _2103);
    precise float _2161 = _2159 * _2160;
    uint _2167 = _1173 ? asuint(((_2159 == 0.0f) || (_2160 == 0.0f)) ? 0.0f : _2161) : _2103;
    uint _2168 = _1173 ? 4294967294u : _2110;
    uint _2170 = _1103 ? (_2115 + _1079) : _2030;
    uint _2172 = _1103 ? (_2168 + _1080) : _1923;
    bool _2173 = int(7u) < int(_2170);
    bool _2174 = _926 ? false : _2173;
    uint _2180 = _2174 ? (_2170 + (_2174 ? ((_2174 ? uint(int(_2170) >> int(31u)) : _1788) >> 29u) : _1788)) : _1788;
    uint _2182 = _2174 ? (4294967288u & _2180) : _1790;
    uint _2186 = _2174 ? (_2170 - _2182) : _2170;
    uint _2189 = (_926 ? false : (!_2173)) ? 0u : (_2174 ? uint(int(_2180) >> int(3u)) : _1788);
    bool _2192 = _926 ? false : (_2173 ? false : (int(0u) > int(_2186)));
    uint _2194 = _2192 ? (1u + _2186) : _2186;
    uint _2200 = _2192 ? (_2194 + (_2192 ? ((_2192 ? uint(int(_2194) >> int(31u)) : _2189) >> 29u) : _2189)) : _2189;
    uint _2202 = _2192 ? (4294967288u & _2200) : _2182;
    uint _2208 = _2192 ? (4294967295u + (_2192 ? uint(int(_2200) >> int(3u)) : _2189)) : _2189;
    uint _2210 = _2192 ? (7u + (_2192 ? (_2194 - _2202) : _2186)) : _2186;
    bool _2211 = int(7u) < int(_2172);
    bool _2212 = _926 ? false : _2211;
    uint _2218 = _2212 ? (_2172 + (_2212 ? ((_2212 ? uint(int(_2172) >> int(31u)) : _2202) >> 29u) : _2202)) : _2202;
    uint _2220 = _2212 ? (4294967288u & _2218) : _1924;
    uint _2224 = _2212 ? (_2172 - _2220) : _2172;
    uint _2227 = (_926 ? false : (!_2211)) ? 0u : (_2212 ? uint(int(_2218) >> int(3u)) : _2202);
    bool _2230 = _926 ? false : (_2211 ? false : (int(0u) > int(_2224)));
    uint _2232 = _2230 ? (1u + _2224) : _2224;
    uint _2238 = _2230 ? (_2232 + (_2230 ? ((_2230 ? uint(int(_2232) >> int(31u)) : _2227) >> 29u) : _2227)) : _2227;
    uint _2240 = _2230 ? (4294967288u & _2238) : _2220;
    uint _2246 = _2230 ? (4294967295u + (_2230 ? uint(int(_2238) >> int(3u)) : _2227)) : _2227;
    uint _2248 = _2230 ? (7u + (_2230 ? (_2232 - _2240) : _2224)) : _2224;
    uint _2250 = _1103 ? (_2208 + _1055) : _2208;
    uint _2252 = _1103 ? (_2246 + _183) : _2246;
    uint _2253 = _1103 ? 0u : _2240;
    uint _2254 = _1103 ? _1053 : _1925;
    uint _2267 = _1103 ? asuint(heap_Texture2D_float4(min(tl_1_192, NULL_SLOT)).Load(int3(uint2(_2250, _2252), 0u)).x) : _1926;
    bool _2268 = 4294967295u != _2267;
    bool _2269 = _926 ? false : _2268;
    uint _2283 = _2269 ? _365 : _2254;
    float _2311 = asfloat(_2283);
    float _2312 = asfloat(_2269 ? asuint(float(_2267)) : _2254);
    precise float _2313 = _2311 * _2312;
    bool _2323 = 255u < _2267;
    uint _2384;
    uint _2385;
    uint _2386;
    uint _2387;
    uint _2388;
    if (_926 || (_2268 ? (!_2323) : true))
    {
        _2384 = _2210;
        _2385 = _2248;
        _2386 = _2269 ? asuint(float(_2269 ? asuint(heap_Texture2D_float4(min(tl_1_32, NULL_SLOT)).Load(int3(uint2(_2250, _2252), 0u)).x) : _2253)) : _2253;
        _2387 = _2269 ? asuint(((_2311 == 0.0f) || (_2312 == 0.0f)) ? 0.0f : _2313) : _2254;
        _2388 = _2267;
    }
    else
    {
        uint _2327 = 4294967040u + _2267;
        uint _2331 = uint((uint64_t(_2327) * _312) >> 32ull);
        uint _2334 = _2327 - (_2331 * _165);
        bool _2337 = _2268 && (_2323 && (_165 <= _2334));
        uint _2338 = _2337 ? (1u + _2331) : _2331;
        uint _2345 = (_2268 && (_2323 && (_165 <= (_2337 ? (_2334 - _165) : _2334)))) ? (1u + _2338) : _2338;
        uint _2346 = _2345 * _165;
        uint _2367 = asuint(heap_Texture2D_float4(min(tl_1_128, NULL_SLOT)).Load(int3(uint2((_301 * (_2327 - _2346)) + _2210, (_2345 << 3u) + _2248), 0u)).x);
        uint _2370 = (_2367 >> 6u) & 3u;
        float _2372 = float((63u & _2367) & 255u);
        precise float _2376 = 0.01587301678955554962158203125f * _2372;
        float _2378 = (_2372 == 0.0f) ? 0.0f : _2376;
        precise float _2380 = _2378 * _2378;
        _2384 = _2370;
        _2385 = asuint(_2378);
        _2386 = asuint(float(_2370 & 255u));
        _2387 = asuint(_2380);
        _2388 = _2346;
    }
    uint _2392 = _1103 ? (_2168 + _1075) : _2168;
    float _2393 = asfloat(_2158);
    precise float _2394 = _2393 * _1466;
    uint _2399 = _1103 ? asuint(((_2393 == 0.0f) || _1469) ? 0.0f : _2394) : _2158;
    precise float _2414 = _915 - asfloat(_1103 ? asuint(heap_Texture2D_float4(min(tl_0_3520, NULL_SLOT)).Load(int3(uint2(_1103 ? (_2115 + _1066) : _2115, _2392), 0u)).x) : _2115);
    precise float _2418 = 1.0f / asfloat(_1103 ? asuint(_2414) : _2115);
    float _2422 = abs(asfloat(_1103 ? asuint(_2418) : _2115));
    precise float _2423 = _918 * _2422;
    precise float _2430 = 1.0f / asfloat(_1103 ? asuint((_921 || (_2422 == 0.0f)) ? 0.0f : _2423) : _2115);
    uint _2436 = _1103 ? asuint(mad(_1507, asfloat(_1103 ? asuint(_2430) : _2115), 1.0f)) : _2115;
    bool _2440 = abs(asfloat(_2436)) < asfloat(_2399);
    bool _2441 = _926 ? false : _2440;
    uint _2467 = _2441 ? asuint(heap_Texture2D_float4(min(tl_1_96, NULL_SLOT)).Load(int3(uint2(_2250, _2252), 0u)).x) : _2436;
    uint _2480 = _2441 ? asuint(heap_Texture2D_float4(min(tl_1_224, NULL_SLOT)).Load(int3(uint2(_2250, _2252), 0u)).x) : _2392;
    uint _2482 = _2441 ? (_1556 ? _2167 : 1065353216u) : _2167;
    float _2483 = asfloat(_2482);
    precise float _2485 = _2483 + asfloat(_2025);
    uint _2487 = _2441 ? asuint(_2485) : _2025;
    uint _2492 = _2441 ? asuint(float(_2467)) : _2384;
    float _2500 = asfloat(_2492);
    precise float _2501 = 0.0039215688593685626983642578125f * _2500;
    bool _2508 = _926 ? false : (_2440 && ((256u > _2467) && (1u == (_2441 ? (1u & (_2441 ? ((_2441 ? asuint(heap_Texture2D_float4(min(tl_1_64, NULL_SLOT)).Load(int3(uint2(_2250, _2252), 0u)).x) : _2399) >> 2u) : _2399)) : _2399))));
    uint _2510 = _2441 ? (_2508 ? (_2441 ? asuint(float(_2480)) : _2436) : _2386) : _2436;
    uint _2512 = _2441 ? (_2508 ? (_2441 ? asuint((_2500 == 0.0f) ? 0.0f : _2501) : _2399) : _2387) : _2399;
    float _2513 = asfloat(_2510);
    uint _2517 = _2441 ? asuint(mad(_2513, _2483, asfloat(_2055))) : _2055;
    uint _2522 = _2441 ? asuint(mad(asfloat(_2512), _2483, asfloat(_2060))) : _2060;
    uint _2525 = _2510 | _2069;
    uint _2531 = _2441 ? asuint(((_2525 & 2147483647u) == 0u) ? asfloat(_2525) : min(_2513, asfloat(_2069))) : _2069;
    precise float _2532 = 0.4471255838871002197265625f * _774;
    precise float _2537 = 0.875667273998260498046875f * _774;
    precise float _2547 = (-0.0f) - asfloat(_1127 ? asuint(_1130 ? 0.0f : _2537) : _2512);
    float _2551 = asfloat(_1127 ? asuint(mad(0.875667273998260498046875f, _787, asfloat(_1127 ? asuint(_1130 ? 0.0f : _2532) : _2482))) : _2482);
    precise float _2552 = _758 * _2551;
    float _2558 = asfloat(_1127 ? asuint(mad(0.4471255838871002197265625f, _787, _2547)) : _2512);
    precise float _2559 = _763 * _2558;
    uint _2565 = _1127 ? 1039084608u : _2482;
    uint _2572 = _1127 ? uint(int(asfloat(_1127 ? asuint((_801 || (_2558 == 0.0f)) ? 0.0f : _2559) : _2512))) : _2480;
    uint _2573 = _1127 ? 1065071634u : _2512;
    uint _2577 = _1173 ? 0u : (_1127 ? uint(int(asfloat(_1127 ? asuint((_796 || (_2551 == 0.0f)) ? 0.0f : _2552) : _2510))) : _2510);
    float _2578 = asfloat(_1173 ? _798 : _2565);
    precise float _2579 = (-1.082021236419677734375f) * _2578;
    float _2584 = asfloat(_1173 ? _803 : _2573);
    precise float _2585 = (-1.082021236419677734375f) * _2584;
    precise float _2599 = 1.0f - asfloat(_1173 ? asuint(exp2(asfloat(_1173 ? asuint((_2578 == 0.0f) ? 0.0f : _2579) : _2565))) : _2565);
    uint _2601 = _1173 ? asuint(_2599) : _2565;
    precise float _2603 = 0.0497870743274688720703125f - asfloat(_1173 ? asuint(exp2(asfloat(_1173 ? asuint((_2584 == 0.0f) ? 0.0f : _2585) : _2573))) : _2573);
    uint _2605 = _1173 ? asuint(_2603) : _2573;
    uint _2620 = _1173 ? 1065353216u : _2573;
    float _2621 = asfloat(_1173 ? asuint(((_2605 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_2605))) : _2572);
    float _2622 = asfloat(_1173 ? asuint(((_2601 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_2601))) : _2565);
    precise float _2623 = _2621 * _2622;
    uint _2629 = _1173 ? asuint(((_2621 == 0.0f) || (_2622 == 0.0f)) ? 0.0f : _2623) : _2565;
    uint _2630 = _1173 ? 2u : _2572;
    uint _2632 = _1103 ? (_2577 + _1079) : _2492;
    uint _2634 = _1103 ? (_2630 + _1080) : _2385;
    bool _2635 = int(7u) < int(_2632);
    bool _2636 = _926 ? false : _2635;
    uint _2642 = _2636 ? (_2632 + (_2636 ? ((_2636 ? uint(int(_2632) >> int(31u)) : _2250) >> 29u) : _2250)) : _2250;
    uint _2644 = _2636 ? (4294967288u & _2642) : _2252;
    uint _2648 = _2636 ? (_2632 - _2644) : _2632;
    uint _2651 = (_926 ? false : (!_2635)) ? 0u : (_2636 ? uint(int(_2642) >> int(3u)) : _2250);
    bool _2654 = _926 ? false : (_2635 ? false : (int(0u) > int(_2648)));
    uint _2656 = _2654 ? (1u + _2648) : _2648;
    uint _2662 = _2654 ? (_2656 + (_2654 ? ((_2654 ? uint(int(_2656) >> int(31u)) : _2651) >> 29u) : _2651)) : _2651;
    uint _2664 = _2654 ? (4294967288u & _2662) : _2644;
    uint _2670 = _2654 ? (4294967295u + (_2654 ? uint(int(_2662) >> int(3u)) : _2651)) : _2651;
    uint _2672 = _2654 ? (7u + (_2654 ? (_2656 - _2664) : _2648)) : _2648;
    bool _2673 = int(7u) < int(_2634);
    bool _2674 = _926 ? false : _2673;
    uint _2680 = _2674 ? (_2634 + (_2674 ? ((_2674 ? uint(int(_2634) >> int(31u)) : _2664) >> 29u) : _2664)) : _2664;
    uint _2682 = _2674 ? (4294967288u & _2680) : _2386;
    uint _2686 = _2674 ? (_2634 - _2682) : _2634;
    uint _2689 = (_926 ? false : (!_2673)) ? 0u : (_2674 ? uint(int(_2680) >> int(3u)) : _2664);
    bool _2692 = _926 ? false : (_2673 ? false : (int(0u) > int(_2686)));
    uint _2694 = _2692 ? (1u + _2686) : _2686;
    uint _2700 = _2692 ? (_2694 + (_2692 ? ((_2692 ? uint(int(_2694) >> int(31u)) : _2689) >> 29u) : _2689)) : _2689;
    uint _2702 = _2692 ? (4294967288u & _2700) : _2682;
    uint _2708 = _2692 ? (4294967295u + (_2692 ? uint(int(_2700) >> int(3u)) : _2689)) : _2689;
    uint _2710 = _2692 ? (7u + (_2692 ? (_2694 - _2702) : _2686)) : _2686;
    uint _2712 = _1103 ? (_2670 + _1055) : _2670;
    uint _2714 = _1103 ? (_2708 + _183) : _2708;
    uint _2715 = _1103 ? 0u : _2702;
    uint _2716 = _1103 ? _1053 : _2387;
    uint _2729 = _1103 ? asuint(heap_Texture2D_float4(min(tl_1_192, NULL_SLOT)).Load(int3(uint2(_2712, _2714), 0u)).x) : _2388;
    bool _2730 = 4294967295u != _2729;
    bool _2731 = _926 ? false : _2730;
    uint _2745 = _2731 ? _365 : _2716;
    float _2773 = asfloat(_2745);
    float _2774 = asfloat(_2731 ? asuint(float(_2729)) : _2716);
    precise float _2775 = _2773 * _2774;
    bool _2785 = 255u < _2729;
    uint _2846;
    uint _2847;
    uint _2848;
    uint _2849;
    uint _2850;
    if (_926 || (_2730 ? (!_2785) : true))
    {
        _2846 = _2672;
        _2847 = _2710;
        _2848 = _2731 ? asuint(float(_2731 ? asuint(heap_Texture2D_float4(min(tl_1_32, NULL_SLOT)).Load(int3(uint2(_2712, _2714), 0u)).x) : _2715)) : _2715;
        _2849 = _2731 ? asuint(((_2773 == 0.0f) || (_2774 == 0.0f)) ? 0.0f : _2775) : _2716;
        _2850 = _2729;
    }
    else
    {
        uint _2789 = 4294967040u + _2729;
        uint _2793 = uint((uint64_t(_2789) * _312) >> 32ull);
        uint _2796 = _2789 - (_2793 * _165);
        bool _2799 = _2730 && (_2785 && (_165 <= _2796));
        uint _2800 = _2799 ? (1u + _2793) : _2793;
        uint _2807 = (_2730 && (_2785 && (_165 <= (_2799 ? (_2796 - _165) : _2796)))) ? (1u + _2800) : _2800;
        uint _2808 = _2807 * _165;
        uint _2829 = asuint(heap_Texture2D_float4(min(tl_1_128, NULL_SLOT)).Load(int3(uint2((_301 * (_2789 - _2808)) + _2672, (_2807 << 3u) + _2710), 0u)).x);
        uint _2832 = (_2829 >> 6u) & 3u;
        float _2834 = float((63u & _2829) & 255u);
        precise float _2838 = 0.01587301678955554962158203125f * _2834;
        float _2840 = (_2834 == 0.0f) ? 0.0f : _2838;
        precise float _2842 = _2840 * _2840;
        _2846 = _2832;
        _2847 = asuint(_2840);
        _2848 = asuint(float(_2832 & 255u));
        _2849 = asuint(_2842);
        _2850 = _2808;
    }
    uint _2854 = _1103 ? (_2630 + _1075) : _2630;
    float _2855 = asfloat(_2620);
    precise float _2856 = _2855 * _1466;
    uint _2861 = _1103 ? asuint(((_2855 == 0.0f) || _1469) ? 0.0f : _2856) : _2620;
    precise float _2876 = _915 - asfloat(_1103 ? asuint(heap_Texture2D_float4(min(tl_0_3520, NULL_SLOT)).Load(int3(uint2(_1103 ? (_2577 + _1066) : _2577, _2854), 0u)).x) : _2577);
    precise float _2880 = 1.0f / asfloat(_1103 ? asuint(_2876) : _2577);
    float _2884 = abs(asfloat(_1103 ? asuint(_2880) : _2577));
    precise float _2885 = _918 * _2884;
    precise float _2892 = 1.0f / asfloat(_1103 ? asuint((_921 || (_2884 == 0.0f)) ? 0.0f : _2885) : _2577);
    uint _2898 = _1103 ? asuint(mad(_1507, asfloat(_1103 ? asuint(_2892) : _2577), 1.0f)) : _2577;
    bool _2902 = abs(asfloat(_2898)) < asfloat(_2861);
    bool _2903 = _926 ? false : _2902;
    uint _2929 = _2903 ? asuint(heap_Texture2D_float4(min(tl_1_96, NULL_SLOT)).Load(int3(uint2(_2712, _2714), 0u)).x) : _2898;
    uint _2942 = _2903 ? asuint(heap_Texture2D_float4(min(tl_1_224, NULL_SLOT)).Load(int3(uint2(_2712, _2714), 0u)).x) : _2854;
    uint _2944 = _2903 ? (_1556 ? _2629 : 1065353216u) : _2629;
    float _2945 = asfloat(_2944);
    precise float _2947 = _2945 + asfloat(_2487);
    uint _2949 = _2903 ? asuint(_2947) : _2487;
    uint _2954 = _2903 ? asuint(float(_2929)) : _2846;
    float _2962 = asfloat(_2954);
    precise float _2963 = 0.0039215688593685626983642578125f * _2962;
    bool _2970 = _926 ? false : (_2902 && ((256u > _2929) && (1u == (_2903 ? (1u & (_2903 ? ((_2903 ? asuint(heap_Texture2D_float4(min(tl_1_64, NULL_SLOT)).Load(int3(uint2(_2712, _2714), 0u)).x) : _2861) >> 2u) : _2861)) : _2861))));
    uint _2972 = _2903 ? (_2970 ? (_2903 ? asuint(float(_2942)) : _2898) : _2848) : _2898;
    uint _2974 = _2903 ? (_2970 ? (_2903 ? asuint((_2962 == 0.0f) ? 0.0f : _2963) : _2861) : _2849) : _2861;
    float _2975 = asfloat(_2972);
    uint _2979 = _2903 ? asuint(mad(_2975, _2945, asfloat(_2517))) : _2517;
    uint _2984 = _2903 ? asuint(mad(asfloat(_2974), _2945, asfloat(_2522))) : _2522;
    uint _2987 = _2972 | _2531;
    uint _2993 = _2903 ? asuint(((_2987 & 2147483647u) == 0u) ? asfloat(_2987) : min(_2975, asfloat(_2531))) : _2531;
    precise float _2994 = 0.79643714427947998046875f * _787;
    precise float _2999 = (-0.02762223966419696807861328125f) * _787;
    precise float _3005 = (-0.0f) - asfloat(_1127 ? asuint(_1609 ? 0.0f : _2994) : _2944);
    float _3013 = asfloat(_1127 ? asuint(mad(-0.02762223966419696807861328125f, _774, _3005)) : _2944);
    precise float _3014 = _758 * _3013;
    float _3020 = asfloat(_1127 ? asuint(mad(0.79643714427947998046875f, _774, asfloat(_1127 ? asuint(_1609 ? 0.0f : _2999) : _2974))) : _2974);
    precise float _3021 = _763 * _3020;
    uint _3027 = _1127 ? 1050357204u : _2944;
    uint _3031 = _1127 ? uint(int(asfloat(_1127 ? asuint((_796 || (_3013 == 0.0f)) ? 0.0f : _3014) : _2972))) : _2942;
    uint _3035 = _1127 ? 1061946032u : _2974;
    uint _3039 = _1173 ? 4294967295u : (_1127 ? uint(int(asfloat(_1127 ? asuint((_801 || (_3020 == 0.0f)) ? 0.0f : _3021) : _2974))) : _2972);
    float _3040 = asfloat(_1173 ? _798 : _3027);
    precise float _3041 = (-1.082021236419677734375f) * _3040;
    float _3046 = asfloat(_1173 ? _803 : _3035);
    precise float _3047 = (-1.082021236419677734375f) * _3046;
    precise float _3061 = 0.4723665714263916015625f - asfloat(_1173 ? asuint(exp2(asfloat(_1173 ? asuint((_3040 == 0.0f) ? 0.0f : _3041) : _3027))) : _3027);
    uint _3064 = _1173 ? asuint(_3061) : _3027;
    precise float _3066 = 0.4723665714263916015625f - asfloat(_1173 ? asuint(exp2(asfloat(_1173 ? asuint((_3046 == 0.0f) ? 0.0f : _3047) : _3035))) : _3035);
    uint _3068 = _1173 ? asuint(_3066) : _3035;
    uint _3083 = _1173 ? 1065353216u : _3035;
    float _3084 = asfloat(_1173 ? asuint(((_3068 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_3068))) : _3031);
    float _3085 = asfloat(_1173 ? asuint(((_3064 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_3064))) : _3027);
    precise float _3086 = _3084 * _3085;
    uint _3092 = _1173 ? asuint(((_3084 == 0.0f) || (_3085 == 0.0f)) ? 0.0f : _3086) : _3027;
    uint _3093 = _1173 ? 4294967295u : _3031;
    uint _3095 = _1103 ? (_3093 + _1079) : _2954;
    uint _3097 = _1103 ? (_3039 + _1080) : _2847;
    bool _3098 = int(7u) < int(_3095);
    bool _3099 = _926 ? false : _3098;
    uint _3105 = _3099 ? (_3095 + (_3099 ? ((_3099 ? uint(int(_3095) >> int(31u)) : _2712) >> 29u) : _2712)) : _2712;
    uint _3107 = _3099 ? (4294967288u & _3105) : _2714;
    uint _3111 = _3099 ? (_3095 - _3107) : _3095;
    uint _3114 = (_926 ? false : (!_3098)) ? 0u : (_3099 ? uint(int(_3105) >> int(3u)) : _2712);
    bool _3117 = _926 ? false : (_3098 ? false : (int(0u) > int(_3111)));
    uint _3119 = _3117 ? (1u + _3111) : _3111;
    uint _3125 = _3117 ? (_3119 + (_3117 ? ((_3117 ? uint(int(_3119) >> int(31u)) : _3114) >> 29u) : _3114)) : _3114;
    uint _3127 = _3117 ? (4294967288u & _3125) : _3107;
    uint _3133 = _3117 ? (4294967295u + (_3117 ? uint(int(_3125) >> int(3u)) : _3114)) : _3114;
    uint _3135 = _3117 ? (7u + (_3117 ? (_3119 - _3127) : _3111)) : _3111;
    bool _3136 = int(7u) < int(_3097);
    bool _3137 = _926 ? false : _3136;
    uint _3143 = _3137 ? (_3097 + (_3137 ? ((_3137 ? uint(int(_3097) >> int(31u)) : _3127) >> 29u) : _3127)) : _3127;
    uint _3145 = _3137 ? (4294967288u & _3143) : _2848;
    uint _3149 = _3137 ? (_3097 - _3145) : _3097;
    uint _3152 = (_926 ? false : (!_3136)) ? 0u : (_3137 ? uint(int(_3143) >> int(3u)) : _3127);
    bool _3155 = _926 ? false : (_3136 ? false : (int(0u) > int(_3149)));
    uint _3157 = _3155 ? (1u + _3149) : _3149;
    uint _3163 = _3155 ? (_3157 + (_3155 ? ((_3155 ? uint(int(_3157) >> int(31u)) : _3152) >> 29u) : _3152)) : _3152;
    uint _3165 = _3155 ? (4294967288u & _3163) : _3145;
    uint _3171 = _3155 ? (4294967295u + (_3155 ? uint(int(_3163) >> int(3u)) : _3152)) : _3152;
    uint _3173 = _3155 ? (7u + (_3155 ? (_3157 - _3165) : _3149)) : _3149;
    uint _3175 = _1103 ? (_3133 + _1055) : _3133;
    uint _3177 = _1103 ? (_3171 + _183) : _3171;
    uint _3178 = _1103 ? 0u : _3165;
    uint _3179 = _1103 ? _1053 : _2849;
    uint _3192 = _1103 ? asuint(heap_Texture2D_float4(min(tl_1_192, NULL_SLOT)).Load(int3(uint2(_3175, _3177), 0u)).x) : _2850;
    bool _3193 = 4294967295u != _3192;
    bool _3194 = _926 ? false : _3193;
    uint _3208 = _3194 ? _365 : _3179;
    float _3236 = asfloat(_3208);
    float _3237 = asfloat(_3194 ? asuint(float(_3192)) : _3179);
    precise float _3238 = _3236 * _3237;
    bool _3248 = 255u < _3192;
    uint _3309;
    uint _3310;
    uint _3311;
    uint _3312;
    uint _3313;
    if (_926 || (_3193 ? (!_3248) : true))
    {
        _3309 = _3135;
        _3310 = _3173;
        _3311 = _3194 ? asuint(float(_3194 ? asuint(heap_Texture2D_float4(min(tl_1_32, NULL_SLOT)).Load(int3(uint2(_3175, _3177), 0u)).x) : _3178)) : _3178;
        _3312 = _3194 ? asuint(((_3236 == 0.0f) || (_3237 == 0.0f)) ? 0.0f : _3238) : _3179;
        _3313 = _3192;
    }
    else
    {
        uint _3252 = 4294967040u + _3192;
        uint _3256 = uint((uint64_t(_3252) * _312) >> 32ull);
        uint _3259 = _3252 - (_3256 * _165);
        bool _3262 = _3193 && (_3248 && (_165 <= _3259));
        uint _3263 = _3262 ? (1u + _3256) : _3256;
        uint _3270 = (_3193 && (_3248 && (_165 <= (_3262 ? (_3259 - _165) : _3259)))) ? (1u + _3263) : _3263;
        uint _3271 = _3270 * _165;
        uint _3292 = asuint(heap_Texture2D_float4(min(tl_1_128, NULL_SLOT)).Load(int3(uint2((_301 * (_3252 - _3271)) + _3135, (_3270 << 3u) + _3173), 0u)).x);
        uint _3295 = (_3292 >> 6u) & 3u;
        float _3297 = float((63u & _3292) & 255u);
        precise float _3301 = 0.01587301678955554962158203125f * _3297;
        float _3303 = (_3297 == 0.0f) ? 0.0f : _3301;
        precise float _3305 = _3303 * _3303;
        _3309 = _3295;
        _3310 = asuint(_3303);
        _3311 = asuint(float(_3295 & 255u));
        _3312 = asuint(_3305);
        _3313 = _3271;
    }
    uint _3315 = _1103 ? (_3093 + _1066) : _3093;
    float _3318 = asfloat(_3083);
    precise float _3319 = _3318 * _1466;
    uint _3324 = _1103 ? asuint(((_3318 == 0.0f) || _1469) ? 0.0f : _3319) : _3083;
    precise float _3339 = _915 - asfloat(_1103 ? asuint(heap_Texture2D_float4(min(tl_0_3520, NULL_SLOT)).Load(int3(uint2(_3315, _1103 ? (_3039 + _1075) : _3039), 0u)).x) : _3039);
    precise float _3343 = 1.0f / asfloat(_1103 ? asuint(_3339) : _3039);
    float _3347 = abs(asfloat(_1103 ? asuint(_3343) : _3039));
    precise float _3348 = _918 * _3347;
    precise float _3355 = 1.0f / asfloat(_1103 ? asuint((_921 || (_3347 == 0.0f)) ? 0.0f : _3348) : _3039);
    uint _3361 = _1103 ? asuint(mad(_1507, asfloat(_1103 ? asuint(_3355) : _3039), 1.0f)) : _3039;
    bool _3365 = abs(asfloat(_3361)) < asfloat(_3324);
    bool _3366 = _926 ? false : _3365;
    uint _3392 = _3366 ? asuint(heap_Texture2D_float4(min(tl_1_96, NULL_SLOT)).Load(int3(uint2(_3175, _3177), 0u)).x) : _3361;
    uint _3405 = _3366 ? asuint(heap_Texture2D_float4(min(tl_1_224, NULL_SLOT)).Load(int3(uint2(_3175, _3177), 0u)).x) : _3315;
    uint _3407 = _3366 ? (_1556 ? _3092 : 1065353216u) : _3092;
    float _3408 = asfloat(_3407);
    precise float _3410 = _3408 + asfloat(_2949);
    uint _3412 = _3366 ? asuint(_3410) : _2949;
    uint _3417 = _3366 ? asuint(float(_3392)) : _3309;
    float _3425 = asfloat(_3417);
    precise float _3426 = 0.0039215688593685626983642578125f * _3425;
    bool _3433 = _926 ? false : (_3365 && ((256u > _3392) && (1u == (_3366 ? (1u & (_3366 ? ((_3366 ? asuint(heap_Texture2D_float4(min(tl_1_64, NULL_SLOT)).Load(int3(uint2(_3175, _3177), 0u)).x) : _3324) >> 2u) : _3324)) : _3324))));
    uint _3434 = _3433 ? (_3366 ? asuint(float(_3405)) : _3361) : _3311;
    uint _3435 = _3366 ? _3434 : _3361;
    uint _3437 = _3366 ? (_3433 ? (_3366 ? asuint((_3425 == 0.0f) ? 0.0f : _3426) : _3324) : _3312) : _3324;
    float _3438 = asfloat(_3435);
    uint _3442 = _3366 ? asuint(mad(_3438, _3408, asfloat(_2979))) : _2979;
    uint _3447 = _3366 ? asuint(mad(asfloat(_3437), _3408, asfloat(_2984))) : _2984;
    uint _3450 = _3435 | _2993;
    uint _3456 = _3366 ? asuint(((_3450 & 2147483647u) == 0u) ? asfloat(_3450) : min(_3438, asfloat(_2993))) : _2993;
    precise float _3457 = 0.468128502368927001953125f * _774;
    precise float _3462 = 0.468128502368927001953125f * _787;
    precise float _3467 = (-0.0f) - asfloat(_1127 ? asuint(_1130 ? 0.0f : _3457) : _3407);
    precise float _3473 = (-0.0f) - asfloat(_1127 ? asuint(_1609 ? 0.0f : _3462) : _3437);
    float _3478 = asfloat(_1127 ? asuint(mad(0.56900775432586669921875f, _787, _3467)) : _3407);
    precise float _3479 = _758 * _3478;
    float _3485 = asfloat(_1127 ? asuint(mad(-0.56900775432586669921875f, _774, _3473)) : _3437);
    precise float _3486 = _763 * _3485;
    uint _3492 = _1127 ? 1052373454u : _3407;
    uint _3496 = _1127 ? uint(int(asfloat(_1127 ? asuint((_796 || (_3478 == 0.0f)) ? 0.0f : _3479) : _3435))) : _3405;
    uint _3500 = _1127 ? 1060937907u : _3437;
    uint _3504 = _1173 ? 1u : (_1127 ? uint(int(asfloat(_1127 ? asuint((_801 || (_3485 == 0.0f)) ? 0.0f : _3486) : _3437))) : _3435);
    float _3505 = asfloat(_1173 ? _798 : _3492);
    precise float _3506 = (-1.082021236419677734375f) * _3505;
    float _3511 = asfloat(_1173 ? _803 : _3500);
    precise float _3512 = (-1.082021236419677734375f) * _3511;
    precise float _3526 = 0.4723665714263916015625f - asfloat(_1173 ? asuint(exp2(asfloat(_1173 ? asuint((_3505 == 0.0f) ? 0.0f : _3506) : _3492))) : _3492);
    uint _3528 = _1173 ? asuint(_3526) : _3492;
    precise float _3530 = 0.4723665714263916015625f - asfloat(_1173 ? asuint(exp2(asfloat(_1173 ? asuint((_3511 == 0.0f) ? 0.0f : _3512) : _3500))) : _3500);
    uint _3532 = _1173 ? asuint(_3530) : _3500;
    uint _3547 = _1173 ? 1065353216u : _3500;
    float _3548 = asfloat(_1173 ? asuint(((_3532 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_3532))) : _3496);
    float _3549 = asfloat(_1173 ? asuint(((_3528 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_3528))) : _3492);
    precise float _3550 = _3548 * _3549;
    uint _3556 = _1173 ? asuint(((_3548 == 0.0f) || (_3549 == 0.0f)) ? 0.0f : _3550) : _3492;
    uint _3557 = _1173 ? 1u : _3496;
    uint _3559 = _1103 ? (_3557 + _1079) : _3417;
    uint _3561 = _1103 ? (_3504 + _1080) : _3310;
    bool _3562 = int(7u) < int(_3559);
    bool _3563 = _926 ? false : _3562;
    uint _3569 = _3563 ? (_3559 + (_3563 ? ((_3563 ? uint(int(_3559) >> int(31u)) : _3175) >> 29u) : _3175)) : _3175;
    uint _3571 = _3563 ? (4294967288u & _3569) : _3177;
    uint _3575 = _3563 ? (_3559 - _3571) : _3559;
    uint _3578 = (_926 ? false : (!_3562)) ? 0u : (_3563 ? uint(int(_3569) >> int(3u)) : _3175);
    bool _3581 = _926 ? false : (_3562 ? false : (int(0u) > int(_3575)));
    uint _3583 = _3581 ? (1u + _3575) : _3575;
    uint _3589 = _3581 ? (_3583 + (_3581 ? ((_3581 ? uint(int(_3583) >> int(31u)) : _3578) >> 29u) : _3578)) : _3578;
    uint _3591 = _3581 ? (4294967288u & _3589) : _3571;
    uint _3597 = _3581 ? (4294967295u + (_3581 ? uint(int(_3589) >> int(3u)) : _3578)) : _3578;
    uint _3599 = _3581 ? (7u + (_3581 ? (_3583 - _3591) : _3575)) : _3575;
    bool _3600 = int(7u) < int(_3561);
    bool _3601 = _926 ? false : _3600;
    uint _3607 = _3601 ? (_3561 + (_3601 ? ((_3601 ? uint(int(_3561) >> int(31u)) : _3591) >> 29u) : _3591)) : _3591;
    uint _3609 = _3601 ? (4294967288u & _3607) : _3311;
    uint _3613 = _3601 ? (_3561 - _3609) : _3561;
    uint _3616 = (_926 ? false : (!_3600)) ? 0u : (_3601 ? uint(int(_3607) >> int(3u)) : _3591);
    bool _3619 = _926 ? false : (_3600 ? false : (int(0u) > int(_3613)));
    uint _3621 = _3619 ? (1u + _3613) : _3613;
    uint _3627 = _3619 ? (_3621 + (_3619 ? ((_3619 ? uint(int(_3621) >> int(31u)) : _3616) >> 29u) : _3616)) : _3616;
    uint _3629 = _3619 ? (4294967288u & _3627) : _3609;
    uint _3635 = _3619 ? (4294967295u + (_3619 ? uint(int(_3627) >> int(3u)) : _3616)) : _3616;
    uint _3637 = _3619 ? (7u + (_3619 ? (_3621 - _3629) : _3613)) : _3613;
    uint _3639 = _1103 ? (_3597 + _1055) : _3597;
    uint _3641 = _1103 ? (_3635 + _183) : _3635;
    uint _3642 = _1103 ? 0u : _3629;
    uint _3643 = _1103 ? _1053 : _3312;
    uint _3656 = _1103 ? asuint(heap_Texture2D_float4(min(tl_1_192, NULL_SLOT)).Load(int3(uint2(_3639, _3641), 0u)).x) : _3313;
    bool _3657 = 4294967295u != _3656;
    bool _3658 = _926 ? false : _3657;
    uint _3672 = _3658 ? _365 : _3643;
    float _3700 = asfloat(_3672);
    float _3701 = asfloat(_3658 ? asuint(float(_3656)) : _3643);
    precise float _3702 = _3700 * _3701;
    bool _3712 = 255u < _3656;
    uint _3773;
    uint _3774;
    uint _3775;
    uint _3776;
    uint _3777;
    if (_926 || (_3657 ? (!_3712) : true))
    {
        _3773 = _3599;
        _3774 = _3637;
        _3775 = _3658 ? asuint(float(_3658 ? asuint(heap_Texture2D_float4(min(tl_1_32, NULL_SLOT)).Load(int3(uint2(_3639, _3641), 0u)).x) : _3642)) : _3642;
        _3776 = _3658 ? asuint(((_3700 == 0.0f) || (_3701 == 0.0f)) ? 0.0f : _3702) : _3643;
        _3777 = _3656;
    }
    else
    {
        uint _3716 = 4294967040u + _3656;
        uint _3720 = uint((uint64_t(_3716) * _312) >> 32ull);
        uint _3723 = _3716 - (_3720 * _165);
        bool _3726 = _3657 && (_3712 && (_165 <= _3723));
        uint _3727 = _3726 ? (1u + _3720) : _3720;
        uint _3734 = (_3657 && (_3712 && (_165 <= (_3726 ? (_3723 - _165) : _3723)))) ? (1u + _3727) : _3727;
        uint _3735 = _3734 * _165;
        uint _3756 = asuint(heap_Texture2D_float4(min(tl_1_128, NULL_SLOT)).Load(int3(uint2((_301 * (_3716 - _3735)) + _3599, (_3734 << 3u) + _3637), 0u)).x);
        uint _3759 = (_3756 >> 6u) & 3u;
        float _3761 = float((63u & _3756) & 255u);
        precise float _3765 = 0.01587301678955554962158203125f * _3761;
        float _3767 = (_3761 == 0.0f) ? 0.0f : _3765;
        precise float _3769 = _3767 * _3767;
        _3773 = _3759;
        _3774 = asuint(_3767);
        _3775 = asuint(float(_3759 & 255u));
        _3776 = asuint(_3769);
        _3777 = _3735;
    }
    uint _3779 = _1103 ? (_3557 + _1066) : _3557;
    float _3782 = asfloat(_3547);
    precise float _3783 = _3782 * _1466;
    uint _3788 = _1103 ? asuint(((_3782 == 0.0f) || _1469) ? 0.0f : _3783) : _3547;
    precise float _3803 = _915 - asfloat(_1103 ? asuint(heap_Texture2D_float4(min(tl_0_3520, NULL_SLOT)).Load(int3(uint2(_3779, _1103 ? (_3504 + _1075) : _3504), 0u)).x) : _3504);
    precise float _3807 = 1.0f / asfloat(_1103 ? asuint(_3803) : _3504);
    float _3811 = abs(asfloat(_1103 ? asuint(_3807) : _3504));
    precise float _3812 = _918 * _3811;
    precise float _3819 = 1.0f / asfloat(_1103 ? asuint((_921 || (_3811 == 0.0f)) ? 0.0f : _3812) : _3504);
    uint _3825 = _1103 ? asuint(mad(_1507, asfloat(_1103 ? asuint(_3819) : _3504), 1.0f)) : _3504;
    bool _3829 = abs(asfloat(_3825)) < asfloat(_3788);
    bool _3830 = _926 ? false : _3829;
    uint _3856 = _3830 ? asuint(heap_Texture2D_float4(min(tl_1_96, NULL_SLOT)).Load(int3(uint2(_3639, _3641), 0u)).x) : _3825;
    uint _3869 = _3830 ? asuint(heap_Texture2D_float4(min(tl_1_224, NULL_SLOT)).Load(int3(uint2(_3639, _3641), 0u)).x) : _3779;
    uint _3871 = _3830 ? (_1556 ? _3556 : 1065353216u) : _3556;
    float _3872 = asfloat(_3871);
    precise float _3874 = _3872 + asfloat(_3412);
    uint _3876 = _3830 ? asuint(_3874) : _3412;
    uint _3881 = _3830 ? asuint(float(_3856)) : _3773;
    float _3889 = asfloat(_3881);
    precise float _3890 = 0.0039215688593685626983642578125f * _3889;
    bool _3897 = _926 ? false : (_3829 && ((256u > _3856) && (1u == (_3830 ? (1u & (_3830 ? ((_3830 ? asuint(heap_Texture2D_float4(min(tl_1_64, NULL_SLOT)).Load(int3(uint2(_3639, _3641), 0u)).x) : _3788) >> 2u) : _3788)) : _3788))));
    uint _3899 = _3830 ? (_3897 ? (_3830 ? asuint(float(_3869)) : _3825) : _3775) : _3825;
    uint _3900 = _3897 ? (_3830 ? asuint((_3889 == 0.0f) ? 0.0f : _3890) : _3788) : _3776;
    uint _3901 = _3830 ? _3900 : _3788;
    float _3902 = asfloat(_3899);
    uint _3906 = _3830 ? asuint(mad(_3902, _3872, asfloat(_3442))) : _3442;
    uint _3911 = _3830 ? asuint(mad(asfloat(_3901), _3872, asfloat(_3447))) : _3447;
    uint _3914 = _3899 | _3456;
    uint _3920 = _3830 ? asuint(((_3914 & 2147483647u) == 0u) ? asfloat(_3914) : min(_3902, asfloat(_3456))) : _3456;
    precise float _3921 = 0.8035190105438232421875f * _787;
    precise float _3926 = (-0.547572433948516845703125f) * _787;
    precise float _3932 = (-0.0f) - asfloat(_1127 ? asuint(_1609 ? 0.0f : _3921) : _3871);
    float _3940 = asfloat(_1127 ? asuint(mad(-0.547572433948516845703125f, _774, _3932)) : _3871);
    precise float _3941 = _758 * _3940;
    float _3947 = asfloat(_1127 ? asuint(mad(0.8035190105438232421875f, _774, asfloat(_1127 ? asuint(_1609 ? 0.0f : _3926) : _3901))) : _3901);
    precise float _3948 = _763 * _3947;
    uint _3954 = _1127 ? 1040364752u : _3871;
    uint _3961 = _1127 ? uint(int(asfloat(_1127 ? asuint((_801 || (_3947 == 0.0f)) ? 0.0f : _3948) : _3901))) : _3869;
    uint _3962 = _1127 ? 1064889446u : _3901;
    uint _3966 = _1173 ? 1u : (_1127 ? uint(int(asfloat(_1127 ? asuint((_796 || (_3940 == 0.0f)) ? 0.0f : _3941) : _3899))) : _3899);
    float _3967 = asfloat(_1173 ? _798 : _3954);
    precise float _3968 = (-1.082021236419677734375f) * _3967;
    float _3973 = asfloat(_1173 ? _803 : _3962);
    precise float _3974 = (-1.082021236419677734375f) * _3973;
    precise float _3988 = 0.4723665714263916015625f - asfloat(_1173 ? asuint(exp2(asfloat(_1173 ? asuint((_3967 == 0.0f) ? 0.0f : _3968) : _3954))) : _3954);
    uint _3990 = _1173 ? asuint(_3988) : _3954;
    precise float _3992 = 0.4723665714263916015625f - asfloat(_1173 ? asuint(exp2(asfloat(_1173 ? asuint((_3973 == 0.0f) ? 0.0f : _3974) : _3962))) : _3962);
    uint _3994 = _1173 ? asuint(_3992) : _3962;
    uint _4009 = _1173 ? 1065353216u : _3962;
    float _4010 = asfloat(_1173 ? asuint(((_3994 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_3994))) : _3961);
    float _4011 = asfloat(_1173 ? asuint(((_3990 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_3990))) : _3954);
    precise float _4012 = _4010 * _4011;
    uint _4018 = _1173 ? asuint(((_4010 == 0.0f) || (_4011 == 0.0f)) ? 0.0f : _4012) : _3954;
    uint _4019 = _1173 ? 4294967295u : _3961;
    uint _4021 = _1103 ? (_3966 + _1079) : _3881;
    uint _4023 = _1103 ? (_4019 + _1080) : _3774;
    bool _4024 = int(7u) < int(_4021);
    bool _4025 = _926 ? false : _4024;
    uint _4031 = _4025 ? (_4021 + (_4025 ? ((_4025 ? uint(int(_4021) >> int(31u)) : _3639) >> 29u) : _3639)) : _3639;
    uint _4033 = _4025 ? (4294967288u & _4031) : _3641;
    uint _4037 = _4025 ? (_4021 - _4033) : _4021;
    uint _4040 = (_926 ? false : (!_4024)) ? 0u : (_4025 ? uint(int(_4031) >> int(3u)) : _3639);
    bool _4043 = _926 ? false : (_4024 ? false : (int(0u) > int(_4037)));
    uint _4045 = _4043 ? (1u + _4037) : _4037;
    uint _4051 = _4043 ? (_4045 + (_4043 ? ((_4043 ? uint(int(_4045) >> int(31u)) : _4040) >> 29u) : _4040)) : _4040;
    uint _4053 = _4043 ? (4294967288u & _4051) : _4033;
    uint _4059 = _4043 ? (4294967295u + (_4043 ? uint(int(_4051) >> int(3u)) : _4040)) : _4040;
    uint _4061 = _4043 ? (7u + (_4043 ? (_4045 - _4053) : _4037)) : _4037;
    bool _4062 = int(7u) < int(_4023);
    bool _4063 = _926 ? false : _4062;
    uint _4069 = _4063 ? (_4023 + (_4063 ? ((_4063 ? uint(int(_4023) >> int(31u)) : _4053) >> 29u) : _4053)) : _4053;
    uint _4071 = _4063 ? (4294967288u & _4069) : _3775;
    uint _4075 = _4063 ? (_4023 - _4071) : _4023;
    uint _4078 = (_926 ? false : (!_4062)) ? 0u : (_4063 ? uint(int(_4069) >> int(3u)) : _4053);
    bool _4081 = _926 ? false : (_4062 ? false : (int(0u) > int(_4075)));
    uint _4083 = _4081 ? (1u + _4075) : _4075;
    uint _4089 = _4081 ? (_4083 + (_4081 ? ((_4081 ? uint(int(_4083) >> int(31u)) : _4078) >> 29u) : _4078)) : _4078;
    uint _4091 = _4081 ? (4294967288u & _4089) : _4071;
    uint _4097 = _4081 ? (4294967295u + (_4081 ? uint(int(_4089) >> int(3u)) : _4078)) : _4078;
    uint _4099 = _4081 ? (7u + (_4081 ? (_4083 - _4091) : _4075)) : _4075;
    uint _4101 = _1103 ? (_4059 + _1055) : _4059;
    uint _4103 = _1103 ? (_4097 + _183) : _4097;
    uint _4104 = _1103 ? 0u : _4091;
    uint _4105 = _1103 ? _1053 : _3776;
    uint _4118 = _1103 ? asuint(heap_Texture2D_float4(min(tl_1_192, NULL_SLOT)).Load(int3(uint2(_4101, _4103), 0u)).x) : _3777;
    bool _4119 = 4294967295u != _4118;
    bool _4120 = _926 ? false : _4119;
    uint _4134 = _4120 ? _365 : _4105;
    float _4162 = asfloat(_4134);
    float _4163 = asfloat(_4120 ? asuint(float(_4118)) : _4105);
    precise float _4164 = _4162 * _4163;
    bool _4174 = 255u < _4118;
    uint _4235;
    uint _4236;
    uint _4237;
    uint _4238;
    if (_926 || (_4119 ? (!_4174) : true))
    {
        _4235 = _4061;
        _4236 = _4099;
        _4237 = _4120 ? asuint(float(_4120 ? asuint(heap_Texture2D_float4(min(tl_1_32, NULL_SLOT)).Load(int3(uint2(_4101, _4103), 0u)).x) : _4104)) : _4104;
        _4238 = _4120 ? asuint(((_4162 == 0.0f) || (_4163 == 0.0f)) ? 0.0f : _4164) : _4105;
    }
    else
    {
        uint _4178 = 4294967040u + _4118;
        uint _4182 = uint((uint64_t(_4178) * _312) >> 32ull);
        uint _4185 = _4178 - (_4182 * _165);
        bool _4188 = _4119 && (_4174 && (_165 <= _4185));
        uint _4189 = _4188 ? (1u + _4182) : _4182;
        uint _4196 = (_4119 && (_4174 && (_165 <= (_4188 ? (_4185 - _165) : _4185)))) ? (1u + _4189) : _4189;
        uint _4218 = asuint(heap_Texture2D_float4(min(tl_1_128, NULL_SLOT)).Load(int3(uint2((_301 * (_4178 - (_4196 * _165))) + _4061, (_4196 << 3u) + _4099), 0u)).x);
        uint _4221 = (_4218 >> 6u) & 3u;
        float _4223 = float((63u & _4218) & 255u);
        precise float _4227 = 0.01587301678955554962158203125f * _4223;
        float _4229 = (_4223 == 0.0f) ? 0.0f : _4227;
        precise float _4231 = _4229 * _4229;
        _4235 = _4221;
        _4236 = asuint(_4229);
        _4237 = asuint(float(_4221 & 255u));
        _4238 = asuint(_4231);
    }
    uint _4242 = _1103 ? (_4019 + _1075) : _4019;
    float _4243 = asfloat(_4009);
    precise float _4244 = _4243 * _1466;
    uint _4249 = _1103 ? asuint(((_4243 == 0.0f) || _1469) ? 0.0f : _4244) : _4009;
    precise float _4264 = _915 - asfloat(_1103 ? asuint(heap_Texture2D_float4(min(tl_0_3520, NULL_SLOT)).Load(int3(uint2(_1103 ? (_3966 + _1066) : _3966, _4242), 0u)).x) : _3966);
    precise float _4268 = 1.0f / asfloat(_1103 ? asuint(_4264) : _3966);
    float _4272 = abs(asfloat(_1103 ? asuint(_4268) : _3966));
    precise float _4273 = _918 * _4272;
    precise float _4280 = 1.0f / asfloat(_1103 ? asuint((_921 || (_4272 == 0.0f)) ? 0.0f : _4273) : _3966);
    uint _4286 = _1103 ? asuint(mad(_1507, asfloat(_1103 ? asuint(_4280) : _3966), 1.0f)) : _3966;
    bool _4290 = abs(asfloat(_4286)) < asfloat(_4249);
    bool _4291 = _926 ? false : _4290;
    uint _4317 = _4291 ? asuint(heap_Texture2D_float4(min(tl_1_96, NULL_SLOT)).Load(int3(uint2(_4101, _4103), 0u)).x) : _4286;
    uint _4330 = _4291 ? asuint(heap_Texture2D_float4(min(tl_1_224, NULL_SLOT)).Load(int3(uint2(_4101, _4103), 0u)).x) : _4242;
    uint _4332 = _4291 ? (_1556 ? _4018 : 1065353216u) : _4018;
    float _4333 = asfloat(_4332);
    precise float _4335 = _4333 + asfloat(_3876);
    uint _4337 = _4291 ? asuint(_4335) : _3876;
    uint _4342 = _4291 ? asuint(float(_4317)) : _4235;
    float _4350 = asfloat(_4342);
    precise float _4351 = 0.0039215688593685626983642578125f * _4350;
    bool _4358 = _926 ? false : (_4290 && ((256u > _4317) && (1u == (_4291 ? (1u & (_4291 ? ((_4291 ? asuint(heap_Texture2D_float4(min(tl_1_64, NULL_SLOT)).Load(int3(uint2(_4101, _4103), 0u)).x) : _4249) >> 2u) : _4249)) : _4249))));
    uint _4360 = _4291 ? (_4358 ? (_4291 ? asuint(float(_4330)) : _4286) : _4237) : _4286;
    uint _4362 = _4291 ? (_4358 ? (_4291 ? asuint((_4350 == 0.0f) ? 0.0f : _4351) : _4249) : _4238) : _4249;
    float _4363 = asfloat(_4360);
    uint _4367 = _4291 ? asuint(mad(_4363, _4333, asfloat(_3906))) : _3906;
    uint _4372 = _4291 ? asuint(mad(asfloat(_4362), _4333, asfloat(_3911))) : _3911;
    uint _4375 = _4360 | _3920;
    uint _4381 = _4291 ? asuint(((_4375 & 2147483647u) == 0u) ? asfloat(_4375) : min(_4363, asfloat(_3920))) : _3920;
    precise float _4382 = 0.0500929355621337890625f * _774;
    precise float _4387 = 0.537361204624176025390625f * _774;
    uint _4395 = _1127 ? asuint(mad(0.537361204624176025390625f, _787, asfloat(_1127 ? asuint(_1130 ? 0.0f : _4382) : _4332))) : _4332;
    precise float _4397 = (-0.0f) - asfloat(_1127 ? asuint(_1130 ? 0.0f : _4387) : _775);
    float _4401 = asfloat(_4395);
    precise float _4402 = _758 * _4401;
    float _4408 = asfloat(_1127 ? asuint(mad(0.0500929355621337890625f, _787, _4397)) : _775);
    precise float _4409 = _763 * _4408;
    uint _4415 = _1127 ? 1057976426u : _764;
    uint _4422 = _1127 ? uint(int(asfloat(_1127 ? asuint((_801 || (_4408 == 0.0f)) ? 0.0f : _4409) : _788))) : _788;
    uint _4423 = _1127 ? 1057630512u : _760;
    float _4425 = asfloat(_4423);
    precise float _4426 = _4425 * _4425;
    float _4431 = asfloat(_4415);
    precise float _4432 = _4431 * _4431;
    uint _4437 = _1173 ? 4294967295u : (_1127 ? uint(int(asfloat(_1127 ? asuint((_796 || (_4401 == 0.0f)) ? 0.0f : _4402) : _760))) : _775);
    float _4438 = asfloat(_1173 ? asuint(_4426) : _4423);
    precise float _4439 = (-1.082021236419677734375f) * _4438;
    float _4444 = asfloat(_1173 ? asuint(_4432) : _4415);
    precise float _4445 = (-1.082021236419677734375f) * _4444;
    precise float _4459 = 0.4723665714263916015625f - asfloat(_1173 ? asuint(exp2(asfloat(_1173 ? asuint((_4438 == 0.0f) ? 0.0f : _4439) : _4423))) : _4423);
    uint _4461 = _1173 ? asuint(_4459) : _4423;
    precise float _4463 = 0.4723665714263916015625f - asfloat(_1173 ? asuint(exp2(asfloat(_1173 ? asuint((_4444 == 0.0f) ? 0.0f : _4445) : _4415))) : _4415);
    uint _4465 = _1173 ? asuint(_4463) : _4415;
    float _4481 = asfloat(_1173 ? asuint(((_4465 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_4465))) : _4415);
    float _4482 = asfloat(_1173 ? asuint(((_4461 & 2147483647u) == 0u) ? 0.0f : max(0.0f, asfloat(_4461))) : _4422);
    precise float _4483 = _4481 * _4482;
    uint _4489 = _1173 ? asuint(((_4481 == 0.0f) || (_4482 == 0.0f)) ? 0.0f : _4483) : _4415;
    uint _4490 = _1173 ? 1u : _4422;
    uint _4492 = _1103 ? (_4437 + _1079) : _4395;
    uint _4494 = _1103 ? (_4490 + _1080) : _4362;
    bool _4495 = int(7u) < int(_4492);
    bool _4496 = _926 ? false : _4495;
    uint _4502 = _4496 ? (_4492 + (_4496 ? ((_4496 ? uint(int(_4492) >> int(31u)) : _4360) >> 29u) : _4360)) : _4360;
    uint _4504 = _4496 ? (4294967288u & _4502) : _4330;
    uint _4508 = _4496 ? (_4492 - _4504) : _4492;
    uint _4511 = (_926 ? false : (!_4495)) ? 0u : (_4496 ? uint(int(_4502) >> int(3u)) : _4360);
    bool _4514 = _926 ? false : (_4495 ? false : (int(0u) > int(_4508)));
    uint _4516 = _4514 ? (1u + _4508) : _4508;
    uint _4522 = _4514 ? (_4516 + (_4514 ? ((_4514 ? uint(int(_4516) >> int(31u)) : _4511) >> 29u) : _4511)) : _4511;
    uint _4524 = _4514 ? (4294967288u & _4522) : _4504;
    uint _4530 = _4514 ? (4294967295u + (_4514 ? uint(int(_4522) >> int(3u)) : _4511)) : _4511;
    uint _4532 = _4514 ? (7u + (_4514 ? (_4516 - _4524) : _4508)) : _4508;
    bool _4533 = int(7u) < int(_4494);
    bool _4534 = _926 ? false : _4533;
    uint _4540 = _4534 ? (_4494 + (_4534 ? ((_4534 ? uint(int(_4494) >> int(31u)) : _4524) >> 29u) : _4524)) : _4524;
    uint _4542 = _4534 ? (4294967288u & _4540) : _4342;
    uint _4546 = _4534 ? (_4494 - _4542) : _4494;
    uint _4549 = (_926 ? false : (!_4533)) ? 0u : (_4534 ? uint(int(_4540) >> int(3u)) : _4524);
    bool _4552 = _926 ? false : (_4533 ? false : (int(0u) > int(_4546)));
    uint _4554 = _4552 ? (1u + _4546) : _4546;
    uint _4560 = _4552 ? (_4554 + (_4552 ? ((_4552 ? uint(int(_4554) >> int(31u)) : _4549) >> 29u) : _4549)) : _4549;
    uint _4562 = _4552 ? (4294967288u & _4560) : _4542;
    uint _4568 = _4552 ? (4294967295u + (_4552 ? uint(int(_4560) >> int(3u)) : _4549)) : _4549;
    uint _4572 = _1103 ? (_4530 + _1055) : _1055;
    uint _4574 = _1103 ? (_4568 + _183) : _183;
    uint _4575 = _1103 ? 0u : _4530;
    uint _4576 = _1103 ? _1053 : _4568;
    uint _4589 = _1103 ? asuint(heap_Texture2D_float4(min(tl_1_192, NULL_SLOT)).Load(int3(uint2(_4572, _4574), 0u)).x) : _4562;
    bool _4590 = 4294967295u != _4589;
    bool _4591 = _926 ? false : _4590;
    float _4609 = asfloat(_4591 ? asuint(float(_4589)) : _4236);
    float _4610 = asfloat(_4591 ? _365 : _4576);
    precise float _4611 = _4609 * _4610;
    bool _4621 = 255u < _4589;
    uint _4681;
    uint _4682;
    uint _4683;
    if (_926 || (_4590 ? (!_4621) : true))
    {
        _4681 = _4532;
        _4682 = _4591 ? asuint(float(_4591 ? asuint(heap_Texture2D_float4(min(tl_1_32, NULL_SLOT)).Load(int3(uint2(_4572, _4574), 0u)).x) : _4575)) : _4575;
        _4683 = _4591 ? asuint(((_4609 == 0.0f) || (_4610 == 0.0f)) ? 0.0f : _4611) : _4576;
    }
    else
    {
        uint _4625 = 4294967040u + _4589;
        uint _4629 = uint((uint64_t(_4625) * _312) >> 32ull);
        uint _4632 = _4625 - (_4629 * _165);
        bool _4636 = _4590 && (_4621 && (_165 <= _4632));
        uint _4637 = _4636 ? (1u + _4629) : _4629;
        uint _4643 = (_4590 && (_4621 && (_165 <= (_4636 ? (_4632 - _165) : _4632)))) ? (1u + _4637) : _4637;
        uint _4665 = asuint(heap_Texture2D_float4(min(tl_1_128, NULL_SLOT)).Load(int3(uint2((_301 * (_4625 - (_4643 * _165))) + _4532, (_4643 << 3u) + (_4552 ? (7u + (_4552 ? (_4554 - _4562) : _4546)) : _4546)), 0u)).x);
        uint _4668 = (_4665 >> 6u) & 3u;
        float _4670 = float((63u & _4665) & 255u);
        precise float _4674 = 0.01587301678955554962158203125f * _4670;
        float _4676 = (_4670 == 0.0f) ? 0.0f : _4674;
        precise float _4677 = _4676 * _4676;
        _4681 = _4668;
        _4682 = asuint(float(_4668 & 255u));
        _4683 = asuint(_4677);
    }
    float _4688 = asfloat(_1173 ? 1065353216u : _4423);
    precise float _4689 = _4688 * _1466;
    uint _4694 = _1103 ? asuint(((_4688 == 0.0f) || _1469) ? 0.0f : _4689) : _1066;
    precise float _4709 = _915 - asfloat(_1103 ? asuint(heap_Texture2D_float4(min(tl_0_3520, NULL_SLOT)).Load(int3(uint2(_1103 ? (_4437 + _1066) : _4437, _1103 ? (_4490 + _1075) : _4490), 0u)).x) : _4681);
    precise float _4713 = 1.0f / asfloat(_1103 ? asuint(_4709) : _1075);
    float _4717 = abs(asfloat(_1103 ? asuint(_4713) : _1075));
    precise float _4718 = _918 * _4717;
    precise float _4725 = 1.0f / asfloat(_1103 ? asuint((_921 || (_4717 == 0.0f)) ? 0.0f : _4718) : _1075);
    uint _4731 = _1103 ? asuint(mad(_1507, asfloat(_1103 ? asuint(_4725) : _4681), 1.0f)) : _1075;
    bool _4735 = abs(asfloat(_4731)) < asfloat(_4694);
    bool _4736 = _926 ? false : _4735;
    uint _4762 = _4736 ? asuint(heap_Texture2D_float4(min(tl_1_96, NULL_SLOT)).Load(int3(uint2(_4572, _4574), 0u)).x) : _4694;
    uint _4780 = _4736 ? asuint(float(_4762)) : _4574;
    uint _4786 = _4736 ? (_1556 ? _4489 : 1065353216u) : _4572;
    float _4789 = asfloat(_4786);
    precise float _4791 = _4789 + asfloat(_4337);
    float _4795 = asfloat(_4780);
    precise float _4796 = 0.0039215688593685626983642578125f * _4795;
    uint _4800 = _4736 ? asuint((_4795 == 0.0f) ? 0.0f : _4796) : _4731;
    bool _4803 = _926 ? false : (_4735 && ((256u > _4762) && (1u == (_4736 ? (1u & (_4736 ? ((_4736 ? asuint(heap_Texture2D_float4(min(tl_1_64, NULL_SLOT)).Load(int3(uint2(_4572, _4574), 0u)).x) : _4731) >> 2u) : _4731)) : _4731))));
    uint _4804 = _4803 ? (_4736 ? asuint(float(_4736 ? asuint(heap_Texture2D_float4(min(tl_1_224, NULL_SLOT)).Load(int3(uint2(_4572, _4574), 0u)).x) : _4572)) : _4694) : _4682;
    uint _4805 = _4736 ? _4804 : _4694;
    float _4808 = asfloat(_4805);
    uint _4820 = _4805 | _4381;
    uint _4826 = _4736 ? asuint(((_4820 & 2147483647u) == 0u) ? asfloat(_4820) : min(_4808, asfloat(_4381))) : _4381;
    float _4827 = asfloat(_4736 ? asuint(_4791) : _4337);
    precise float _4828 = 1.0f / _4827;
    float _4836 = asfloat(_1103 ? asuint(_4828) : _4805);
    float _4837 = asfloat(_4736 ? asuint(mad(asfloat(_4736 ? (_4803 ? _4800 : _4683) : _4489), _4789, asfloat(_4372))) : _4372);
    precise float _4838 = _4836 * _4837;
    bool _4839 = _4836 == 0.0f;
    float _4845 = asfloat(_4736 ? asuint(mad(_4808, _4789, asfloat(_4367))) : _4367);
    precise float _4846 = _4836 * _4845;
    bool _4852 = _926 ? false : (0.0f == _4827);
    uint _4854 = _1103 ? (_4852 ? _1053 : (_1103 ? asuint((_4839 || (_4837 == 0.0f)) ? 0.0f : _4838) : _4800)) : _4800;
    uint _4862 = _4854 & 2147483647u;
    uint _4863 = _4862 - 939524096u;
    uint _4868 = ((_4863 + 4095u) + ((_4863 >> 13u) & 1u)) >> 13u;
    uint _4873 = _4862 >> 23u;
    uint _4874 = 126u - _4873;
    uint _4876 = (_4874 > 31u) ? 31u : _4874;
    uint _4880 = (_4873 == 0u) ? 0u : ((_4862 & 8388607u) | 8388608u);
    uint _4881 = _4880 >> _4876;
    uint _4882 = _4876 - 1u;
    uint _4908 = _1103 ? ((_1080 + (_1103 ? (_1072 << 3u) : _1053)) << 2u) : _1053;
    uint _4911 = _1103 ? (((_1103 ? ((_4786 & 4294901760u) | ((((_4862 > 2139095040u) ? (((_4862 >> 13u) & 1023u) | 32256u) : ((_4862 < 947912704u) ? (_4881 + (((_4880 >> _4882) & 1u) & (uint((_4880 & ((1u << _4882) - 1u)) != 0u) | (_4881 & 1u)))) : ((_4862 == 2139095040u) ? 31744u : ((_4868 >= 31744u) ? 31744u : _4868)))) | ((_4854 >> 16u) & 32768u)) & 65535u)) : _4786) & 65535u) | _1051) : _4786;
    bool _4915 = _665 && (_926 ? false : (10.0f < _545));
    uint _4917 = _4915 ? (4294967294u + _1072) : _4908;
    uint _4919 = (int(_1080) < int(0u)) ? _1080 : 0u;
    uint _4921 = (int(_1080) > int(0u)) ? _1080 : 0u;
    uint _4923 = (int(_4921) < int(7u)) ? _4921 : 7u;
    uint _4928 = (int(_4917) < int(0u)) ? _4917 : 0u;
    uint _4930 = (int(_4917) > int(0u)) ? _4917 : 0u;
    uint _4932 = (int(_4930) < int(7u)) ? _4930 : 7u;
    uint _4935 = _4915 ? ((int(_4928) > int(_4932)) ? _4928 : _4932) : _4908;
    uint _4937 = _4915 ? ((_4915 ? ((int(_4919) > int(_4923)) ? _4919 : _4923) : _1077) << 3u) : _4780;
    uint _4939 = _4915 ? (_4937 + _4935) : _1077;
    // 0x220c-0x23e4: eight reads of v5 at a lane of the wave's 8 x 8
    // (v_readlane at 8 clamp(v1 + dy, 0, 7) + clamp(v0 + dx, 0, 7)). v5 is not written in any lane
    // from before the first read to after the last, so each lane writes it once into its dword, one
    // barrier, and the lanes of the loops' EXEC read it.
    xch[_336] = _4854;
    xdep[_336] = abs(_924);
    GroupMemoryBarrierWithGroupSync();
    uint _4943 = _546;
    if (_4915)
    {
        _4943 = xch[_4939];
    }
    uint _4981 = _4915 ? (2u + _1072) : _1077;
    precise float _4983 = asfloat(_4943) + asfloat(_4854);
    uint _4987 = (int(_4981) < int(0u)) ? _4981 : 0u;
    uint _4989 = (int(_4981) > int(0u)) ? _4981 : 0u;
    uint _4991 = (int(_4989) < int(7u)) ? _4989 : 7u;
    uint _4994 = _4915 ? ((int(_4987) > int(_4991)) ? _4987 : _4991) : _1077;
    uint _4996 = _4915 ? (_4937 + _4994) : _4780;
    uint _5000 = _4943;
    if (_4915)
    {
        _5000 = xch[_4996];
    }
    uint _5037 = _4915 ? (2u + _1080) : _4780;
    precise float _5040 = asfloat(_5000) + asfloat(_4915 ? asuint(_4983) : _4911);
    uint _5044 = (int(_5037) < int(0u)) ? _5037 : 0u;
    uint _5046 = (int(_5037) > int(0u)) ? _5037 : 0u;
    uint _5048 = (int(_5046) < int(7u)) ? _5046 : 7u;
    uint _5051 = _4915 ? ((int(_5044) > int(_5048)) ? _5044 : _5048) : _4826;
    uint _5053 = (int(_1072) < int(0u)) ? _1072 : 0u;
    uint _5055 = (int(_1072) > int(0u)) ? _1072 : 0u;
    uint _5057 = (int(_5055) < int(7u)) ? _5055 : 7u;
    uint _5060 = _4915 ? ((int(_5053) > int(_5057)) ? _5053 : _5057) : _4780;
    uint _5062 = _4915 ? (_5051 << 3u) : _925;
    uint _5064 = _4915 ? (_5062 + _5060) : _4911;
    uint _5068 = _5051;
    if (_4915)
    {
        _5068 = xch[_5064];
    }
    uint _5105 = _4915 ? (4294967294u + _1080) : _4911;
    precise float _5108 = asfloat(_5068) + asfloat(_4915 ? asuint(_5040) : _5000);
    uint _5112 = (int(_5105) < int(0u)) ? _5105 : 0u;
    uint _5114 = (int(_5105) > int(0u)) ? _5105 : 0u;
    uint _5116 = (int(_5114) < int(7u)) ? _5114 : 7u;
    uint _5121 = _4915 ? ((_4915 ? ((int(_5112) > int(_5116)) ? _5112 : _5116) : _4911) << 3u) : _4911;
    uint _5123 = _4915 ? (_5121 + _5060) : _4780;
    uint _5127 = _5068;
    if (_4915)
    {
        _5127 = xch[_5123];
    }
    precise float _5165 = asfloat(_5127) + asfloat(_4915 ? asuint(_5108) : _5000);
    uint _5169 = _4915 ? (_5121 + _4935) : _5000;
    uint _5173 = _5127;
    if (_4915)
    {
        _5173 = xch[_5169];
    }
    precise float _5211 = asfloat(_5173) + asfloat(_4915 ? asuint(_5165) : _4780);
    uint _5215 = _4915 ? (_5062 + _4994) : _5000;
    uint _5219 = _5173;
    if (_4915)
    {
        _5219 = xch[_5215];
    }
    precise float _5257 = asfloat(_5219) + asfloat(_4915 ? asuint(_5211) : _4780);
    uint _5261 = _4915 ? (_5062 + _4935) : _1072;
    uint _5265 = _4935;
    if (_4915)
    {
        _5265 = xch[_5261];
    }
    precise float _5303 = asfloat(_5265) + asfloat(_4915 ? asuint(_5257) : _4780);
    uint _5305 = _4915 ? asuint(_5303) : _1072;
    uint _5307 = _4915 ? (_5121 + _4994) : _5265;
    uint _5311 = _5215;
    if (_4915)
    {
        _5311 = xch[_5307];
    }
    precise float _5349 = asfloat(_5311) + asfloat(_5305);
    uint _5351 = _4915 ? asuint(_5349) : _4854;
    precise float _5357 = 0.5f + asfloat(_1103 ? (_4852 ? _1077 : (_1103 ? asuint((_4839 || (_4845 == 0.0f)) ? 0.0f : _4846) : _4805)) : _4805);
    uint _5371 = _1103 ? ((_926 ? false : (0.0f == asfloat(_4826))) ? 0u : (_1103 ? uint(asfloat(_1103 ? asuint(_5357) : _5351)) : _5351)) : _5351;
    uint _5379 = ((_1103 ? ((3u < _5371) ? 3u : _5371) : _5351) << 6u) | (_1103 ? uint(asfloat(_1103 ? asuint(mad(63.0f, asfloat(_1103 ? asuint(sqrt(asfloat(_5351))) : _5305), 0.5f)) : _5305)) : _5305);
    // larp: the wide path (width above 10, class 0: _4915) as the PS5 build's filter takes it: the mean of the lane's
    // value and those of its eight lanes at dx, dy = +-2 whose linear depth is within 0.25% of its own (|1 - d/d0| < 0.0025),
    // divided by how many were taken. This build's console code adds the nine values with no test and no division and
    // stores the square root of the sum; the plain store here then saturated it to fully lit. As in b1eb5db361c10621.
    float _lqwide = asfloat(_5351);
    if (_4915)
    {
        int _lqx = int(_336 & 7u);
        int _lqy = int(_336 >> 3u);
        float _lqd0 = abs(_924);
        float _lqr0 = (_lqd0 == 0.0f) ? 0.0f : (1.0f / _lqd0);
        float _lqs = asfloat(_4854);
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
    _5379 = ((1u & _178) == 1u) ? (17u * uint(mad(15.0f, saturate(_lqwide), 0.5f))) : ((uint(mad(63.0f, saturate(_lqwide), 0.5f)) << 2u) | ((3u < _5371) ? 3u : _5371)); // larp (PS5-faithful): round(63 v) << 2 | class (see the trace passes' _lqf): plain visibility to the light draws within 3/255, and the class kept for the next frame's history; round(15 v) in both nibbles with 4-wide tiles
    if (_1103)
    {
        heap_RWTexture2D_float4(min(tl_1_288, NULL_SLOT))[uint2(_1103 ? (_328 | _1079) : _328, _1103 ? (_1078 + _1080) : _5351)] = float4(asfloat(_1103 ? _5379 : _5305), asfloat(_1103 ? _5379 : _1080), asfloat(_1103 ? _5379 : _1079), asfloat(_1103 ? _5379 : _1078));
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
