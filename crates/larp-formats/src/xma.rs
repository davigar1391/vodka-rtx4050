//! XMA2, the console's hardware audio codec: mono or stereo WMA Pro frames of
//! 512 samples per channel, packed into 2048-byte packets.
//!
//! A packet starts with a 32-bit header (MSB first): the number of frames
//! that begin in it (6 bits), the number of bits that finish the previous
//! frame before the first new one (15), metadata (3) and how many packets of
//! other streams follow before this stream's next packet (8). Every frame
//! starts with its length in bits (15) and ends with a "more frames" bit.
//!
//! The frame decoder follows FFmpeg's `wmaprodec.c` (LGPL-2.1-or-later, used
//! under GPL-3.0-or-later) restricted to what XMA needs: at most two
//! channels, four subframe sizes (512 down to 128), no LFE channel.

mod tables;

use std::sync::OnceLock;

use kernels::Kernels;
use tables::*;

pub const PACKET_BYTES: usize = 2048;
const PACKET_BITS: usize = PACKET_BYTES * 8;
const HEADER_BITS: usize = 32;
/// Samples per channel in one frame.
pub const FRAME_SAMPLES: usize = 512;
/// Samples per channel in one subframe, the unit of skips and loop ends.
pub const SUBFRAME_SAMPLES: usize = 128;
const LENGTH_BITS: u32 = 15;
/// 512 >> 2: the smallest subframe.
const MIN_SUBFRAME: usize = SUBFRAME_SAMPLES;
const BLOCK_SIZES: usize = 3;
const MAX_BANDS: usize = 29;
const MAX_SUBFRAMES: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Error(pub &'static str);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "XMA: {}", self.0)
    }
}

impl std::error::Error for Error {}

// Packets.

/// A packet's header fields.
#[derive(Debug, Clone, Copy)]
pub struct Packet {
    pub frames: u32,
    pub first_frame_bit: u32,
    pub skip: u32,
}

pub fn packet(data: &[u8], index: usize) -> Option<Packet> {
    let start = index.checked_mul(PACKET_BYTES)?;
    let b = data.get(start..)?.get(..4)?;
    let h = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
    Some(Packet {
        frames: h >> 26,
        first_frame_bit: (h >> 11) & 0x7fff,
        skip: h & 0xff,
    })
}

/// Metadata returned by [`read_frame_into`] and [`read_frame_into_with_cursor`].
#[derive(Debug, Clone, Copy)]
pub struct FrameMeta {
    pub bits: usize,
    /// Bit offset in the buffer where it starts, and where the next frame
    /// starts (`None` when the buffer has no further frame).
    pub start: usize,
    pub next: Option<usize>,
}

/// Cached within-packet frame index from sequential
/// [`read_frame_into_with_cursor`] calls so advancing within a packet is `O(1)`
/// instead of rescanning from `first_frame_bit` on every frame (LarpCity `#3828`).
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PacketCursor {
    data_ptr: usize,
    data_len: usize,
    expected_bit: Option<usize>,
    packet_index: usize,
    frame_index: Option<u32>,
}

/// One frame's bits gathered out of its packets.
#[derive(Debug, Clone)]
pub struct Frame {
    /// The frame from its length field on, MSB first.
    pub data: Vec<u8>,
    pub bits: usize,
    /// Bit offset in the buffer where it starts, and where the next frame
    /// starts (`None` when the buffer has no further frame).
    pub start: usize,
    pub next: Option<usize>,
}

/// Bit positions in a buffer of packets, skipping each packet's header and
/// the packets of other streams.
struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl Cursor<'_> {
    fn bit(&mut self) -> Option<u32> {
        if self.pos.is_multiple_of(PACKET_BITS) {
            // Leaving a packet: jump over the other streams' packets.
            let previous = self.pos / PACKET_BITS;
            if previous > 0 {
                let skip = packet(self.data, previous - 1)?.skip as usize;
                self.pos = (previous + skip) * PACKET_BITS;
            }
            self.pos += HEADER_BITS;
        }
        let byte = *self.data.get(self.pos / 8)?;
        let bit = (byte >> (7 - self.pos % 8)) & 1;
        self.pos += 1;
        Some(bit as u32)
    }

    #[inline(always)]
    fn bits(&mut self, n: u32) -> Option<u32> {
        if n == 0 {
            return Some(0);
        }
        let in_packet = self.pos % PACKET_BITS;
        if n <= 24
            && in_packet > 0
            && in_packet + (n as usize) <= PACKET_BITS
            && let Some(chunk) = self.data.get((self.pos >> 3)..(self.pos >> 3) + 4)
        {
            let shift = self.pos & 7;
            let raw = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            self.pos += n as usize;
            return Some((raw << shift) >> (32 - n));
        }
        (0..n).try_fold(0, |v, _| Some(v << 1 | self.bit()?))
    }
}

/// Reads the frame starting at bit `start` into `out` (cleared and reused),
/// returning its length and next-frame offset.
pub fn read_frame_into(data: &[u8], start: usize, out: &mut Vec<u8>) -> Option<FrameMeta> {
    read_frame_into_inner(data, start, out, None).map(|(meta, _)| meta)
}

/// Sequential variant of [`read_frame_into`] that carries the within-packet
/// frame index in `cursor` across consecutive frames, avoiding `O(frames^2)`
/// rescans per packet while matching [`read_frame_into`] identically on seeks
/// or buffer changes.
pub fn read_frame_into_with_cursor(
    data: &[u8],
    start: usize,
    out: &mut Vec<u8>,
    cursor: &mut PacketCursor,
) -> Option<FrameMeta> {
    let packet_index = start / PACKET_BITS;
    let known_index = if cursor.data_ptr == data.as_ptr() as usize
        && cursor.data_len == data.len()
        && cursor.expected_bit == Some(start)
        && cursor.packet_index == packet_index
    {
        cursor.frame_index
    } else {
        None
    };
    let Some((meta, next_frame_index)) = read_frame_into_inner(data, start, out, known_index)
    else {
        *cursor = PacketCursor::default();
        return None;
    };
    *cursor = match meta.next {
        Some(next_bit) => {
            let next_packet = next_bit / PACKET_BITS;
            PacketCursor {
                data_ptr: data.as_ptr() as usize,
                data_len: data.len(),
                expected_bit: Some(next_bit),
                packet_index: next_packet,
                frame_index: if next_packet == packet_index {
                    next_frame_index
                } else {
                    None
                },
            }
        }
        None => PacketCursor::default(),
    };
    Some(meta)
}

fn read_frame_into_inner(
    data: &[u8],
    start: usize,
    out: &mut Vec<u8>,
    known_index: Option<u32>,
) -> Option<(FrameMeta, Option<u32>)> {
    out.clear();
    let mut cursor = Cursor { data, pos: start };
    let bits = cursor.bits(LENGTH_BITS)? as usize;
    if bits <= LENGTH_BITS as usize || bits == 0x7fff {
        return None;
    }
    out.reserve(bits.div_ceil(8));
    cursor.pos = start;
    for _ in 0..bits / 8 {
        out.push(cursor.bits(8)? as u8);
    }
    let tail = (bits % 8) as u32;
    if tail != 0 {
        out.push((cursor.bits(tail)? as u8) << (8 - tail));
    }
    let end = cursor.pos;
    let (next, next_frame_index) = next_frame_indexed(data, start, end, known_index);
    Some((FrameMeta { bits, start, next }, next_frame_index))
}

/// Reads the frame starting at bit `start` (a frame start inside a packet's
/// payload) of `data`, a buffer of whole packets of one stream.
pub fn read_frame(data: &[u8], start: usize) -> Option<Frame> {
    let mut out = Vec::new();
    let meta = read_frame_into(data, start, &mut out)?;
    Some(Frame {
        data: out,
        bits: meta.bits,
        start: meta.start,
        next: meta.next,
    })
}

/// Where the frame after the one at `start`..`end` begins: right after it,
/// unless it was the last frame to begin in its packet and the rest of that
/// packet is padding.
fn next_frame_indexed(
    data: &[u8],
    start: usize,
    end: usize,
    known_index: Option<u32>,
) -> (Option<usize>, Option<u32>) {
    let index = start / PACKET_BITS;
    let Some(header) = packet(data, index) else {
        return (None, None);
    };
    let first_frame_at = index * PACKET_BITS + HEADER_BITS + header.first_frame_bit as usize;
    let number = if let Some(known) = known_index {
        known
    } else {
        let mut at = first_frame_at;
        let mut number = 0u32;
        let packet_end = (index + 1) * PACKET_BITS;
        while at < start {
            let bits = if at + LENGTH_BITS as usize <= packet_end
                && let Some(chunk) = data.get(at >> 3..(at >> 3) + 4)
            {
                let raw = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                ((raw << (at & 7)) >> (32 - LENGTH_BITS)) as usize
            } else {
                let mut cursor = Cursor { data, pos: at };
                let Some(bits) = cursor.bits(LENGTH_BITS) else {
                    return (None, None);
                };
                bits as usize
            };
            if bits <= LENGTH_BITS as usize || bits == 0x7fff {
                return (None, None);
            }
            at += bits;
            number += 1;
        }
        number
    };
    let last = number + 1 >= header.frames;
    let mut end = end;
    let end_packet = end / PACKET_BITS;
    let ends_in_packet_without_frames = if end_packet != index && !end.is_multiple_of(PACKET_BITS) {
        let Some(p) = packet(data, end_packet) else {
            return (None, None);
        };
        p.frames == 0
    } else {
        false
    };
    let jumped = end.is_multiple_of(PACKET_BITS)
        || (last && end_packet == index)
        || ends_in_packet_without_frames;
    if jumped {
        let last_packet = (end - 1) / PACKET_BITS;
        let skip = if last_packet == index {
            header.skip
        } else {
            let Some(p) = packet(data, last_packet) else {
                return (None, None);
            };
            p.skip
        } as usize;
        let mut next = last_packet + 1 + skip;
        let Some(mut header) = packet(data, next) else {
            return (None, None);
        };
        while header.frames == 0 {
            next += 1 + header.skip as usize;
            let Some(next_header) = packet(data, next) else {
                return (None, None);
            };
            header = next_header;
        }
        end = next * PACKET_BITS + HEADER_BITS + header.first_frame_bit as usize;
    }
    let next = (end / 8 < data.len()).then_some(end);
    let next_cursor_index = (!jumped && end_packet == index && start >= first_frame_at)
        .then(|| number.checked_add(1))
        .flatten();
    (next, next_cursor_index)
}

// Bitstream reading inside a frame.

struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
    end: usize,
}

impl Bits<'_> {
    fn peek32(&self) -> u32 {
        let mut v = 0u64;
        let byte = self.pos / 8;
        for i in 0..5 {
            v = v << 8 | *self.data.get(byte + i).unwrap_or(&0) as u64;
        }
        (v << (24 + self.pos % 8) >> 32) as u32
    }

    fn read(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        let v = self.peek32() >> (32 - n);
        self.pos += n as usize;
        v
    }

    fn bit(&mut self) -> bool {
        self.read(1) != 0
    }

    fn signed(&mut self, n: u32) -> i32 {
        ((self.read(n) << (32 - n)) as i32) >> (32 - n)
    }

    fn consumed(&self) -> usize {
        self.pos
    }

    fn overread(&self) -> bool {
        self.pos > self.end
    }
}

/// First-level VLC lookup width in bits (2048 entries x 4 bytes = 8 KiB/table).
const VLC_PRIMARY_BITS: usize = 11;
const VLC_SUBTABLE_FLAG: u32 = 0x8000_0000;
const VLC_SYM_BIAS: i32 = 128;

/// A two-level O(1) prefix code table built like FFmpeg's `ff_vlc_init_from_lengths`:
/// codes are handed out in table order, each the next free one of its length.
struct Vlc {
    /// Packed primary entries: leaf `(len << 24) | ((sym + VLC_SYM_BIAS) & 0x00ff_ffff)`,
    /// or subtable `VLC_SUBTABLE_FLAG | (sub_bits << 24) | (base & 0x00ff_ffff)`.
    primary: [u32; 1 << VLC_PRIMARY_BITS],
    sub: Vec<u32>,
}

impl Vlc {
    fn new(entries: impl Iterator<Item = (i32, u8)>) -> Vlc {
        let mut code = 0u64;
        let mut codes = Vec::new();
        for (symbol, len) in entries {
            codes.push((code as u32, len, symbol));
            code += 1 << (32 - len);
        }
        let mut primary = [0u32; 1 << VLC_PRIMARY_BITS];
        let mut sub = Vec::new();
        let pack_leaf = |sym: i32, len: u8| -> u32 {
            debug_assert!(len > 0 && len < 64);
            let biased = sym + VLC_SYM_BIAS;
            debug_assert!((0..0x0100_0000).contains(&biased));
            (u32::from(len) << 24) | (biased as u32)
        };
        let n = codes.len();
        let bucket_shift = 32 - VLC_PRIMARY_BITS;
        let mut idx = 0usize;
        for (p, slot) in primary.iter_mut().enumerate() {
            let lo = (p as u64) << bucket_shift;
            let hi = ((p + 1) as u64) << bucket_shift;
            while idx + 1 < n && u64::from(codes[idx + 1].0) <= lo {
                idx += 1;
            }
            let next_start = if idx + 1 < n {
                u64::from(codes[idx + 1].0)
            } else {
                1u64 << 32
            };
            if next_start >= hi {
                *slot = pack_leaf(codes[idx].2, codes[idx].1);
                continue;
            }
            let mut j = idx;
            let mut max_len = 0u8;
            while j < n && u64::from(codes[j].0) < hi {
                max_len = max_len.max(codes[j].1);
                j += 1;
            }
            let sub_bits = usize::from(max_len) - VLC_PRIMARY_BITS;
            let sub_len = 1usize << sub_bits;
            let base = sub.len();
            sub.resize(base + sub_len, 0);
            let sub_shift = 32 - usize::from(max_len);
            let mut k = idx;
            while k < j {
                let start = u64::from(codes[k].0).max(lo);
                let end = if k + 1 < n {
                    u64::from(codes[k + 1].0)
                } else {
                    1u64 << 32
                }
                .min(hi);
                let a = ((start - lo) >> sub_shift) as usize;
                let b = ((end - lo) >> sub_shift) as usize;
                let entry = pack_leaf(codes[k].2, codes[k].1);
                sub[base + a..base + b].fill(entry);
                k += 1;
            }
            *slot = VLC_SUBTABLE_FLAG | ((sub_bits as u32) << 24) | (base as u32);
        }
        Vlc { primary, sub }
    }

    #[inline(always)]
    fn read(&self, bits: &mut Bits) -> i32 {
        let v = bits.peek32();
        let p = (v >> (32 - VLC_PRIMARY_BITS)) as usize;
        let mut e = self.primary[p];
        if e & VLC_SUBTABLE_FLAG != 0 {
            let sub_bits = (e >> 24) & 0x7f;
            let base = (e & 0x00ff_ffff) as usize;
            let idx = ((v << VLC_PRIMARY_BITS) >> (32 - sub_bits)) as usize;
            e = self.sub[base + idx];
        }
        bits.pos += (e >> 24) as usize;
        (e & 0x00ff_ffff) as i32 - VLC_SYM_BIAS
    }
}

const QUANT_MIN: i32 = -64;
const QUANT_LEN: usize = 320;

fn quant_table() -> &'static [f32; QUANT_LEN] {
    static QUANT: OnceLock<[f32; QUANT_LEN]> = OnceLock::new();
    QUANT.get_or_init(|| {
        std::array::from_fn(|i| 10f32.powf((i as i32 + QUANT_MIN) as f32 / 20.0))
    })
}

struct Codes {
    scale: Vlc,
    scale_rl: Vlc,
    coef: [Vlc; 2],
    vec4: Vlc,
    vec2: Vlc,
    vec1: Vlc,
}

fn codes() -> &'static Codes {
    static CODES: OnceLock<Codes> = OnceLock::new();
    CODES.get_or_init(|| {
        let pairs = |t: &'static [(u16, u8)], offset: i32| {
            Vlc::new(t.iter().map(move |&(s, l)| (s as i32 + offset, l)))
        };
        Codes {
            scale: pairs(&SCALE, -60),
            scale_rl: pairs(&SCALE_RL, 0),
            coef: [
                Vlc::new(COEF0_SYMS.iter().zip(COEF0_LENS).map(|(&s, l)| (s as i32, l))),
                pairs(&COEF1, 0),
            ],
            vec4: Vlc::new(VEC4_SYMS.iter().zip(VEC4_LENS).map(|(&s, l)| (s as i32 - 1, l))),
            vec2: pairs(&VEC2, -1),
            vec1: pairs(&VEC1, 0),
        }
    })
}

/// `ff_wma_get_large_val`.
fn large_value(bits: &mut Bits) -> u32 {
    let mut n = 8;
    if bits.bit() {
        n += 8;
        if bits.bit() {
            n += 8;
            if bits.bit() {
                n += 7;
            }
        }
    }
    bits.read(n)
}

fn log2(v: usize) -> u32 {
    usize::BITS - 1 - v.max(1).leading_zeros()
}

// The inverse transform.

/// Half-length inverse MDCT as FFmpeg defines it (`av_tx` MDCT, inverse):
/// `n` coefficients to the middle `n` samples of the 2n-sample window,
/// negated and scaled by `scale`. Computed as a DCT-IV through an
/// n/2-point complex FFT.
fn imdct_half(input: &[f32], out: &mut [f32], scale: f32, kernels: Kernels) {
    let n = input.len();
    if n < 2 {
        return;
    }
    let m = n / 2;
    let built;
    let rotations = match rotations().get(log2(n).wrapping_sub(7) as usize) {
        Some(plan) => plan,
        None => {
            built = Rotations::new(n);
            &built
        }
    };
    match m {
        64 => {
            let (mut re, mut im) = ([0f64; 64], [0f64; 64]);
            imdct_half_inner(input, out, scale, rotations, &mut re, &mut im, kernels);
        }
        128 => {
            let (mut re, mut im) = ([0f64; 128], [0f64; 128]);
            imdct_half_inner(input, out, scale, rotations, &mut re, &mut im, kernels);
        }
        256 => {
            let (mut re, mut im) = ([0f64; 256], [0f64; 256]);
            imdct_half_inner(input, out, scale, rotations, &mut re, &mut im, kernels);
        }
        _ => imdct_half_heap(input, out, scale, rotations, m, kernels),
    }
}

#[cold]
#[inline(never)]
fn imdct_half_heap(
    input: &[f32],
    out: &mut [f32],
    scale: f32,
    rotations: &Rotations,
    m: usize,
    kernels: Kernels,
) {
    let mut re = vec![0f64; m];
    let mut im = vec![0f64; m];
    imdct_half_inner(input, out, scale, rotations, &mut re, &mut im, kernels);
}

#[inline(always)]
fn imdct_half_inner(
    input: &[f32],
    out: &mut [f32],
    scale: f32,
    rotations: &Rotations,
    re: &mut [f64],
    im: &mut [f64],
    kernels: Kernels,
) {
    let m = re.len();
    let n = m * 2;
    let input = &input[..n];
    let out = &mut out[..n];
    let im = &mut im[..m];
    // Pre-rotation, each point stored at its bit-reversed place, which is
    // where the FFT's input permutation would move it.
    let pre = rotations
        .pre_re
        .iter()
        .zip(&rotations.pre_im)
        .zip(&rotations.reversed);
    for ((front, back), ((&c, &s), &to)) in input
        .chunks_exact(2)
        .zip(input.chunks_exact(2).rev())
        .zip(pre)
    {
        let (a, b) = (front[0] as f64, back[1] as f64);
        re[to] = a * c - b * s;
        im[to] = a * s + b * c;
    }
    rotations.butterflies(re, im, kernels);
    if m.is_multiple_of(2) {
        let half = m / 2;
        let (out_lo, out_hi) = out.split_at_mut(m);
        let (re0, re1) = re.split_at(half);
        let (im0, im1) = im.split_at(half);
        let (pr0, pr1) = rotations.post_re[..m].split_at(half);
        let (pi0, pi1) = rotations.post_im[..m].split_at(half);
        for ((((lo, hi), (&re_k, &im_k)), &c), &s) in out_lo
            .chunks_exact_mut(2)
            .zip(out_hi.chunks_exact_mut(2).rev())
            .zip(re0.iter().zip(im0))
            .zip(pr0)
            .zip(pi0)
        {
            let (wr, wi) = (re_k * c - im_k * s, re_k * s + im_k * c);
            // DCT-IV: c[2k] = Re, c[n-1-2k] = -Im; output j is c[n-1-j].
            hi[1] = (wr as f32) * scale;
            lo[0] = -(wi as f32) * scale;
        }
        for ((((hi, lo), (&re_k, &im_k)), &c), &s) in out_hi
            .chunks_exact_mut(2)
            .zip(out_lo.chunks_exact_mut(2).rev())
            .zip(re1.iter().zip(im1))
            .zip(pr1)
            .zip(pi1)
        {
            let (wr, wi) = (re_k * c - im_k * s, re_k * s + im_k * c);
            lo[1] = (wr as f32) * scale;
            hi[0] = -(wi as f32) * scale;
        }
    } else {
        let post = rotations.post_re.iter().zip(&rotations.post_im);
        for (k, ((&re_k, &im_k), (&c, &s))) in re.iter().zip(im.iter()).zip(post).enumerate() {
            let (wr, wi) = (re_k * c - im_k * s, re_k * s + im_k * c);
            out[n - 1 - 2 * k] = (wr as f32) * scale;
            out[2 * k] = -(wi as f32) * scale;
        }
    }
}

// Cached pre/post-rotations and FFT twiddles for each XMA subframe size.
struct Rotations {
    pre_re: Vec<f64>,
    pre_im: Vec<f64>,
    post_re: Vec<f64>,
    post_im: Vec<f64>,
    reversed: Vec<usize>,
    twiddle_re: Vec<f64>,
    twiddle_im: Vec<f64>,
}

fn rotations() -> &'static [Rotations; BLOCK_SIZES] {
    static PLANS: OnceLock<[Rotations; BLOCK_SIZES]> = OnceLock::new();
    PLANS.get_or_init(|| std::array::from_fn(|i| Rotations::new(MIN_SUBFRAME << i)))
}

impl Rotations {
    fn new(n: usize) -> Self {
        use std::f64::consts::PI;

        let m = n / 2;
        let (pre_im, pre_re) = (0..m)
            .map(|k| (-PI * k as f64 / n as f64).sin_cos())
            .unzip();
        let (post_im, post_re) = (0..m)
            .map(|k| (-PI * (4 * k + 1) as f64 / (4 * n) as f64).sin_cos())
            .unzip();
        let reversed = (0..m)
            .map(|k| {
                k.reverse_bits()
                    .checked_shr(usize::BITS - log2(m))
                    .unwrap_or(0)
            })
            .collect();
        let (mut twiddle_re, mut twiddle_im) =
            (Vec::with_capacity(m - 1), Vec::with_capacity(m - 1));
        for stage in 0..log2(m) {
            let half = 1 << stage;
            for k in 0..half {
                let (sin, cos) = (-PI * k as f64 / half as f64).sin_cos();
                twiddle_re.push(cos);
                twiddle_im.push(sin);
            }
        }
        Self {
            pre_re,
            pre_im,
            post_re,
            post_im,
            reversed,
            twiddle_re,
            twiddle_im,
        }
    }

    /// In-place radix-2 forward DFT on points in bit-reversed order.
    fn butterflies(&self, re: &mut [f64], im: &mut [f64], kernels: Kernels) {
        let m = re.len().min(im.len());
        if m < 2 {
            return;
        }
        let re = &mut re[..m];
        let im = &mut im[..m];
        // Stage len = 2 (half = 1): twiddle is (1.0, 0.0).
        for (rc, ic) in re.chunks_exact_mut(2).zip(im.chunks_exact_mut(2)) {
            let (ar, br) = (rc[0], rc[1]);
            let (ai, bi) = (ic[0], ic[1]);
            rc[0] = ar + br;
            rc[1] = ar - br;
            ic[0] = ai + bi;
            ic[1] = ai - bi;
        }
        if m >= 4 {
            // Stage len = 4 (half = 2): two butterflies per block.
            let (cr0, ci0) = (self.twiddle_re[1], self.twiddle_im[1]);
            let (cr1, ci1) = (self.twiddle_re[2], self.twiddle_im[2]);
            for (rc, ic) in re.chunks_exact_mut(4).zip(im.chunks_exact_mut(4)) {
                let (tr0, ti0) = (rc[2] * cr0 - ic[2] * ci0, rc[2] * ci0 + ic[2] * cr0);
                let (tr1, ti1) = (rc[3] * cr1 - ic[3] * ci1, rc[3] * ci1 + ic[3] * cr1);
                let (ar0, ai0) = (rc[0], ic[0]);
                let (ar1, ai1) = (rc[1], ic[1]);
                rc[0] = ar0 + tr0;
                ic[0] = ai0 + ti0;
                rc[2] = ar0 - tr0;
                ic[2] = ai0 - ti0;
                rc[1] = ar1 + tr1;
                ic[1] = ai1 + ti1;
                rc[3] = ar1 - tr1;
                ic[3] = ai1 - ti1;
            }
        }
        kernels.late_stages(self, re, im);
    }

    #[inline(always)]
    fn late_stages(
        &self,
        re: &mut [f64],
        im: &mut [f64],
        block: impl Fn(&mut [f64], &mut [f64], &mut [f64], &mut [f64], &[f64], &[f64]),
    ) {
        let m = re.len();
        let mut len = 8;
        while len <= m {
            let half = len / 2;
            let wr = &self.twiddle_re[half - 1..][..half];
            let wi = &self.twiddle_im[half - 1..][..half];
            for (rc, ic) in re.chunks_exact_mut(len).zip(im.chunks_exact_mut(len)) {
                let (are, bre) = rc.split_at_mut(half);
                let (aim, bim) = ic.split_at_mut(half);
                block(are, aim, bre, bim, wr, wi);
            }
            len <<= 1;
        }
    }
}

#[inline(always)]
fn butterfly_block(
    are: &mut [f64],
    aim: &mut [f64],
    bre: &mut [f64],
    bim: &mut [f64],
    wr: &[f64],
    wi: &[f64],
) {
    let len = are
        .len()
        .min(aim.len())
        .min(bre.len())
        .min(bim.len())
        .min(wr.len())
        .min(wi.len());
    let are = &mut are[..len];
    let aim = &mut aim[..len];
    let bre = &mut bre[..len];
    let bim = &mut bim[..len];
    let wr = &wr[..len];
    let wi = &wi[..len];
    for k in 0..len {
        let (ar, ai) = (are[k], aim[k]);
        let (br, bi) = (bre[k], bim[k]);
        let (cr, ci) = (wr[k], wi[k]);
        let (tr, ti) = (br * cr - bi * ci, br * ci + bi * cr);
        bre[k] = ar - tr;
        bim[k] = ai - ti;
        are[k] = ar + tr;
        aim[k] = ai + ti;
    }
}

/// Select once per process and keep the choice with the decoder. Only
/// `select` can construct the accelerated variant, including in tests.
mod kernels {
    use super::{OnceLock, Rotations};
    #[cfg(target_arch = "x86_64")]
    use std::arch::x86_64::*;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct Kernels {
        #[cfg(target_arch = "x86_64")]
        avx2_fma: bool,
    }

    impl Kernels {
        pub(super) fn configured() -> Self {
            static KERNELS: OnceLock<Kernels> = OnceLock::new();
            *KERNELS.get_or_init(|| Self::select(std::env::var("LARP_XMA_SIMD").ok().as_deref()))
        }

        pub(super) fn select(_setting: Option<&str>) -> Self {
            Self {
                #[cfg(target_arch = "x86_64")]
                avx2_fma: _setting.map(str::trim) != Some("0")
                    && is_x86_feature_detected!("avx2")
                    && is_x86_feature_detected!("fma"),
            }
        }

        pub(super) fn late_stages(self, plan: &Rotations, re: &mut [f64], im: &mut [f64]) {
            #[cfg(target_arch = "x86_64")]
            if self.avx2_fma {
                // SAFETY: select checked both features before enabling this path.
                return unsafe { fft_avx2(plan, re, im) };
            }
            plan.late_stages(re, im, super::butterfly_block);
        }

        pub(super) fn window_overlap(self, block: &mut [f32], window: &[f32]) {
            #[cfg(target_arch = "x86_64")]
            if self.avx2_fma {
                // SAFETY: same feature check as for the FFT.
                return unsafe { window_avx2(block, window) };
            }
            super::window_overlap(block, window);
        }
    }

    // Enter the target-feature function once for all stages. From stage
    // length eight onward each half is a multiple of four complex points.
    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2,fma")]
    unsafe fn fft_avx2(plan: &Rotations, re: &mut [f64], im: &mut [f64]) {
        plan.late_stages(re, im, |ar, ai, br, bi, wr, wi| {
            for (((((ar, ai), br), bi), wr), wi) in ar
                .chunks_exact_mut(4)
                .zip(ai.chunks_exact_mut(4))
                .zip(br.chunks_exact_mut(4))
                .zip(bi.chunks_exact_mut(4))
                .zip(wr.chunks_exact(4))
                .zip(wi.chunks_exact(4))
            {
                // SAFETY: each chunk contains exactly four doubles, and
                // the mutable halves are disjoint. No alignment required.
                unsafe {
                    let a = _mm256_loadu_pd(ar.as_ptr());
                    let b = _mm256_loadu_pd(ai.as_ptr());
                    let c = _mm256_loadu_pd(br.as_ptr());
                    let d = _mm256_loadu_pd(bi.as_ptr());
                    let r = _mm256_loadu_pd(wr.as_ptr());
                    let i = _mm256_loadu_pd(wi.as_ptr());
                    // Preserve exact scalar f64 rounding across multiply and add/sub.
                    let tr = _mm256_sub_pd(_mm256_mul_pd(c, r), _mm256_mul_pd(d, i));
                    let ti = _mm256_add_pd(_mm256_mul_pd(c, i), _mm256_mul_pd(d, r));
                    _mm256_storeu_pd(br.as_mut_ptr(), _mm256_sub_pd(a, tr));
                    _mm256_storeu_pd(bi.as_mut_ptr(), _mm256_sub_pd(b, ti));
                    _mm256_storeu_pd(ar.as_mut_ptr(), _mm256_add_pd(a, tr));
                    _mm256_storeu_pd(ai.as_mut_ptr(), _mm256_add_pd(b, ti));
                }
            }
        });
    }

    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2,fma")]
    unsafe fn window_avx2(block: &mut [f32], window: &[f32]) {
        let half = block.len() / 2;
        let (left, right) = block[..2 * half].split_at_mut(half);
        let (wl, wr) = window[..2 * half].split_at(half);
        let reverse = _mm256_setr_epi32(7, 6, 5, 4, 3, 2, 1, 0);
        for (((l, r), wi), wj) in left
            .chunks_exact_mut(8)
            .zip(right.rchunks_exact_mut(8))
            .zip(wl.chunks_exact(8))
            .zip(wr.rchunks_exact(8))
        {
            // SAFETY: four full eight-float chunks, disjoint outputs,
            // unaligned loads and stores. Read both sides before writing.
            unsafe {
                let a = _mm256_loadu_ps(l.as_ptr());
                let b = _mm256_permutevar8x32_ps(_mm256_loadu_ps(r.as_ptr()), reverse);
                let i = _mm256_loadu_ps(wi.as_ptr());
                let j = _mm256_permutevar8x32_ps(_mm256_loadu_ps(wj.as_ptr()), reverse);
                // Preserve scalar f32 rounding immediately before PCM conversion.
                let lo = _mm256_sub_ps(_mm256_mul_ps(a, j), _mm256_mul_ps(b, i));
                let hi = _mm256_add_ps(_mm256_mul_ps(a, i), _mm256_mul_ps(b, j));
                _mm256_storeu_ps(l.as_mut_ptr(), lo);
                _mm256_storeu_ps(r.as_mut_ptr(), _mm256_permutevar8x32_ps(hi, reverse));
            }
        }
        // Unpaired last samples stay untouched, just as in the scalar path.
        if !half.is_multiple_of(8) {
            let done = half / 8 * 8;
            let middle = done..2 * half - done;
            super::window_overlap(&mut block[middle.clone()], &window[middle]);
        }
    }
}

/// `ff_sine_windows`: the rising half of a sine window of length `n`.
fn sine_window(n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| ((i as f64 + 0.5) * std::f64::consts::PI / (2.0 * n as f64)).sin() as f32)
        .collect()
}

// The frame decoder.

#[derive(Clone)]
struct Channel {
    prev_block_len: usize,
    transmit_coefs: bool,
    num_subframes: usize,
    subframe_len: [usize; MAX_SUBFRAMES],
    cur_subframe: usize,
    decoded_samples: usize,
    quant_step: i32,
    reuse_sf: bool,
    scale_factor_step: i32,
    max_scale_factor: i32,
    saved_scale_factors: [[i32; MAX_BANDS]; 2],
    scale_factor_idx: usize,
    /// Which of the two saved sets is in use for this subframe.
    scale_factors: usize,
    table_idx: usize,
    num_vec_coeffs: usize,
    coeffs: [f32; FRAME_SAMPLES],
    /// The frame's output, then half a frame of overlap for the next one.
    out: [f32; FRAME_SAMPLES + FRAME_SAMPLES / 2],
}

impl Channel {
    fn new() -> Self {
        Channel {
            prev_block_len: FRAME_SAMPLES,
            transmit_coefs: false,
            num_subframes: 0,
            subframe_len: [0; MAX_SUBFRAMES],
            cur_subframe: 0,
            decoded_samples: 0,
            quant_step: 0,
            reuse_sf: false,
            scale_factor_step: 1,
            max_scale_factor: 0,
            saved_scale_factors: [[0; MAX_BANDS]; 2],
            scale_factor_idx: 0,
            scale_factors: 0,
            table_idx: 0,
            num_vec_coeffs: 0,
            coeffs: [0.0; FRAME_SAMPLES],
            out: [0.0; FRAME_SAMPLES + FRAME_SAMPLES / 2],
        }
    }
}

/// Decodes the frames of one mono or stereo stream.
#[derive(Clone)]
pub struct Decoder {
    kernels: Kernels,
    channels: usize,
    num_sfb: [usize; BLOCK_SIZES],
    sfb_offsets: [[usize; MAX_BANDS + 1]; BLOCK_SIZES],
    sf_offsets: [[[usize; MAX_BANDS]; BLOCK_SIZES]; BLOCK_SIZES],
    ch: [Channel; 2],
    // Per subframe.
    subframe_len: usize,
    channels_for_cur_subframe: usize,
    channel_indexes: [usize; 2],
    num_bands: usize,
    table_idx: usize,
    esc_len: u32,
    transmit_num_vec_coeffs: bool,
    transform: bool,
    transform_band: [bool; MAX_BANDS],
    parsed_all_subframes: bool,
}

/// What the decoder needs from the stream format: the channel count and
/// the sample rate, which sets the scale factor band layout.
impl Decoder {
    pub fn new(channels: usize, sample_rate: u32) -> Decoder {
        let channels = channels.clamp(1, 2);
        let rate = match sample_rate {
            r if r > 44_100 => 48_000,
            r if r > 32_000 => 44_100,
            r if r > 24_000 => 32_000,
            _ => 24_000,
        };
        let mut sfb_offsets = [[0usize; MAX_BANDS + 1]; BLOCK_SIZES];
        let mut num_sfb = [0usize; BLOCK_SIZES];
        for i in 0..BLOCK_SIZES {
            let subframe_len = FRAME_SAMPLES >> i;
            let offsets = &mut sfb_offsets[i];
            let mut band = 1;
            for &freq in CRITICAL_FREQ.iter().take(MAX_BANDS - 1) {
                if offsets[band - 1] >= subframe_len {
                    break;
                }
                let offset = ((subframe_len * 2 * freq as usize) / rate + 2) & !3;
                if offset > offsets[band - 1] {
                    offsets[band] = offset;
                    band += 1;
                }
                if offset >= subframe_len {
                    break;
                }
            }
            offsets[band - 1] = subframe_len;
            num_sfb[i] = band - 1;
        }
        let mut sf_offsets = [[[0usize; MAX_BANDS]; BLOCK_SIZES]; BLOCK_SIZES];
        for i in 0..BLOCK_SIZES {
            for b in 0..num_sfb[i] {
                let offset = ((sfb_offsets[i][b] + sfb_offsets[i][b + 1] - 1) << i) >> 1;
                for x in 0..BLOCK_SIZES {
                    let mut v = 0;
                    while v + 1 < MAX_BANDS && (sfb_offsets[x][v + 1] << x) < offset {
                        v += 1;
                    }
                    sf_offsets[i][x][b] = v;
                }
            }
        }
        Decoder {
            kernels: Kernels::configured(),
            channels,
            num_sfb,
            sfb_offsets,
            sf_offsets,
            ch: [Channel::new(), Channel::new()],
            subframe_len: FRAME_SAMPLES,
            channels_for_cur_subframe: 0,
            channel_indexes: [0, 1],
            num_bands: 0,
            table_idx: 0,
            esc_len: 0,
            transmit_num_vec_coeffs: false,
            transform: false,
            transform_band: [false; MAX_BANDS],
            parsed_all_subframes: false,
        }
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    /// Forgets the overlap with earlier frames (a new stream or a seek).
    pub fn reset(&mut self) {
        self.ch = [Channel::new(), Channel::new()];
    }

    /// Decodes one frame (`frame.data`, `frame.bits`) and appends
    /// `FRAME_SAMPLES` interleaved samples per channel to `out`.
    pub fn decode(&mut self, data: &[u8], bits: usize, out: &mut Vec<i16>) -> Result<(), Error> {
        let mut b = Bits {
            data,
            pos: 0,
            end: bits,
        };
        let len = b.read(LENGTH_BITS) as usize;
        let result = self.frame(&mut b, len);
        if result.is_err() {
            // Whatever the frame held is lost; keep the stream's timing.
            for c in 0..self.channels {
                self.ch[c].out = [0.0; FRAME_SAMPLES + FRAME_SAMPLES / 2];
            }
        }
        for i in 0..FRAME_SAMPLES {
            for c in 0..self.channels {
                out.push(to_i16(self.ch[c].out[i]));
            }
        }
        for c in 0..self.channels {
            self.ch[c].out.copy_within(FRAME_SAMPLES.., 0);
        }
        result
    }

    /// The overlap left after the last frame, then silence: half a frame of
    /// samples per channel.
    pub fn flush(&mut self, out: &mut Vec<i16>) {
        for i in 0..FRAME_SAMPLES / 2 {
            for c in 0..self.channels {
                out.push(to_i16(self.ch[c].out[i]));
            }
        }
        self.reset();
    }

    fn frame(&mut self, b: &mut Bits, len: usize) -> Result<(), Error> {
        self.tile_header(b)?;
        // Post-processing transform.
        if self.channels > 1 && b.bit() && b.bit() {
            b.read((self.channels * self.channels * 4) as u32);
        }
        // Dynamic range compression gain, unused.
        b.read(8);
        if b.bit() {
            // Trim at start and end, which only WMA Pro files apply.
            if b.bit() {
                b.read(log2(FRAME_SAMPLES * 2));
            }
            if b.bit() {
                b.read(log2(FRAME_SAMPLES * 2));
            }
        }
        self.parsed_all_subframes = false;
        for c in 0..self.channels {
            let ch = &mut self.ch[c];
            ch.decoded_samples = 0;
            ch.cur_subframe = 0;
            ch.reuse_sf = false;
        }
        while !self.parsed_all_subframes {
            self.subframe(b)?;
        }
        // FFmpeg flags `len != consumed + 2` but keeps the samples; so do we.
        if b.overread() || b.consumed() > len {
            return Err(Error("frame overread"));
        }
        Ok(())
    }

    fn subframe_length(&self, b: &mut Bits, offset: usize) -> Result<usize, Error> {
        if offset == FRAME_SAMPLES - MIN_SUBFRAME {
            return Ok(MIN_SUBFRAME);
        }
        // Four subframe sizes: a 1-bit "not maximal", then 1 bit of shift.
        let shift = if b.bit() { 1 + b.read(1) } else { 0 };
        let len = FRAME_SAMPLES >> shift;
        if len < MIN_SUBFRAME {
            return Err(Error("subframe length"));
        }
        Ok(len)
    }

    fn tile_header(&mut self, b: &mut Bits) -> Result<(), Error> {
        let mut num_samples = [0usize; 2];
        let mut contains = [false; 2];
        let mut channels_for_cur_subframe = self.channels;
        let mut min_channel_len = 0;
        for c in 0..self.channels {
            self.ch[c].num_subframes = 0;
        }
        let fixed = b.bit();
        loop {
            for c in 0..self.channels {
                contains[c] = num_samples[c] == min_channel_len
                    && (fixed
                        || channels_for_cur_subframe == 1
                        || min_channel_len == FRAME_SAMPLES - MIN_SUBFRAME
                        || b.bit());
            }
            let subframe_len = self.subframe_length(b, min_channel_len)?;
            min_channel_len += subframe_len;
            for c in 0..self.channels {
                let ch = &mut self.ch[c];
                if contains[c] {
                    if ch.num_subframes >= MAX_SUBFRAMES {
                        return Err(Error("too many subframes"));
                    }
                    ch.subframe_len[ch.num_subframes] = subframe_len;
                    num_samples[c] += subframe_len;
                    ch.num_subframes += 1;
                    if num_samples[c] > FRAME_SAMPLES {
                        return Err(Error("channel longer than a frame"));
                    }
                } else if num_samples[c] <= min_channel_len {
                    if num_samples[c] < min_channel_len {
                        channels_for_cur_subframe = 0;
                        min_channel_len = num_samples[c];
                    }
                    channels_for_cur_subframe += 1;
                }
            }
            if min_channel_len >= FRAME_SAMPLES || b.overread() {
                break;
            }
        }
        if b.overread() {
            return Err(Error("tile header"));
        }
        Ok(())
    }

    fn channel_transform(&mut self, b: &mut Bits) -> Result<(), Error> {
        self.transform = false;
        if self.channels == 1 {
            return Ok(());
        }
        if b.bit() {
            return Err(Error("channel transform bit"));
        }
        // One group holding every channel of the subframe.
        if self.channels_for_cur_subframe == 2 {
            if b.bit() {
                if b.bit() {
                    return Err(Error("channel transform type"));
                }
            } else {
                self.transform = true;
            }
        }
        if self.transform {
            if !b.bit() {
                for i in 0..self.num_bands {
                    self.transform_band[i] = b.bit();
                }
            } else {
                self.transform_band = [true; MAX_BANDS];
            }
        }
        Ok(())
    }

    fn coefficients(&mut self, b: &mut Bits, c: usize) -> Result<(), Error> {
        let codes = codes();
        let table = b.bit() as usize;
        let (run, level): (&[u16], &[f32]) = if table == 1 {
            (&COEF1_RUN, &COEF1_LEVEL)
        } else {
            (&COEF0_RUN, &COEF0_LEVEL)
        };
        let subframe_len = self.subframe_len;
        let ch = &mut self.ch[c];
        let mut rl_mode = false;
        let mut cur = 0;
        let mut num_zeros = 0;
        while (self.transmit_num_vec_coeffs || !rl_mode) && cur + 3 < ch.num_vec_coeffs {
            let mut vals = [0u32; 4];
            let idx = codes.vec4.read(b);
            if idx < 0 {
                for i in (0..4).step_by(2) {
                    let idx = codes.vec2.read(b);
                    if idx < 0 {
                        for v in &mut vals[i..i + 2] {
                            let mut x = codes.vec1.read(b) as u32;
                            if x as usize == VEC1.len() - 1 {
                                x += large_value(b);
                            }
                            *v = x;
                        }
                    } else {
                        vals[i] = (idx >> 4) as u32;
                        vals[i + 1] = (idx & 0xf) as u32;
                    }
                }
            } else {
                vals = [
                    (idx >> 12) as u32,
                    ((idx >> 8) & 0xf) as u32,
                    ((idx >> 4) & 0xf) as u32,
                    (idx & 0xf) as u32,
                ];
            }
            for v in vals {
                if v != 0 {
                    let negative = !b.bit();
                    ch.coeffs[cur] = if negative { -(v as f32) } else { v as f32 };
                    num_zeros = 0;
                } else {
                    ch.coeffs[cur] = 0.0;
                    num_zeros += 1;
                    rl_mode |= num_zeros > subframe_len >> 8;
                }
                cur += 1;
            }
            if b.overread() {
                return Err(Error("vector coefficients"));
            }
        }
        if cur < subframe_len {
            ch.coeffs[cur..subframe_len].fill(0.0);
            // `ff_wma_run_level_decode`, version 1.
            let mask = subframe_len - 1;
            let mut offset = cur;
            while offset < subframe_len {
                let code = codes.coef[table].read(b);
                if code > 1 {
                    offset += run[code as usize] as usize;
                    let negative = !b.bit();
                    let v = level[code as usize];
                    ch.coeffs[offset & mask] = if negative { -v } else { v };
                } else if code == 1 {
                    break;
                } else {
                    let value = large_value(b) as i32;
                    if b.bit() {
                        if b.bit() {
                            if b.bit() {
                                // A broken escape ends the channel's
                                // coefficients, as in FFmpeg.
                                break;
                            }
                            offset += b.read(self.esc_len) as usize + 4;
                        } else {
                            offset += b.read(2) as usize + 1;
                        }
                    }
                    let negative = !b.bit();
                    ch.coeffs[offset & mask] = if negative { -value } else { value } as f32;
                }
                if b.overread() {
                    return Err(Error("run level coefficients"));
                }
                offset += 1;
            }
        }
        Ok(())
    }

    fn scale_factors(&mut self, b: &mut Bits) -> Result<(), Error> {
        let codes = codes();
        for i in 0..self.channels_for_cur_subframe {
            let c = self.channel_indexes[i];
            let sf_offsets = self.sf_offsets[self.table_idx][self.ch[c].table_idx];
            let ch = &mut self.ch[c];
            let target = 1 - ch.scale_factor_idx;
            ch.scale_factors = target;
            if ch.reuse_sf {
                let from = ch.saved_scale_factors[ch.scale_factor_idx];
                for (sf, &offset) in ch.saved_scale_factors[target].iter_mut().zip(&sf_offsets).take(self.num_bands) {
                    *sf = from[offset];
                }
            }
            if ch.cur_subframe == 0 || b.bit() {
                if !ch.reuse_sf {
                    ch.scale_factor_step = b.read(2) as i32 + 1;
                    let mut val = 45 / ch.scale_factor_step;
                    for band in 0..self.num_bands {
                        val += codes.scale.read(b);
                        ch.saved_scale_factors[target][band] = val;
                    }
                } else {
                    let mut band = 0;
                    while band < self.num_bands {
                        let idx = codes.scale_rl.read(b);
                        let (skip, val, negative) = match idx {
                            0 => {
                                let code = b.read(14);
                                ((code & 0x3f) >> 1, (code >> 6) as i32, code & 1 == 0)
                            }
                            1 => break,
                            _ => (
                                SCALE_RL_RUN[idx as usize] as u32,
                                SCALE_RL_LEVEL[idx as usize] as i32,
                                !b.bit(),
                            ),
                        };
                        band += skip as usize;
                        if band >= self.num_bands {
                            return Err(Error("scale factor run"));
                        }
                        ch.saved_scale_factors[target][band] += if negative { -val } else { val };
                        band += 1;
                    }
                }
                ch.scale_factor_idx = target;
                ch.table_idx = self.table_idx;
                ch.reuse_sf = true;
            }
            let sf = &ch.saved_scale_factors[ch.scale_factors][..self.num_bands];
            ch.max_scale_factor = sf.iter().copied().max().unwrap_or(0);
        }
        Ok(())
    }

    fn subframe(&mut self, b: &mut Bits) -> Result<(), Error> {
        let mut offset = FRAME_SAMPLES;
        let mut subframe_len = FRAME_SAMPLES;
        let mut total_samples = FRAME_SAMPLES * self.channels;
        for c in 0..self.channels {
            let ch = &self.ch[c];
            if offset > ch.decoded_samples {
                offset = ch.decoded_samples;
                subframe_len = ch.subframe_len[ch.cur_subframe.min(MAX_SUBFRAMES - 1)];
            }
        }
        self.channels_for_cur_subframe = 0;
        for c in 0..self.channels {
            let ch = &mut self.ch[c];
            total_samples -= ch.decoded_samples;
            if offset == ch.decoded_samples
                && ch.cur_subframe < ch.num_subframes
                && subframe_len == ch.subframe_len[ch.cur_subframe]
            {
                total_samples -= subframe_len;
                ch.decoded_samples += subframe_len;
                self.channel_indexes[self.channels_for_cur_subframe] = c;
                self.channels_for_cur_subframe += 1;
            }
        }
        if self.channels_for_cur_subframe == 0 {
            return Err(Error("no channel in subframe"));
        }
        if total_samples == 0 {
            self.parsed_all_subframes = true;
        }
        self.table_idx = log2(FRAME_SAMPLES / subframe_len) as usize;
        self.num_bands = self.num_sfb[self.table_idx];
        self.subframe_len = subframe_len;
        self.esc_len = log2(subframe_len - 1) + 1;

        // Extended header: fill bits.
        if b.bit() {
            let mut fill = b.read(2) as usize;
            if fill == 0 {
                let len = b.read(4);
                fill = b.read(len) as usize + 1;
            }
            b.pos += fill;
        }
        if b.bit() {
            return Err(Error("reserved bit"));
        }
        self.channel_transform(b)?;

        let mut transmit_coeffs = false;
        for i in 0..self.channels_for_cur_subframe {
            let c = self.channel_indexes[i];
            self.ch[c].transmit_coefs = b.bit();
            transmit_coeffs |= self.ch[c].transmit_coefs;
        }
        if transmit_coeffs {
            self.transmit_num_vec_coeffs = b.bit();
            if self.transmit_num_vec_coeffs {
                let num_bits = log2(subframe_len.div_ceil(4)) + 1;
                for i in 0..self.channels_for_cur_subframe {
                    let c = self.channel_indexes[i];
                    let n = (b.read(num_bits) << 2) as usize;
                    if n > subframe_len {
                        return Err(Error("vector coefficient count"));
                    }
                    self.ch[c].num_vec_coeffs = n;
                }
            } else {
                for i in 0..self.channels_for_cur_subframe {
                    self.ch[self.channel_indexes[i]].num_vec_coeffs = subframe_len;
                }
            }
            // Quantisation step (16-bit samples: 90 * 16 >> 4).
            let mut quant_step = 90;
            let mut step = b.signed(6);
            quant_step += step;
            if step == -32 || step == 31 {
                let negative = step == -32;
                let mut quant = 0;
                while b.pos + 5 < b.end {
                    step = b.read(5) as i32;
                    if step != 31 {
                        break;
                    }
                    quant += 31;
                }
                quant_step += if negative { -(quant + step) } else { quant + step };
            }
            if self.channels_for_cur_subframe == 1 {
                self.ch[self.channel_indexes[0]].quant_step = quant_step;
            } else {
                let modifier_len = b.read(3);
                for i in 0..self.channels_for_cur_subframe {
                    let c = self.channel_indexes[i];
                    self.ch[c].quant_step = quant_step;
                    if b.bit() {
                        self.ch[c].quant_step += if modifier_len > 0 {
                            b.read(modifier_len) as i32 + 1
                        } else {
                            1
                        };
                    }
                }
            }
            self.scale_factors(b)?;
        }

        for i in 0..self.channels_for_cur_subframe {
            let c = self.channel_indexes[i];
            if self.ch[c].transmit_coefs && b.pos < b.end {
                self.coefficients(b, c)?;
            } else {
                self.ch[c].coeffs[..subframe_len].fill(0.0);
            }
        }

        // Where this subframe's samples go in the channel output.
        let at = offset + FRAME_SAMPLES / 2;
        if transmit_coeffs {
            self.inverse_channel_transform();
            // Output in [-1, 1] for 16-bit streams.
            let scale = 2.0 / subframe_len as f32 / 32768.0;
            let sfb = self.sfb_offsets[self.table_idx];
            let quants = quant_table();
            let mut tmp = [0f32; FRAME_SAMPLES];
            for i in 0..self.channels_for_cur_subframe {
                let ch = &mut self.ch[self.channel_indexes[i]];
                let sf = ch.saved_scale_factors[ch.scale_factors];
                for band in 0..self.num_bands {
                    let end = sfb[band + 1].min(subframe_len);
                    let exp = ch.quant_step - (ch.max_scale_factor - sf[band]) * ch.scale_factor_step;
                    let qi = exp - QUANT_MIN;
                    let quant = if qi >= 0 && (qi as usize) < QUANT_LEN {
                        quants[qi as usize]
                    } else {
                        10f32.powf(exp as f32 / 20.0)
                    };
                    for (t, &c) in tmp[sfb[band]..end].iter_mut().zip(&ch.coeffs[sfb[band]..end]) {
                        *t = c * quant;
                    }
                }
                imdct_half(
                    &tmp[..subframe_len],
                    &mut ch.out[at..at + subframe_len],
                    scale,
                    self.kernels,
                );
            }
        } else {
            for i in 0..self.channels_for_cur_subframe {
                self.ch[self.channel_indexes[i]].out[at..at + subframe_len].fill(0.0);
            }
        }

        // Window and overlap-add with the previous block.
        for i in 0..self.channels_for_cur_subframe {
            let ch = &mut self.ch[self.channel_indexes[i]];
            let mut winlen = ch.prev_block_len;
            let mut start = at - winlen / 2;
            if subframe_len < winlen {
                start += (winlen - subframe_len) / 2;
                winlen = subframe_len;
            }
            self.kernels.window_overlap(
                &mut ch.out[start..start + winlen],
                &windows()[log2(winlen) as usize - 7],
            );
            ch.prev_block_len = subframe_len;
        }

        for i in 0..self.channels_for_cur_subframe {
            let ch = &mut self.ch[self.channel_indexes[i]];
            if ch.cur_subframe >= ch.num_subframes {
                return Err(Error("subframe overrun"));
            }
            ch.cur_subframe += 1;
        }
        if b.overread() {
            return Err(Error("subframe overread"));
        }
        Ok(())
    }

    fn inverse_channel_transform(&mut self) {
        if !self.transform || self.channels_for_cur_subframe != 2 {
            return;
        }
        let sfb = self.sfb_offsets[self.table_idx];
        let [a, b] = &mut self.ch;
        for band in 0..self.num_bands {
            let range = sfb[band]..sfb[band + 1].min(self.subframe_len);
            if self.transform_band[band] {
                for y in range {
                    let (l, r) = (a.coeffs[y], b.coeffs[y]);
                    (a.coeffs[y], b.coeffs[y]) = (l - r, l + r);
                }
            } else {
                for y in range {
                    a.coeffs[y] *= 181.0 / 128.0;
                    b.coeffs[y] *= 181.0 / 128.0;
                }
            }
        }
    }
}

/// Sine windows for blocks of 128, 256 and 512 samples.
fn windows() -> &'static [Vec<f32>; 3] {
    static WINDOWS: OnceLock<[Vec<f32>; 3]> = OnceLock::new();
    WINDOWS.get_or_init(|| [sine_window(128), sine_window(256), sine_window(512)])
}

/// FFmpeg's `vector_fmul_window` in place: the first half of `block` holds
/// the previous block's tail, the second half the current block's head.
fn window_overlap(block: &mut [f32], window: &[f32]) {
    let len = block.len() / 2;
    let (b0, b1) = block[..len * 2].split_at_mut(len);
    let (w0, w1) = window[..len * 2].split_at(len);
    for (((s0, s1), &wi), &wj) in b0
        .iter_mut()
        .zip(b1.iter_mut().rev())
        .zip(w0.iter())
        .zip(w1.iter().rev())
    {
        let (a, b) = (*s0, *s1);
        *s0 = a * wj - b * wi;
        *s1 = a * wi + b * wj;
    }
}

fn to_i16(v: f32) -> i16 {
    // Add half a sample before the saturating cast truncates toward zero.
    // Use f64 so the f32 just below 0.5 does not round up when biased.
    let scaled = f64::from(v) * 32768.0;
    (scaled + 0.5_f64.copysign(scaled)) as i16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_scratch_crosses_a_skipped_packet_and_reuses_capacity() {
        let mut data = vec![0; 4 * PACKET_BYTES];
        let offset = (PACKET_BITS - HEADER_BITS - 16) as u32;
        data[..4].copy_from_slice(&((1u32 << 26) | (offset << 11) | 1).to_be_bytes());
        data[PACKET_BYTES - 2..PACKET_BYTES].copy_from_slice(&[0, 80]);
        let continuation = 2 * PACKET_BYTES + 4;
        data[continuation..continuation + 3].copy_from_slice(&[0xab, 0xcd, 0xef]);
        let next_packet = 3 * PACKET_BYTES;
        data[next_packet..next_packet + 4]
            .copy_from_slice(&((1u32 << 26) | (8 << 11)).to_be_bytes());
        data[next_packet + 5..next_packet + 7].copy_from_slice(&[0, 32]);

        let mut scratch = Vec::with_capacity(16);
        let capacity = scratch.capacity();
        let first = read_frame_into(&data, PACKET_BITS - 16, &mut scratch).unwrap();
        assert_eq!(first.bits, 40);
        assert_eq!(first.next, Some(3 * PACKET_BITS + HEADER_BITS + 8));
        assert_eq!(scratch, [0, 80, 0xab, 0xcd, 0xef]);
        let second = read_frame_into(&data, first.next.unwrap(), &mut scratch).unwrap();
        assert_eq!(second.bits, 16);
        assert_eq!(second.next, None);
        assert_eq!(scratch, [0, 32]);
        assert_eq!(scratch.capacity(), capacity);
    }

    #[test]
    fn imdct_matches_reversed_dct_iv_for_every_subframe_size() {
        for n in [128, 256, 512] {
            let input: Vec<_> = (0..n).map(|i| ((i * 17) as f32 * 0.031).sin()).collect();
            let mut output = vec![0.0; n];
            let scale = 0.125;
            imdct_half(&input, &mut output, scale, Kernels::configured());
            for (j, &sample) in output.iter().enumerate() {
                let bin = n as f64 - j as f64 - 0.5;
                let expected: f64 = input
                    .iter()
                    .enumerate()
                    .map(|(k, &x)| {
                        let angle = std::f64::consts::PI / n as f64 * (k as f64 + 0.5) * bin;
                        f64::from(x) * angle.cos()
                    })
                    .sum();
                assert!(
                    (sample - expected as f32 * scale).abs() < 1e-5,
                    "n={n}, sample={j}"
                );
            }
        }
    }

    #[test]
    fn synthesis_requires_both_cpu_features_and_respects_opt_out() {
        let scalar = Kernels::select(Some("0"));
        let auto = Kernels::select(None);
        assert_eq!(auto, Kernels::select(Some("1")));
        assert_eq!(scalar, Kernels::select(Some(" 0 ")));
        #[cfg(target_arch = "x86_64")]
        assert_eq!(
            auto != scalar,
            is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma")
        );
        #[cfg(not(target_arch = "x86_64"))]
        assert_eq!(auto, scalar);
        assert_eq!(
            Kernels::configured(),
            Kernels::select(std::env::var("LARP_XMA_SIMD").ok().as_deref())
        );
    }

    #[test]
    fn imdct_agrees_with_scalar_for_audio_and_exceptional_inputs() {
        let mut rng = Rng(0x8f4a_b123);
        for n in [8, 16, 32, 64, 128, 256, 512] {
            let mut input = vec![0.0; n];
            let mut scalar = vec![0.0; n];
            let mut fast = vec![0.0; n];
            for case in 0..40 {
                for (i, x) in input.iter_mut().enumerate() {
                    *x = match case {
                        0 => 0.0,
                        1 => -0.0,
                        2 => f32::from_bits(i as u32 + 1),
                        3 => {
                            if i == n / 2 {
                                f32::NAN
                            } else {
                                1.0
                            }
                        }
                        4 => {
                            if i == n - 1 {
                                1.0
                            } else {
                                0.0
                            }
                        }
                        5 => {
                            if i % 2 == 0 {
                                1.0
                            } else {
                                -1.0
                            }
                        }
                        _ => (rng.next() as i32) as f32 / 65536.0,
                    };
                }
                let scale = 2.0 / n as f32 / 32768.0;
                imdct_half(&input, &mut scalar, scale, Kernels::select(Some("0")));
                imdct_half(&input, &mut fast, scale, Kernels::select(None));
                for (i, (&x, &y)) in scalar.iter().zip(&fast).enumerate() {
                    assert!(
                        (x.is_nan() && y.is_nan()) || x.to_bits() == y.to_bits(),
                        "n={n} case={case} sample={i}: {x} ({:#010x}) vs {y} ({:#010x})",
                        x.to_bits(),
                        y.to_bits(),
                    );
                }
            }
        }
    }

    #[test]
    fn overlap_matches_scalar_including_unaligned_tails_and_special_values() {
        let mut rng = Rng(0x52ab_1389);
        let edge = [
            0.0,
            -0.0,
            f32::from_bits(1),
            -f32::MIN_POSITIVE,
            f32::NAN,
            f32::INFINITY,
        ];
        for n in (0..=65).chain([127, 128, 129, 255, 256, 511, 512, 513]) {
            let window = sine_window(n + 1);
            for special in [false, true] {
                let mut scalar: Vec<f32> = (0..n + 2)
                    .map(|i| {
                        if special {
                            edge[i % edge.len()]
                        } else {
                            rng.next() as i32 as f32 / 1e9
                        }
                    })
                    .collect();
                let mut fast = scalar.clone();
                window_overlap(&mut scalar[1..=n], &window[1..]);
                Kernels::select(None).window_overlap(&mut fast[1..=n], &window[1..]);
                for (i, (&x, &y)) in scalar.iter().zip(&fast).enumerate() {
                    assert!(
                        (x.is_nan() && y.is_nan()) || x.to_bits() == y.to_bits(),
                        "n={n} sample={i}: {x} vs {y}"
                    );
                }
            }
        }
    }

    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }

        fn below(&mut self, n: u64) -> usize {
            (self.next() % n) as usize
        }
    }

    /// A frame of a built stream: where it starts, its bits, and where
    /// the readers must say the next one starts.
    struct Built {
        start: usize,
        bits: usize,
        data: Vec<u8>,
        next: Option<usize>,
    }

    /// A well-formed stream of `own` packets, each followed by 0-2 packets
    /// of another stream: frames of random lengths laid end to end, some
    /// crossing packets (and the foreign ones between), some followed by
    /// padding to the end of their packet.
    fn build_stream(rng: &mut Rng, own: usize) -> (Vec<u8>, Vec<Built>) {
        const PAYLOAD: usize = PACKET_BITS - HEADER_BITS;
        let skips: Vec<usize> = (0..own).map(|_| rng.below(3)).collect();
        let mut at = vec![0usize; own];
        for k in 1..own {
            at[k] = at[k - 1] + 1 + skips[k - 1];
        }
        let total = at[own - 1] + 1 + skips[own - 1];
        // Foreign packets claim frames of their own; no reader may look.
        let mut data = vec![0xffu8; total * PACKET_BYTES];
        for &p in &at {
            data[p * PACKET_BYTES..(p + 1) * PACKET_BYTES].fill(0);
        }
        let bit_at = |k: usize, o: usize| at[k] * PACKET_BITS + HEADER_BITS + o;
        let mut began = vec![0u32; own];
        let mut first = vec![0u32; own];
        let mut frames: Vec<Built> = Vec::new();
        let (mut k, mut o) = (0, 0);
        loop {
            let bits = match rng.below(4) {
                0 => 300 + rng.below(200),
                1 => 16_000 + rng.below(16_000),
                _ => 300 + rng.below(5000),
            };
            if (own - k) * PAYLOAD - o < bits {
                break;
            }
            let start = bit_at(k, o);
            if let Some(previous) = frames.last_mut()
                && previous.next.is_none()
            {
                previous.next = Some(start);
            }
            began[k] += 1;
            let mut frame = vec![0u8; bits.div_ceil(8)];
            for i in 0..bits {
                let bit = if i < LENGTH_BITS as usize {
                    (bits >> (LENGTH_BITS as usize - 1 - i)) & 1
                } else {
                    rng.below(2)
                } as u8;
                if o == PAYLOAD {
                    (k, o) = (k + 1, 0);
                }
                let pos = bit_at(k, o);
                data[pos / 8] |= bit << (7 - pos % 8);
                frame[i / 8] |= bit << (7 - i % 8);
                o += 1;
            }
            if bit_at(k, 0) > start {
                first[k] = o as u32;
            }
            // Padding after the frame: the next one opens the next packet.
            let pad = o == PAYLOAD || began[k] == 63 || rng.below(4) == 0;
            frames.push(Built {
                start,
                bits,
                data: frame,
                next: None,
            });
            if pad {
                (k, o) = (k + 1, 0);
                if k == own {
                    break;
                }
            }
        }
        for k in 0..own {
            let header = (began[k] << 26) | (first[k] << 11) | skips[k] as u32;
            data[at[k] * PACKET_BYTES..][..4].copy_from_slice(&header.to_be_bytes());
        }
        (data, frames)
    }

    #[test]
    fn frame_readers_walk_well_formed_streams_alike() {
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        let (mut walked, mut crossings, mut seeks) = (0, 0, 0);
        for _ in 0..40 {
            let (data, frames) = build_stream(&mut rng, 6);
            walked += frames.len();
            let mut scratch = Vec::new();
            let mut cursor = PacketCursor::default();
            for frame in &frames {
                let plain = read_frame_into(&data, frame.start, &mut scratch).unwrap();
                assert_eq!((plain.bits, plain.start), (frame.bits, frame.start));
                assert_eq!(plain.next, frame.next, "frame at {}", frame.start);
                assert_eq!(scratch, frame.data);
                let stepped =
                    read_frame_into_with_cursor(&data, frame.start, &mut scratch, &mut cursor)
                        .unwrap();
                assert_eq!((stepped.bits, stepped.next), (frame.bits, frame.next));
                assert_eq!(scratch, frame.data);
                crossings += usize::from(
                    frame.start / PACKET_BITS != (frame.start + frame.bits - 1) / PACKET_BITS,
                );
                // Seek back while the cursor still holds the next frame's index.
                if cursor.frame_index.is_some() {
                    let mut seek = cursor;
                    let sought =
                        read_frame_into_with_cursor(&data, frame.start, &mut scratch, &mut seek)
                            .unwrap();
                    assert_eq!((sought.bits, sought.next), (frame.bits, frame.next));
                    assert_eq!(scratch, frame.data);
                    seeks += 1;
                }
            }
            assert_eq!(cursor, PacketCursor::default());
        }
        assert!(
            walked > 300 && crossings > 40 && seeks > 0,
            "{walked} frames, {crossings} crossings, {seeks} seeks"
        );
    }

    #[test]
    fn frame_readers_refuse_what_is_not_a_frame() {
        assert!(packet(&[0; 3], 0).is_none());
        assert!(packet(&[0; PACKET_BYTES], 1).is_none());
        assert!(packet(&[0; 4], usize::MAX).is_none());
        let header = packet(&[0x0b, 0xff, 0xfd, 0x07], 0).unwrap();
        assert_eq!(
            (header.frames, header.first_frame_bit, header.skip),
            (2, 0x7fff, 7)
        );

        let mut data = vec![0u8; PACKET_BYTES];
        data[..4].copy_from_slice(&(1u32 << 26).to_be_bytes());
        // A length that does not cover its own field, then the padding mark.
        data[4..6].copy_from_slice(&[0, 15 << 1]);
        assert!(read_frame(&data, HEADER_BITS).is_none());
        data[4..6].copy_from_slice(&[0xff, 0xfe]);
        assert!(read_frame(&data, HEADER_BITS).is_none());
        // A frame longer than what is left of the buffer.
        data[4..6].copy_from_slice(&[0x7f, 0xfc]);
        assert!(read_frame(&data, HEADER_BITS).is_none());
        assert!(read_frame(&data, PACKET_BITS).is_none());
        assert!(read_frame(&data, usize::MAX).is_none());
        let mut cursor = PacketCursor {
            expected_bit: Some(HEADER_BITS),
            frame_index: Some(1),
            ..PacketCursor::default()
        };
        let mut scratch = vec![1, 2, 3];
        assert!(read_frame_into_with_cursor(&[], 0, &mut scratch, &mut cursor).is_none());
        assert_eq!(cursor, PacketCursor::default());
    }

    #[test]
    fn frame_bit_reader_reads_msb_first_and_zeros_past_the_end() {
        let data = [0b1010_0101, 0xc3, 0xff];
        let mut b = Bits {
            data: &data,
            pos: 0,
            end: 24,
        };
        assert_eq!(b.read(0), 0);
        assert!(b.bit());
        assert_eq!(b.read(3), 0b010);
        assert_eq!(b.signed(4), 5);
        assert_eq!(b.signed(4), -4);
        assert_eq!(b.read(12), 0x3ff);
        assert!(!b.overread());
        assert_eq!(b.read(32), 0);
        assert_eq!(b.consumed(), 56);
        assert!(b.overread());

        // `ff_wma_get_large_val`: 8, 16, 24 or 31 bits after up to three flags.
        for (bytes, value, used) in [
            ([0x55, 0x80, 0, 0, 0], 0xab, 9),
            ([0xaa, 0xf3, 0x40, 0, 0], 0xabcd, 18),
            ([0xd5, 0x79, 0xbd, 0xe0, 0], 0xabcdef, 27),
            ([0xff, 0xff, 0xff, 0xff, 0xc0], 0x7fff_ffff, 34),
        ] {
            let mut b = Bits {
                data: &bytes,
                pos: 0,
                end: 40,
            };
            assert_eq!(large_value(&mut b), value);
            assert_eq!(b.consumed(), used);
        }
    }

    /// Every table is a complete prefix code, and reading a code gives its
    /// symbol and takes its length: the codes are handed out in table order,
    /// each the next free one of its length.
    #[test]
    fn code_tables_are_complete_and_read_back() {
        fn check(name: &str, vlc: &Vlc, entries: &[(i32, u8)]) {
            let mut code = 0u64;
            for &(symbol, len) in entries {
                assert!((1..=32).contains(&len), "{name}");
                // The code, then ones: a longer code must not be taken for it.
                let word = code as u32 | (u32::MAX >> 1 >> (len - 1));
                let bytes = word.to_be_bytes();
                let mut b = Bits {
                    data: &bytes,
                    pos: 0,
                    end: 32,
                };
                assert_eq!(vlc.read(&mut b), symbol, "{name}: code {code:#x}/{len}");
                assert_eq!(
                    b.consumed(),
                    usize::from(len),
                    "{name}: code {code:#x}/{len}"
                );
                code += 1 << (32 - len);
            }
            assert_eq!(code, 1 << 32, "{name}");
        }
        let pairs = |t: &[(u16, u8)], offset: i32| -> Vec<(i32, u8)> {
            t.iter().map(|&(s, l)| (s as i32 + offset, l)).collect()
        };
        let split = |syms: &[u16], lens: &[u8], offset: i32| -> Vec<(i32, u8)> {
            syms.iter()
                .zip(lens)
                .map(|(&s, &l)| (s as i32 + offset, l))
                .collect()
        };
        let codes = codes();
        check("scale", &codes.scale, &pairs(&SCALE, -60));
        check("scale_rl", &codes.scale_rl, &pairs(&SCALE_RL, 0));
        check("coef0", &codes.coef[0], &split(&COEF0_SYMS, &COEF0_LENS, 0));
        check("coef1", &codes.coef[1], &pairs(&COEF1, 0));
        check("vec4", &codes.vec4, &split(&VEC4_SYMS, &VEC4_LENS, -1));
        check("vec2", &codes.vec2, &pairs(&VEC2, -1));
        check("vec1", &codes.vec1, &pairs(&VEC1, 0));
        // What the decoder indexes with a symbol is as long as the alphabet.
        assert!(COEF0_SYMS.iter().all(|&s| usize::from(s) < COEF0_RUN.len()));
        assert!(COEF1.iter().all(|&(s, _)| usize::from(s) < COEF1_RUN.len()));
        assert!(
            SCALE_RL
                .iter()
                .all(|&(s, _)| usize::from(s) < SCALE_RL_RUN.len())
        );
    }

    #[test]
    fn band_layout_tiles_every_subframe_size() {
        for rate in [8_000, 24_000, 32_000, 44_100, 48_000, 96_000] {
            let d = Decoder::new(2, rate);
            for i in 0..BLOCK_SIZES {
                let bands = d.num_sfb[i];
                let offsets = &d.sfb_offsets[i][..=bands];
                assert!((1..MAX_BANDS).contains(&bands), "{rate} Hz, size {i}");
                assert_eq!(offsets[0], 0);
                assert_eq!(offsets[bands], FRAME_SAMPLES >> i);
                assert!(
                    offsets.windows(2).all(|w| w[0] < w[1]),
                    "{rate} Hz, size {i}"
                );
                for x in 0..BLOCK_SIZES {
                    assert!(
                        d.sf_offsets[i][x][..bands]
                            .iter()
                            .all(|&v| v < d.num_sfb[x])
                    );
                }
                // A size's bands map onto themselves.
                assert!(d.sf_offsets[i][i][..bands].iter().copied().eq(0..bands));
            }
        }
        assert_eq!(Decoder::new(0, 48_000).channels(), 1);
        assert_eq!(Decoder::new(6, 48_000).channels(), 2);
    }

    /// The shortest frame there is: one 512-sample subframe per channel
    /// with no coefficients.
    fn silent_frame(channels: usize) -> (Vec<u8>, usize) {
        // Tiling fixed, no post-processing (stereo), gain 0, no trim; then
        // the subframe: no fill bits, reserved 0, no channel transform
        // (stereo: the bit, then "none"), no channel sends coefficients.
        let body: &[u8] = if channels == 2 {
            &[1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0]
        } else {
            &[1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
        };
        let bits = LENGTH_BITS as usize + body.len();
        let mut data = vec![0u8; bits.div_ceil(8)];
        data[..2].copy_from_slice(&((bits as u16) << 1).to_be_bytes());
        for (i, &bit) in body.iter().enumerate() {
            let pos = LENGTH_BITS as usize + i;
            data[pos / 8] |= bit << (7 - pos % 8);
        }
        (data, bits)
    }

    #[test]
    fn non_silent_xma2_packets_match_scalar_through_flush() {
        // Generated 48 kHz XMA2 packets (zero padding omitted), also
        // decoded with FFmpeg. Each contains 512, 2x256, 4x128 and 512
        // sample tiles, two run-level coefficients per channel per tile,
        // and, for stereo, a mid/side transform across all bands.
        let mono: &[u8] = &[
            0x10, 0x00, 0x01, 0x00, 0x00, 0xad, 0x00, 0x0c, 0x00, 0x03, 0xff, 0xff, 0xf8, 0x62,
            0xb4, 0x03, 0xa6, 0x80, 0x06, 0x00, 0x03, 0xff, 0xff, 0x0c, 0x56, 0x60, 0x02, 0x0e,
            0x2b, 0x40, 0x58, 0x7f, 0x00, 0x18, 0x00, 0x1f, 0xff, 0x86, 0x2b, 0x30, 0x02, 0x0e,
            0x2b, 0x30, 0x04, 0x06, 0x2b, 0x30, 0x06, 0x0e, 0x2b, 0x40, 0x2b, 0x40, 0x03, 0x00,
            0x00, 0xff, 0xff, 0xfe, 0x18, 0xac,
        ];
        let stereo: &[u8] = &[
            0x10, 0x00, 0x01, 0x00, 0x01, 0x23, 0x00, 0x01, 0xe0, 0x00, 0x00, 0x00, 0xff, 0xff,
            0xfe, 0x7f, 0xff, 0xff, 0x0c, 0x56, 0x7d, 0x56, 0x80, 0xca, 0xd0, 0x00, 0x1e, 0x00,
            0x00, 0x00, 0x3f, 0xff, 0xf3, 0xff, 0xff, 0x0c, 0x56, 0x7d, 0x56, 0x1e, 0x00, 0x00,
            0x40, 0x07, 0x15, 0x9b, 0x55, 0xa0, 0x50, 0x3f, 0x80, 0x01, 0xe0, 0x00, 0x00, 0x0f,
            0xff, 0xcf, 0xff, 0xc3, 0x15, 0x9f, 0x55, 0x87, 0x80, 0x00, 0x40, 0x07, 0x15, 0x9b,
            0x55, 0x87, 0x80, 0x00, 0x80, 0x03, 0x15, 0x9f, 0x55, 0x87, 0x80, 0x00, 0xc0, 0x07,
            0x15, 0x9b, 0x55, 0xa0, 0x24, 0x60, 0x00, 0x3c, 0x00, 0x00, 0x00, 0x1f, 0xff, 0xff,
            0xcf, 0xff, 0xff, 0xe1, 0x8a, 0xcf, 0xaa, 0xc0,
        ];
        for (channels, payload) in [(1, mono), (2, stereo)] {
            let mut packet = [0; PACKET_BYTES];
            packet[..payload.len()].copy_from_slice(payload);
            let mut scalar = Decoder::new(channels, 48_000);
            scalar.kernels = Kernels::select(Some("0"));
            let mut fast = scalar.clone();
            fast.kernels = Kernels::select(None);
            let (mut expected, mut actual) = (Vec::new(), Vec::new());
            let mut next = Some(HEADER_BITS);
            for tile in [512, 256, 128, 512] {
                let frame = read_frame(&packet, next.unwrap()).unwrap();
                scalar
                    .decode(&frame.data, frame.bits, &mut expected)
                    .unwrap();
                fast.decode(&frame.data, frame.bits, &mut actual).unwrap();
                assert_eq!(fast.ch[0].prev_block_len, tile);
                assert_eq!(actual, expected);
                next = frame.next;
            }
            assert_eq!(next, None);
            scalar.flush(&mut expected);
            fast.flush(&mut actual);
            assert_eq!(actual, expected);
            assert_eq!(
                actual.len(),
                channels * (4 * FRAME_SAMPLES + FRAME_SAMPLES / 2)
            );
            assert!(actual.iter().any(|&sample| sample != 0));
            // FFmpeg's first 12 interleaved s16 samples align at sample
            // 576 per channel here, since our decoder retains the lead-in.
            let reference: &[i16] = if channels == 1 {
                &[-33, -31, -29, -27, -25, -24, -22, -20, -18, -17, -15, -13]
            } else {
                &[-77, 11, -73, 11, -69, 11, -66, 11, -62, 11, -58, 11]
            };
            assert_eq!(&actual[576 * channels..][..reference.len()], reference);
        }
    }

    #[test]
    fn decoder_keeps_the_timing_of_silent_and_broken_frames() {
        for channels in [1, 2] {
            let mut d = Decoder::new(channels, 48_000);
            let (data, bits) = silent_frame(channels);
            let mut out = Vec::new();
            assert_eq!(d.decode(&data, bits, &mut out), Ok(()));
            assert_eq!(out, vec![0; FRAME_SAMPLES * channels]);
            // Cut short, the frame is an error and still a frame of silence.
            assert!(d.decode(&data[..2], 16, &mut out).is_err());
            assert!(d.decode(&[], 0, &mut out).is_err());
            assert!(d.decode(&[0xff; 64], 512, &mut out).is_err());
            assert_eq!(out, vec![0; 4 * FRAME_SAMPLES * channels]);
            assert_eq!(d.decode(&data, bits, &mut out), Ok(()));
            d.flush(&mut out);
            assert_eq!(
                out,
                vec![0; (5 * FRAME_SAMPLES + FRAME_SAMPLES / 2) * channels]
            );
        }
    }

    #[test]
    fn pcm_rounding_matches_both_sides_of_every_half_step() {
        for n in i16::MIN..=i16::MAX {
            let tie = (f32::from(n) + 0.5) / 32768.0;
            for v in [tie.next_down(), tie, tie.next_up()] {
                let expected = (v * 32768.0).round().clamp(-32768.0, 32767.0) as i16;
                assert_eq!(to_i16(v), expected, "{v}");
            }
        }
    }

    #[test]
    fn flush_appends_saturated_stereo_samples_and_clears_the_overlap() {
        let mut d = Decoder::new(2, 48_000);
        d.ch[0].out[..3].copy_from_slice(&[f32::NEG_INFINITY, -0.5 / 32768.0, f32::NAN]);
        d.ch[1].out[..3].copy_from_slice(&[f32::INFINITY, 0.5 / 32768.0, 0.5]);
        let mut out = vec![42];
        d.flush(&mut out);
        assert_eq!(&out[..7], &[42, i16::MIN, i16::MAX, -1, 1, 0, 16384]);
        assert_eq!(out.len(), 1 + FRAME_SAMPLES);
        d.flush(&mut out);
        assert_eq!(out.len(), 1 + 2 * FRAME_SAMPLES);
        assert!(out[7..].iter().all(|&s| s == 0));
    }

    #[test]
    fn samples_round_and_saturate() {
        assert_eq!(to_i16(0.0), 0);
        assert_eq!(to_i16(1.0), i16::MAX);
        assert_eq!(to_i16(-1.0), i16::MIN);
        assert_eq!(to_i16(1e9), i16::MAX);
        assert_eq!(to_i16(-1e9), i16::MIN);
        assert_eq!(to_i16(1.5 / 32768.0), 2);
        assert_eq!(to_i16(-1.5 / 32768.0), -2);
        assert_eq!(to_i16(f32::NAN), 0);
        assert_eq!(
            [log2(0), log2(1), log2(2), log2(511), log2(512)],
            [0, 0, 1, 8, 9]
        );
    }
}
