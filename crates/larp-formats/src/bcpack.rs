//! BCPack: lossless packing of BC1-BC7 block streams, as the console's
//! DirectStorage hardware unpacks them. Decode only; BC2 is left out (no
//! title data uses it).
//!
//! A packed stream has no header. It is 12 or 16 interleaved rANS *lanes*;
//! each lane is a run of fragments (header byte, length, payload) coded with
//! one of 128 static models, and a fixed schedule decides which lane takes
//! the next input byte. The lanes' symbols form one record per block: two
//! back references (to one of the last 256 blocks, or to a per-format
//! dictionary that stands in for blocks -1 to -255) and the residuals of the
//! endpoints and indices against them. The models, the index rank tables,
//! the BC7 control codes and the dictionaries are constants of the format,
//! kept in `bcpack-tables.bin` beside this file ([`Tables::builtin`]).

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Error(pub &'static str);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "BCPack: {}", self.0)
    }
}

impl std::error::Error for Error {}

const MODELS: usize = 128;
const BUCKETS: usize = 9;
const HISTORY: usize = 256;
const DICTIONARY: usize = 255;
/// rANS: decode while the state is above this, read while below.
const LOW: u32 = 1 << 24;
/// Input bytes per schedule round.
const ROUND_BYTES: usize = 8;

/// The tables larp ships with (see [`Tables::parse`]).
const BUILTIN: &[u8] = include_bytes!("bcpack-tables.bin");

/// What decides this decoder's output: its source and its tables. The
/// storage module's store of decoded results is valid only for the decoder
/// that filled it, and is emptied when either changes.
pub const IDENTITY: [&[u8]; 2] = [include_bytes!("bcpack.rs"), BUILTIN];

/// Bytes of the table file (see [`Tables::parse`]).
pub const TABLES_SIZE: usize = MODELS * BUCKETS * 2
    + 256
    + 64
    + 256
    + 64
    + 64
    + 512 * 2
    + DICTIONARY * (6 + 16 + 8 + 32 + 2 + 16 + 4 + 32 + 25 + 33 + 50 + 66);

/// Endpoints and indices of BC1, BC3, BC4 and BC5: small unsigned values,
/// summed per element modulo the element's width.
#[derive(Clone, Copy, Default)]
struct Plain {
    ep: [u8; 8],
    ix: [u8; 32],
}

#[derive(Clone, Copy, Default)]
struct Bc6Ep {
    /// Endpoint 0 R G B, then endpoints 1-3, left-aligned and biased.
    e: [[u16; 3]; 4],
}

#[derive(Clone, Copy, Default)]
struct Bc6Ix {
    mode: u8,
    ix: [i16; 16],
}

#[derive(Clone, Copy, Default)]
struct Bc7Ep {
    ctrl: u16,
    /// Per subset: R0 R1 G0 G1 B0 B1 A0 A1, left-aligned.
    rows: [[u16; 8]; 3],
}

#[derive(Clone, Copy, Default)]
struct Bc7Ix {
    bits: [u8; 2],
    ix: [[i16; 16]; 2],
}

/// The format's constant tables.
pub struct Tables {
    freq: [[u32; BUCKETS]; MODELS],
    /// Each bucket's first slot; 65536 past the model's last, and one more
    /// 65536 at the end so a bucket always has a next start.
    start: [[u32; BUCKETS + 1]; MODELS],
    /// Per model, the bucket of the first slot of each 256-slot window: the
    /// search for a slot's bucket starts there and seldom moves on.
    bucket: Box<[[u8; 256]; MODELS]>,
    /// ceil(2^32 / freq): exact division for the offsets inside a bucket.
    recip: [[u64; BUCKETS]; MODELS],
    /// Per model, `(start[m][1..9] - 1) ^ 0x8000` for signed 16-bit SIMD
    /// bucket comparisons across all 16 lanes at once.
    #[cfg(target_arch = "x86_64")]
    simd_start_m1_bias: [[u16; 8]; MODELS],
    /// Indexed by `(model << 4) | bucket`: low 16 bits = effective start
    /// (`1` for bucket 0, `start[m][b]` for `b > 0`), high 16 bits = effective
    /// frequency (`freq[m][0] - 1` for bucket 0, `freq[m][b]` for `b > 0`).
    #[cfg(target_arch = "x86_64")]
    simd_start_freq: Box<[u32; MODELS * 16]>,
    /// Indexed by `(model << 4) | bucket`: `0` for bucket 0, `1` sentinel when
    /// `b > 0 && freq[m][b] == 1` (since `ceil(2^32 / freq) >= 65538` for all
    /// `freq >= 2`), otherwise `recip[m][b] as u32`.
    #[cfg(target_arch = "x86_64")]
    simd_recip: Box<[u32; MODELS * 16]>,
    rank1: [u8; 256],
    rank3a: [u8; 64],
    rank3c: [u8; 256],
    rank4: [u8; 64],
    rank5: [u8; 64],
    ctrl7: [u16; 512],
    bc1: Vec<Plain>,
    bc3: Vec<Plain>,
    bc4: Vec<Plain>,
    bc5: Vec<Plain>,
    bc6: Vec<(Bc6Ep, Bc6Ix)>,
    bc7: Vec<(Bc7Ep, Bc7Ix)>,
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn bytes<const N: usize>(&mut self) -> [u8; N] {
        let (head, rest) = self.0.split_at(N);
        self.0 = rest;
        head.try_into().unwrap_or([0; N])
    }
    fn u8(&mut self) -> u8 {
        self.bytes::<1>()[0]
    }
    fn u16(&mut self) -> u16 {
        u16::from_le_bytes(self.bytes())
    }
}

impl Tables {
    /// The tables larp ships with.
    pub fn builtin() -> Result<Tables, Error> {
        Tables::parse(BUILTIN)
    }

    /// Reads the table file: 128 x 9 u16 model frequencies (per bucket, the
    /// frequency of each of its symbols), the rank tables (BC1 256 B, BC3
    /// alpha 64 B and colour 256 B, BC4 64 B, BC5 64 B), 512 u16 BC7 control
    /// words, then 255 dictionary entries per format in format order: BC1
    /// 6 + 16 B, BC3 8 + 32 B, BC4 2 + 16 B, BC5 4 + 32 B, BC6H (u8 mode,
    /// 12 u16, u8 mode, 16 i16), BC7 (u16 control, 24 u16, 2 u8, 32 i16).
    /// Little-endian, no padding. Every model must tile 65536.
    pub fn parse(bytes: &[u8]) -> Result<Tables, Error> {
        Tables::parse_with(bytes, old_bc7_reading())
    }

    /// [`Tables::parse`], with the BC7 dictionary's indices read as before
    /// the fix when `old_bc7` is set (see [`old_bc7_reading`]).
    pub fn parse_with(bytes: &[u8], old_bc7: bool) -> Result<Tables, Error> {
        if bytes.len() != TABLES_SIZE {
            return Err(Error("table file has the wrong size"));
        }
        let mut r = Reader(bytes);
        let mut freq = [[0u32; BUCKETS]; MODELS];
        let mut start = [[0u32; BUCKETS + 1]; MODELS];
        let mut bucket = Box::new([[0u8; 256]; MODELS]);
        let mut recip = [[0u64; BUCKETS]; MODELS];
        #[cfg(target_arch = "x86_64")]
        let mut simd_start_m1_bias = [[0u16; 8]; MODELS];
        #[cfg(target_arch = "x86_64")]
        let mut simd_start_freq = Box::new([0u32; MODELS * 16]);
        #[cfg(target_arch = "x86_64")]
        let mut simd_recip = Box::new([0u32; MODELS * 16]);
        for m in 0..MODELS {
            for f in &mut freq[m] {
                *f = u32::from(r.u16());
            }
            // Model 16 g + shape has g + 2 buckets; bucket b > 0 holds 2^(b-1) symbols.
            let used = m / 16 + 2;
            let mut at = 0u32;
            for b in 0..used {
                if freq[m][b] == 0 {
                    return Err(Error("a model has an empty bucket"));
                }
                start[m][b] = at;
                recip[m][b] = (1u64 << 32).div_ceil(u64::from(freq[m][b]));
                at += freq[m][b] << b.saturating_sub(1);
            }
            if at != 1 << 16 {
                return Err(Error("a model does not tile 65536"));
            }
            start[m][used..].fill(1 << 16);
            for (window, b) in bucket[m].iter_mut().enumerate() {
                let first = (window as u32) << 8;
                *b = start[m][1..].iter().filter(|&&s| s <= first).count() as u8;
            }
            #[cfg(target_arch = "x86_64")]
            {
                for k in 0..8 {
                    simd_start_m1_bias[m][k] = ((start[m][k + 1] - 1) as u16) ^ 0x8000;
                }
                let base = m << 4;
                // Bucket 0: effective start = 1, effective freq = freq[0] - 1, recip = 0.
                simd_start_freq[base] = 1 | ((freq[m][0] - 1) << 16);
                simd_recip[base] = 0;
                for b in 1..used {
                    simd_start_freq[base + b] = start[m][b] | (freq[m][b] << 16);
                    simd_recip[base + b] = if freq[m][b] == 1 {
                        1
                    } else {
                        recip[m][b] as u32
                    };
                }
            }
        }
        let rank1 = r.bytes();
        let rank3a = r.bytes();
        let rank3c = r.bytes();
        let rank4 = r.bytes();
        let rank5 = r.bytes();
        let mut ctrl7 = [0u16; 512];
        for c in &mut ctrl7 {
            *c = r.u16();
        }
        let mut plain = |ep: usize, ix: usize| {
            (0..DICTIONARY)
                .map(|_| {
                    let mut p = Plain::default();
                    for v in &mut p.ep[..ep] {
                        *v = r.u8();
                    }
                    for v in &mut p.ix[..ix] {
                        *v = r.u8();
                    }
                    p
                })
                .collect::<Vec<_>>()
        };
        let bc1 = plain(6, 16);
        let bc3 = plain(8, 32);
        let bc4 = plain(2, 16);
        let bc5 = plain(4, 32);
        let bc6 = (0..DICTIONARY)
            .map(|_| {
                // The endpoint entry's mode byte plays no part in decoding.
                r.u8();
                let mut ep = Bc6Ep::default();
                for v in ep.e.as_flattened_mut() {
                    *v = r.u16();
                }
                let mut ix = Bc6Ix {
                    mode: r.u8(),
                    ..Default::default()
                };
                for v in &mut ix.ix {
                    *v = r.u16() as i16;
                }
                (ep, ix)
            })
            .collect();
        let bc7 = (0..DICTIONARY)
            .map(|_| {
                let mut ep = Bc7Ep {
                    ctrl: r.u16(),
                    ..Default::default()
                };
                for v in ep.rows.as_flattened_mut() {
                    *v = r.u16();
                }
                let mut ix = Bc7Ix {
                    bits: [r.u8(), r.u8()],
                    ..Default::default()
                };
                // The 32 index slots follow the widths. The first word holds
                // the widths again in all entries but the first, yet the
                // console's decoder (GDK BCPack.dll, compared byte for byte on
                // the title's streams) takes it as pixel 0's index: read the
                // old way, the stored indices land one pixel early and BC7
                // blocks built from the dictionary come out wrong. The last
                // word spills into set 1, which no entry uses (0 bits).
                if old_bc7 {
                    // The reading before the fix: skip the word, 31 indices.
                    r.u16();
                    for v in &mut ix.ix.as_flattened_mut()[..31] {
                        *v = r.u16() as i16;
                    }
                } else {
                    for v in ix.ix.as_flattened_mut() {
                        *v = r.u16() as i16;
                    }
                }
                (ep, ix)
            })
            .collect();
        Ok(Tables {
            freq,
            start,
            bucket,
            recip,
            #[cfg(target_arch = "x86_64")]
            simd_start_m1_bias,
            #[cfg(target_arch = "x86_64")]
            simd_start_freq,
            #[cfg(target_arch = "x86_64")]
            simd_recip,
            rank1,
            rank3a,
            rank3c,
            rank4,
            rank5,
            ctrl7,
            bc1,
            bc3,
            bc4,
            bc5,
            bc6,
            bc7,
        })
    }
}

/// `LARP_BCPACK_OLD_BC7=1`: read the BC7 dictionary's indices as before the
/// fix (skip the word after the widths, 31 indices), for an A/B. Off by
/// default: that reading differs from the console's decoder.
pub fn old_bc7_reading() -> bool {
    std::env::var_os("LARP_BCPACK_OLD_BC7").is_some_and(|v| v == "1")
}

/// Up to 16 lanes of two symbols each. The lane state and block history
/// live across refills, so the record buffer stays at 8 KiB for any image.
const CHUNK_BLOCKS: usize = 256;
const MAX_STRIDE: usize = 32;

#[allow(clippy::large_enum_variant)] // One stack-resident history per decode.
enum History {
    Plain([Plain; HISTORY]),
    Bc6([(Bc6Ep, Bc6Ix); HISTORY]),
    Bc7([(Bc7Ep, Bc7Ix); HISTORY]),
}

/// Absolute block number, record and output bytes.
type Block<'a> = (usize, (&'a [u8], &'a mut [u8]));

/// Unpacks `src` (BC number `bc`, 1 and 3-7) into `dst`, whose length gives
/// the block count. The stream carries no size: bytes after the last one the
/// lanes need are ignored, a stream that runs out is an error. On error
/// the destination may contain a partially decoded image.
pub fn decode(bc: u8, src: &[u8], dst: &mut [u8], tables: &Tables) -> Result<(), Error> {
    decode_impl(bc, src, dst, tables, true)
}

fn decode_impl(
    bc: u8,
    src: &[u8],
    dst: &mut [u8],
    tables: &Tables,
    simd: bool,
) -> Result<(), Error> {
    // The smallest mip levels hold at most 64 blocks in 512 bytes.
    // Avoid zeroing the full record buffer for these short streams.
    if dst.len() <= 512 {
        return decode_buffered(bc, src, dst, tables, simd, &mut [[0; MAX_STRIDE]; 64]);
    }
    decode_buffered(bc, src, dst, tables, simd, &mut [[0; MAX_STRIDE]; CHUNK_BLOCKS])
}

fn decode_buffered(
    bc: u8,
    src: &[u8],
    dst: &mut [u8],
    tables: &Tables,
    simd: bool,
    scratch: &mut [[u8; MAX_STRIDE]],
) -> Result<(), Error> {
    let block = match bc {
        1 | 4 => 8,
        3 | 5 | 6 | 7 => 16,
        _ => return Err(Error("unsupported BC format")),
    };
    if dst.is_empty() || !dst.len().is_multiple_of(block) {
        return Err(Error("destination is not a whole number of blocks"));
    }
    let blocks = dst.len() / block;
    let (widths, per): (&[u8], usize) = match bc {
        1 => (&[7, 7, 4, 5, 4, 4, 5, 4, 7, 7, 7, 7], 1),
        3 => (&[3, 3, 7, 5, 5, 5, 5, 4, 5, 4, 7, 7], 2),
        4 => (&[7, 7, 7, 7, 5, 5, 5, 5, 5, 5, 5, 5], 1),
        5 => (&[3, 3, 7, 7, 5, 5, 5, 5, 5, 5, 5, 5], 2),
        6 => (&[3, 3, 7, 7, 7, 4, 4, 4, 5, 5, 5, 7, 7, 7, 7, 4], 2),
        _ => (&[3, 3, 7, 7, 7, 7, 7, 6, 6, 4, 5, 7, 7, 7, 7, 4], 2),
    };
    let stride = widths.len() * per;
    let capacity = scratch.len().min(blocks);
    let records = &mut scratch.as_flattened_mut()[..capacity * stride];
    let mut history = match bc {
        6 => History::Bc6([Default::default(); HISTORY]),
        7 => History::Bc7([Default::default(); HISTORY]),
        _ => History::Plain([Plain::default(); HISTORY]),
    };
    let mut first = 0;
    let mut result = Ok(());
    let mut emit = |chunk: &[u8]| {
        // Finish the lanes even after a bad block. As in the whole-image
        // decoder, a malformed or truncated lane takes precedence.
        if result.is_err() {
            return;
        }
        let end = first + chunk.len() / stride;
        let out = dst[first * block..end * block].chunks_exact_mut(block);
        let batch = (first..).zip(chunk.chunks_exact(stride).zip(out));
        let t = tables;
        result = match &mut history {
            History::Plain(h) => match bc {
                1 => plain(batch, h, &t.bc1, &BC1, |s| bc1_residual(t, s), bc1_pack),
                3 => plain(batch, h, &t.bc3, &BC3, |s| bc3_residual(t, s), bc3_pack),
                4 => plain(batch, h, &t.bc4, &BC4, |s| bc4_residual(t, s), bc4_pack),
                _ => plain(batch, h, &t.bc5, &BC5, |s| bc5_residual(t, s), bc5_pack),
            },
            History::Bc6(h) => bc6(batch, h, &t.bc6),
            History::Bc7(h) => bc7(batch, h, t),
        };
        first = end;
    };
    if simd {
        lanes_decode(tables, widths, per, blocks, src, records, &mut emit)?;
    } else {
        let mut next = src.iter().copied();
        lanes(tables, widths, per, blocks, |_| next.next(), records, &mut emit)?;
    }
    result
}

// Lanes.

// The encoder can omit one or two trailing zero bytes from the normalized
// state. See @wish131400's single-block streams (larpcity/larp#1855) and
// @SergeAx's fast-bcpack decoder (skuza-oss/vodka#470).
fn legal_end(x: u32) -> bool {
    x == LOW || x == LOW >> 8 || x == LOW >> 16
}

const BAD_END: Error = Error("invalid BCPack lane end state");

#[derive(Clone, Copy, Default)]
struct Lane {
    /// Symbol bits - 1 at the full alphabet.
    width: u8,
    /// 0 header, 1 length (low byte), 2 length high byte, 3 payload.
    phase: u8,
    long: bool,
    reset: bool,
    model: u8,
    need: bool,
    latch: Option<u8>,
    out: Option<u8>,
    stalled: bool,
    x: u32,
    left: u32,
}

impl Lane {
    /// One step: take the latched byte (header, length or payload) and
    /// decode at most one symbol.
    fn step(&mut self, t: &Tables, draining: bool) -> Result<(), Error> {
        if self.phase != 3 {
            let Some(b) = self.latch.take() else {
                return Ok(());
            };
            self.need = true;
            match self.phase {
                0 => {
                    // The top two bits shrink the alphabet; width >= 3.
                    let group = self.width - (b >> 6);
                    self.model = group * 16 + (b & 15);
                    self.reset = b & 0x10 != 0;
                    self.long = b & 0x20 != 0;
                    self.left = 0;
                    self.phase = 1;
                }
                1 if self.long => {
                    self.left = b.into();
                    self.phase = 2;
                }
                1 => {
                    self.left = u32::from(b) + 1;
                    self.phase = 3;
                }
                _ => {
                    self.left = (u32::from(b) << 8 | self.left) + 257;
                    self.phase = 3;
                }
            }
            return Ok(());
        }
        let mut x = self.x;
        let consumed = if x < LOW && let Some(b) = self.latch.take() {
            self.left = self.left.wrapping_sub(1);
            x = x << 8 | u32::from(b);
            true
        } else {
            false
        };
        self.need = self.left != 0 && self.latch.is_none();
        if draining {
            // The last symbol has been handed off. Finish the declared
            // payload in feeder order, without starting another fragment.
            if x > LOW {
                return Err(BAD_END);
            }
            self.x = x;
        } else if x > LOW {
            let freq = &t.freq[usize::from(self.model)];
            let start = &t.start[usize::from(self.model)];
            let slot = x & 0xffff;
            // The bucket: starts are ascending, and 65536 past the model's last.
            let b = bucket_of(t, self.model, slot);
            // Bucket 0 holds symbol 0, which owns slots 1 .. f[0] - 1 (slot 0
            // is never used). Bucket b > 0 holds 2^(b-1) symbols of frequency
            // f[b] from start[b] on; offset and frequency are below 2^16, where
            // the reciprocal divides exactly.
            let (sym, f, rem) = if b == 0 {
                (0, freq[0] - 1, slot.wrapping_sub(1))
            } else {
                let offset = slot - start[b];
                let q = ((u64::from(offset) * t.recip[usize::from(self.model)][b]) >> 32) as u32;
                ((1u32 << (b - 1)) + q, freq[b], offset - q * freq[b])
            };
            self.x = (x >> 16).wrapping_mul(f).wrapping_add(rem);
            self.out = Some(sym as u8);
        } else if self.left != 0 || (consumed && x < LOW) {
            // A short final refill spends one more cycle draining before
            // requesting a header. Otherwise it takes another lane's byte.
            self.x = x;
        } else {
            self.phase = 0;
            self.need = self.latch.is_none();
            if self.reset {
                if !legal_end(x) {
                    return Err(BAD_END);
                }
                self.x = 0;
            } else {
                self.x = x;
            }
        }
        Ok(())
    }
}

/// The bucket holding `slot` (below 65536): the last whose start is at or
/// below it. The window table gives the bucket of the window's first slot;
/// later buckets that start inside the window are stepped over.
#[inline]
fn bucket_of(t: &Tables, model: u8, slot: u32) -> usize {
    let start = &t.start[usize::from(model)];
    let mut b = usize::from(t.bucket[usize::from(model)][(slot >> 8) as usize]);
    while start[b + 1] <= slot {
        b += 1;
    }
    b
}

/// Decodes `per` symbols per block on every lane into `records` (one record
/// of `widths.len() * per` symbols per block), taking input from `fetch`
/// (given the lane that takes the byte) in the order of the schedule: each
/// round the lanes step in order and take at most 8 bytes between them.
// shortcut: one lane step at a time (BC1 roughly 30-60 MB/s, BC7 15-20 MB/s
// on one core); if texture streaming needs more, run the schedule only to
// split the input per lane and decode the lanes apart.
fn lanes(
    t: &Tables,
    widths: &[u8],
    per: usize,
    blocks: usize,
    mut fetch: impl FnMut(usize) -> Option<u8>,
    records: &mut [u8],
    emit: &mut dyn FnMut(&[u8]),
) -> Result<(), Error> {
    let mut lanes = [Lane::default(); 16];
    let lanes = &mut lanes[..widths.len()];
    for (lane, &width) in lanes.iter_mut().zip(widths) {
        lane.width = width;
        lane.need = true;
    }
    let stride = widths.len() * per;
    let full = (1u32 << widths.len()) - 1;
    let (mut pos, mut done, mut idle) = (0, 0u32, 0);
    // Where symbol `pos` of lane 0 goes; lane j's is `per * j` further on.
    let mut at = 0;
    while pos < blocks * per {
        let last = pos + 1 == blocks * per;
        let (mut taken, mut moved) = (0, false);
        for (j, lane) in lanes.iter_mut().enumerate() {
            let bit = 1 << j;
            if !lane.stalled {
                lane.step(t, last && done & bit != 0)?;
            }
            let waiting = lane.out.is_some() && done & bit != 0;
            if lane.need
                && !waiting
                && taken < ROUND_BYTES
                && let Some(b) = fetch(j)
            {
                lane.latch = Some(b);
                taken += 1;
            }
            // Neither a full round nor EOF grants a missing byte.
            lane.stalled = waiting || (lane.need && lane.latch.is_none());
            if !lane.stalled
                && let Some(sym) = lane.out.take()
            {
                records[at + j * per] = sym;
                done |= bit;
                moved = true;
            }
        }
        if done == full && (!last || lanes.iter().all(|lane| lane.left == 0)) {
            if last && lanes.iter().any(|lane| !legal_end(lane.x)) {
                return Err(BAD_END);
            }
            pos += 1;
            at += if pos.is_multiple_of(per) {
                stride - per + 1
            } else {
                1
            };
            if at == records.len() {
                emit(records);
                at = 0;
            }
            done = 0;
            moved = true;
        }
        // Nothing read and nothing delivered for a few rounds: no lane can go on.
        idle = if taken > 0 || moved { 0 } else { idle + 1 };
        if idle > 3 {
            return Err(Error("the stream ends early or is corrupt"));
        }
    }
    if at != 0 {
        emit(&records[..at]);
    }
    Ok(())
}

/// Decodes `src` into `records` using runtime-dispatched AVX2 SIMD when
/// available, falling back to [`lanes`] on other CPUs.
fn lanes_decode(
    t: &Tables,
    widths: &[u8],
    per: usize,
    blocks: usize,
    src: &[u8],
    records: &mut [u8],
    emit: &mut dyn FnMut(&[u8]),
) -> Result<(), Error> {
    #[cfg(target_arch = "x86_64")]
    if std::arch::is_x86_feature_detected!("avx2") {
        // SAFETY: AVX2 support was checked immediately above.
        return unsafe { simd::lanes_avx2(t, widths, per, blocks, src, records, emit) };
    }
    let mut next = src.iter().copied();
    lanes(t, widths, per, blocks, |_| next.next(), records, emit)
}

#[cfg(target_arch = "x86_64")]
mod simd {
    use std::arch::x86_64::*;

    use super::{Error, LOW, ROUND_BYTES, Tables};

    #[repr(C, align(64))]
    struct Align64<T>(T);

    /// Base symbol of each bucket: `[0, 1, 2, 4, 8, 16, 32, 64, 128, ...]`.
    const BASE_SYM_LUT: [u8; 16] = [0, 1, 2, 4, 8, 16, 32, 64, 128, 0, 0, 0, 0, 0, 0, 0];

    /// For each 8-bit mask `m`, `EXPAND_SHUF[m][i]` gives the contiguous source
    /// byte index `popcnt(m & ((1 << i) - 1))` when bit `i` is set, else `0x80`.
    const EXPAND_SHUF: [[u8; 8]; 256] = {
        let mut table = [[0x80u8; 8]; 256];
        let mut m = 0usize;
        while m < 256 {
            let mut idx = 0u8;
            let mut i = 0usize;
            while i < 8 {
                if (m >> i) & 1 != 0 {
                    table[m][i] = idx;
                    idx += 1;
                }
                i += 1;
            }
            m += 1;
        }
        table
    };

    /// For each 8-bit mask `m`, `EXPAND_BLEND[m][i]` is `0xFF` when bit `i` is
    /// set and `0x00` when clear (for `vblendvb` / byte masking).
    const EXPAND_BLEND: [[u8; 8]; 256] = {
        let mut table = [[0u8; 8]; 256];
        let mut m = 0usize;
        while m < 256 {
            let mut i = 0usize;
            while i < 8 {
                if (m >> i) & 1 != 0 {
                    table[m][i] = 0xff;
                }
                i += 1;
            }
            m += 1;
        }
        table
    };

    #[inline(always)]
    fn schedule_take(want: u16, src_rem: usize) -> (usize, u16, u16) {
        let total_wants = want.count_ones() as usize;
        if total_wants <= ROUND_BYTES && total_wants <= src_rem {
            return (total_wants, want, 0);
        }
        let can_take = total_wants.min(ROUND_BYTES).min(src_rem);
        let mut take = 0u16;
        let mut rem = want;
        for _ in 0..can_take {
            let lowbit = rem & rem.wrapping_neg();
            take |= lowbit;
            rem ^= lowbit;
        }
        (can_take, take, want ^ take)
    }

    // Only needed at fragment boundaries, including the final row.
    #[target_feature(enable = "avx2")]
    fn check_ends(mut mask: u16, lo: __m256i, hi: __m256i) -> Result<(), Error> {
        let mut states = [0u32; 16];
        // SAFETY: each unaligned store writes eight distinct u32s.
        unsafe {
            _mm256_storeu_si256(states.as_mut_ptr().cast(), lo);
            _mm256_storeu_si256(states.as_mut_ptr().add(8).cast(), hi);
        }
        while mask != 0 {
            if !super::legal_end(states[mask.trailing_zeros() as usize]) {
                return Err(super::BAD_END);
            }
            mask &= mask - 1;
        }
        Ok(())
    }

    #[inline(always)]
    fn read_u64_tail(src: &[u8], src_pos: usize) -> u64 {
        if src_pos + 8 <= src.len() {
            // SAFETY: checked `src_pos + 8 <= src.len()`.
            unsafe { src.as_ptr().add(src_pos).cast::<u64>().read_unaligned() }
        } else {
            let mut tmp = [0u8; 8];
            let rem = src.len() - src_pos;
            tmp[..rem].copy_from_slice(&src[src_pos..]);
            u64::from_le_bytes(tmp)
        }
    }

    #[inline(always)]
    unsafe fn flush_row(
        records: &mut [u8],
        n_lanes: usize,
        per: usize,
        stride: usize,
        pos: usize,
        row0: &mut __m128i,
        row_syms: __m128i,
    ) {
        if per == 1 {
            // 12 lanes, 1 symbol/block => 12 bytes exact at `pos * 12`.
            let base = pos * stride;
            debug_assert!(base + 12 <= records.len());
            // SAFETY: `pos` is a row in the current chunk, `stride == 12`.
            unsafe {
                let dst = records.as_mut_ptr().add(base);
                _mm_storel_epi64(dst.cast(), row_syms);
                let hi = _mm_extract_epi32::<2>(row_syms) as u32;
                dst.add(8).cast::<u32>().write_unaligned(hi);
            }
        } else if pos & 1 == 0 {
            *row0 = row_syms;
        } else {
            let base = (pos >> 1) * stride;
            debug_assert!(base + stride <= records.len());
            // SAFETY: the chunk contains whole blocks of `n_lanes * 2` bytes.
            unsafe {
                let lo16 = _mm_unpacklo_epi8(*row0, row_syms);
                let hi16 = _mm_unpackhi_epi8(*row0, row_syms);
                let dst = records.as_mut_ptr().add(base);
                _mm_storeu_si128(dst.cast(), lo16);
                if n_lanes == 16 {
                    _mm_storeu_si128(dst.add(16).cast(), hi16);
                } else {
                    _mm_storel_epi64(dst.add(16).cast(), hi16);
                }
            }
        }
    }

    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn avx2_mask_blend_u8(m: u16) -> __m128i {
        _mm_set_epi64x(
            u64::from_le_bytes(EXPAND_BLEND[(m >> 8) as usize]) as i64,
            u64::from_le_bytes(EXPAND_BLEND[(m & 0xff) as usize]) as i64,
        )
    }

    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn avx2_mask_u32_lo_hi(m: u16) -> (__m256i, __m256i) {
        let b = unsafe { avx2_mask_blend_u8(m) };
        let lo = _mm256_cvtepi8_epi32(b);
        let hi = _mm256_cvtepi8_epi32(_mm_srli_si128::<8>(b));
        (lo, hi)
    }

    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn avx2_decode_half(
        x_cur: __m256i,
        b32: __m256i,
        model_shl4: __m256i,
        sf_ptr: *const i32,
        rc_ptr: *const i32,
        v_0xffff: __m256i,
        v_one: __m256i,
    ) -> (__m256i, __m256i) {
        let idx = _mm256_or_si256(model_shl4, b32);
        let (sf, rc) = unsafe {
            (
                _mm256_i32gather_epi32::<4>(sf_ptr, idx),
                _mm256_i32gather_epi32::<4>(rc_ptr, idx),
            )
        };

        let slot = _mm256_and_si256(x_cur, v_0xffff);
        let eff_start = _mm256_and_si256(sf, v_0xffff);
        let eff_freq = _mm256_srli_epi32(sf, 16);
        let offset = _mm256_sub_epi32(slot, eff_start);

        let prod_even = _mm256_mul_epu32(offset, rc);
        let prod_odd = _mm256_mul_epu32(_mm256_srli_epi64(offset, 32), _mm256_srli_epi64(rc, 32));
        let q_even = _mm256_srli_epi64(prod_even, 32);
        let q_mul = _mm256_blend_epi32::<0xAA>(q_even, prod_odd);
        let unit_m = _mm256_cmpeq_epi32(rc, v_one);
        let q = _mm256_blendv_epi8(q_mul, offset, unit_m);

        // Algebraic identity mod 2^32:
        // `(x >> 16) * f + (offset - q * f) == ((x >> 16) - q) * f + offset`.
        let x_dec = _mm256_add_epi32(
            _mm256_mullo_epi32(_mm256_sub_epi32(_mm256_srli_epi32(x_cur, 16), q), eff_freq),
            offset,
        );
        (x_dec, q)
    }

    #[target_feature(enable = "avx2")]
    pub(super) unsafe fn lanes_avx2(
        t: &Tables,
        widths: &[u8],
        per: usize,
        blocks: usize,
        src: &[u8],
        records: &mut [u8],
        emit: &mut dyn FnMut(&[u8]),
    ) -> Result<(), Error> {
        let n_lanes = widths.len();
        debug_assert!(n_lanes == 12 || n_lanes == 16);
        debug_assert!(per == 1 || per == 2);
        let stride = n_lanes * per;
        assert!(!records.is_empty() && records.len().is_multiple_of(stride));
        let chunk_rows = records.len() / n_lanes;
        let mut row = 0;
        let active_mask: u16 = if n_lanes == 16 { 0xffff } else { 0x0fff };

        let mut width_arr = [0u8; 16];
        width_arr[..n_lanes].copy_from_slice(widths);

        let mut phase = [0u8; 16];
        let mut lane_s = Align64([[0u16; 16]; 8]);

        let mut stalled: u16 = 0;
        let mut need: u16 = active_mask;
        let mut has_latch: u16 = 0;
        let mut out_valid: u16 = 0;
        let mut in_phase3: u16 = 0;
        let mut reset_mask: u16 = 0;
        let mut long_mask: u16 = 0;

        let mut x_lo = _mm256_setzero_si256();
        let mut x_hi = _mm256_setzero_si256();
        let mut left_lo = _mm256_setzero_si256();
        let mut left_hi = _mm256_setzero_si256();
        let mut model_lo = _mm256_setzero_si256();
        let mut model_hi = _mm256_setzero_si256();
        let mut latch_bytes = _mm_setzero_si128();
        let mut out_bytes = _mm_setzero_si128();
        let mut row_syms = _mm_setzero_si128();
        let mut row0 = _mm_setzero_si128();

        let v_zero = _mm256_setzero_si256();
        let v_one = _mm256_set1_epi32(1);
        let v_sign = _mm256_set1_epi32(0x8000_0000u32 as i32);
        let v_low_bias = _mm256_set1_epi32((LOW ^ 0x8000_0000) as i32);
        let v_0xffff = _mm256_set1_epi32(0xffff);
        let v_8000 = _mm256_set1_epi16(0x8000u16 as i16);
        let base_sym_lut = unsafe { _mm_loadu_si128(BASE_SYM_LUT.as_ptr().cast()) };

        let sf_ptr: *const i32 = t.simd_start_freq.as_ptr().cast();
        let rc_ptr: *const i32 = t.simd_recip.as_ptr().cast();

        let total_pos = blocks * per;
        let mut pos = 0usize;
        let mut done: u16 = 0;
        let mut idle = 0u32;
        let mut src_pos = 0usize;

        while pos < total_pos {
            let last = pos + 1 == total_pos;
            let step_mask = active_mask & !stalled;
            let p3_mask = step_mask & in_phase3;
            let non_p3 = step_mask & !in_phase3;

            // 1. Header / length transitions (rare).
            if non_p3 != 0 {
                let mut m = non_p3 & has_latch;
                if m != 0 {
                    let mut latch_arr = [0u8; 16];
                    let mut left_arr = [0u32; 16];
                    let mut model_arr = [0u32; 16];
                    unsafe {
                        _mm_storeu_si128(latch_arr.as_mut_ptr().cast(), latch_bytes);
                        _mm256_storeu_si256(left_arr.as_mut_ptr().cast(), left_lo);
                        _mm256_storeu_si256(left_arr.as_mut_ptr().add(8).cast(), left_hi);
                        _mm256_storeu_si256(model_arr.as_mut_ptr().cast(), model_lo);
                        _mm256_storeu_si256(model_arr.as_mut_ptr().add(8).cast(), model_hi);
                    }
                    while m != 0 {
                        let j = m.trailing_zeros() as usize;
                        let bit = 1u16 << j;
                        m ^= bit;
                        let b = latch_arr[j];
                        has_latch &= !bit;
                        need |= bit;
                        match phase[j] {
                            0 => {
                                let group = width_arr[j] - (b >> 6);
                                let model = usize::from(group * 16 + (b & 15));
                                model_arr[j] = (model as u32) << 4;
                                let s = &t.simd_start_m1_bias[model];
                                for k in 0..8 {
                                    lane_s.0[k][j] = s[k];
                                }
                                if b & 0x10 != 0 {
                                    reset_mask |= bit;
                                } else {
                                    reset_mask &= !bit;
                                }
                                if b & 0x20 != 0 {
                                    long_mask |= bit;
                                } else {
                                    long_mask &= !bit;
                                }
                                left_arr[j] = 0;
                                phase[j] = 1;
                            }
                            1 if long_mask & bit != 0 => {
                                left_arr[j] = u32::from(b);
                                phase[j] = 2;
                            }
                            1 => {
                                left_arr[j] = u32::from(b) + 1;
                                phase[j] = 3;
                                in_phase3 |= bit;
                            }
                            _ => {
                                left_arr[j] = (u32::from(b) << 8 | left_arr[j]) + 257;
                                phase[j] = 3;
                                in_phase3 |= bit;
                            }
                        }
                    }
                    unsafe {
                        left_lo = _mm256_loadu_si256(left_arr.as_ptr().cast());
                        left_hi = _mm256_loadu_si256(left_arr.as_ptr().add(8).cast());
                        model_lo = _mm256_loadu_si256(model_arr.as_ptr().cast());
                        model_hi = _mm256_loadu_si256(model_arr.as_ptr().add(8).cast());
                    }
                }
            }

            // 2. Hot rANS step across all active phase-3 lanes in parallel (2 x 8-wide AVX2).
            if p3_mask != 0 {
                unsafe {
                    let lt_lo = _mm256_cmpgt_epi32(v_low_bias, _mm256_xor_si256(x_lo, v_sign));
                    let lt_hi = _mm256_cmpgt_epi32(v_low_bias, _mm256_xor_si256(x_hi, v_sign));
                    let lt_low = (_mm256_movemask_ps(_mm256_castsi256_ps(lt_lo)) as u16)
                        | ((_mm256_movemask_ps(_mm256_castsi256_ps(lt_hi)) as u16) << 8);

                    let consume = p3_mask & lt_low & has_latch;
                    let (x_cur_lo, x_cur_hi) = if consume != 0 {
                        let (cm_lo, cm_hi) = avx2_mask_u32_lo_hi(consume);
                        left_lo = _mm256_add_epi32(left_lo, cm_lo); // cm is -1 where set
                        left_hi = _mm256_add_epi32(left_hi, cm_hi);
                        let l_lo = _mm256_cvtepu8_epi32(latch_bytes);
                        let l_hi = _mm256_cvtepu8_epi32(_mm_srli_si128::<8>(latch_bytes));
                        let sh_lo = _mm256_or_si256(_mm256_slli_epi32(x_lo, 8), l_lo);
                        let sh_hi = _mm256_or_si256(_mm256_slli_epi32(x_hi, 8), l_hi);
                        has_latch &= !consume;
                        (
                            _mm256_blendv_epi8(x_lo, sh_lo, cm_lo),
                            _mm256_blendv_epi8(x_hi, sh_hi, cm_hi),
                        )
                    } else {
                        (x_lo, x_hi)
                    };

                    let lz_lo = _mm256_cmpeq_epi32(left_lo, v_zero);
                    let lz_hi = _mm256_cmpeq_epi32(left_hi, v_zero);
                    let left_zero = (_mm256_movemask_ps(_mm256_castsi256_ps(lz_lo)) as u16)
                        | ((_mm256_movemask_ps(_mm256_castsi256_ps(lz_hi)) as u16) << 8);
                    let left_nz = !left_zero;

                    let gt_lo = _mm256_cmpgt_epi32(_mm256_xor_si256(x_cur_lo, v_sign), v_low_bias);
                    let gt_hi = _mm256_cmpgt_epi32(_mm256_xor_si256(x_cur_hi, v_sign), v_low_bias);
                    let gt_low = (_mm256_movemask_ps(_mm256_castsi256_ps(gt_lo)) as u16)
                        | ((_mm256_movemask_ps(_mm256_castsi256_ps(gt_hi)) as u16) << 8);

                    // Like Lane::step, a lane that delivered its last symbol
                    // drains only its own remaining bytes. It cannot restart.
                    let draining = if last { done } else { 0 };
                    let decode_mask = p3_mask & gt_low;
                    if decode_mask & draining != 0 {
                        return Err(super::BAD_END);
                    }
                    let mut end_frag = p3_mask & !gt_low & left_zero & !draining;
                    // A refill below LOW must drain for one cycle, just
                    // like Lane::step. An exact LOW can request a header now.
                    if end_frag & consume != 0 {
                        let low = _mm256_set1_epi32(LOW as i32);
                        let eq_lo = _mm256_cmpeq_epi32(x_cur_lo, low);
                        let eq_hi = _mm256_cmpeq_epi32(x_cur_hi, low);
                        let at_low = (_mm256_movemask_ps(_mm256_castsi256_ps(eq_lo)) as u16)
                            | ((_mm256_movemask_ps(_mm256_castsi256_ps(eq_hi)) as u16) << 8);
                        end_frag &= !consume | at_low;
                    }
                    // Commit every refill. A reset clears its state below.
                    let carry_mask = consume & !gt_low;

                    need = (need & !p3_mask) | (p3_mask & (left_nz | end_frag) & !has_latch);

                    if decode_mask != 0 {
                        // Pack all 16 slots into one __m256i (16 x u16) for single-pass bucket search.
                        let sl_lo = _mm256_and_si256(x_cur_lo, v_0xffff);
                        let sl_hi = _mm256_and_si256(x_cur_hi, v_0xffff);
                        let slot16 =
                            _mm256_permute4x64_epi64::<0xD8>(_mm256_packus_epi32(sl_lo, sl_hi));
                        let slot_b = _mm256_xor_si256(slot16, v_8000);
                        let c0 = _mm256_cmpgt_epi16(
                            slot_b,
                            _mm256_load_si256(lane_s.0[0].as_ptr().cast()),
                        );
                        let c1 = _mm256_cmpgt_epi16(
                            slot_b,
                            _mm256_load_si256(lane_s.0[1].as_ptr().cast()),
                        );
                        let c2 = _mm256_cmpgt_epi16(
                            slot_b,
                            _mm256_load_si256(lane_s.0[2].as_ptr().cast()),
                        );
                        let c3 = _mm256_cmpgt_epi16(
                            slot_b,
                            _mm256_load_si256(lane_s.0[3].as_ptr().cast()),
                        );
                        let c4 = _mm256_cmpgt_epi16(
                            slot_b,
                            _mm256_load_si256(lane_s.0[4].as_ptr().cast()),
                        );
                        let c5 = _mm256_cmpgt_epi16(
                            slot_b,
                            _mm256_load_si256(lane_s.0[5].as_ptr().cast()),
                        );
                        let c6 = _mm256_cmpgt_epi16(
                            slot_b,
                            _mm256_load_si256(lane_s.0[6].as_ptr().cast()),
                        );
                        let c7 = _mm256_cmpgt_epi16(
                            slot_b,
                            _mm256_load_si256(lane_s.0[7].as_ptr().cast()),
                        );
                        let s01 = _mm256_add_epi16(c0, c1);
                        let s23 = _mm256_add_epi16(c2, c3);
                        let s45 = _mm256_add_epi16(c4, c5);
                        let s67 = _mm256_add_epi16(c6, c7);
                        let neg_b16 = _mm256_add_epi16(
                            _mm256_add_epi16(s01, s23),
                            _mm256_add_epi16(s45, s67),
                        );
                        let b16 = _mm256_sub_epi16(v_zero, neg_b16);

                        let b32_lo = _mm256_cvtepu16_epi32(_mm256_castsi256_si128(b16));
                        let b32_hi = _mm256_cvtepu16_epi32(_mm256_extracti128_si256::<1>(b16));

                        let (x_dec_lo, q_lo) = avx2_decode_half(
                            x_cur_lo, b32_lo, model_lo, sf_ptr, rc_ptr, v_0xffff, v_one,
                        );
                        let (x_dec_hi, q_hi) = avx2_decode_half(
                            x_cur_hi, b32_hi, model_hi, sf_ptr, rc_ptr, v_0xffff, v_one,
                        );

                        // Pack 16 q values (0..128) and 16 b values (0..8) to bytes.
                        let q16 = _mm256_permute4x64_epi64::<0xD8>(_mm256_packus_epi32(q_lo, q_hi));
                        let q_bytes = _mm_packus_epi16(
                            _mm256_castsi256_si128(q16),
                            _mm256_extracti128_si256::<1>(q16),
                        );
                        let b_bytes = _mm_packus_epi16(
                            _mm256_castsi256_si128(b16),
                            _mm256_extracti128_si256::<1>(b16),
                        );
                        let base_sym = _mm_shuffle_epi8(base_sym_lut, b_bytes);
                        let sym_bytes = _mm_add_epi8(base_sym, q_bytes);
                        if decode_mask == active_mask {
                            out_bytes = sym_bytes;
                            out_valid = active_mask;
                            x_lo = x_dec_lo;
                            x_hi = x_dec_hi;
                        } else {
                            let dec_b = avx2_mask_blend_u8(decode_mask);
                            out_bytes = _mm_blendv_epi8(out_bytes, sym_bytes, dec_b);
                            out_valid |= decode_mask;

                            if carry_mask != 0 {
                                let (cy_lo, cy_hi) = avx2_mask_u32_lo_hi(carry_mask);
                                x_lo = _mm256_blendv_epi8(x_lo, x_cur_lo, cy_lo);
                                x_hi = _mm256_blendv_epi8(x_hi, x_cur_hi, cy_hi);
                            }
                            let (dm_lo, dm_hi) = avx2_mask_u32_lo_hi(decode_mask);
                            x_lo = _mm256_blendv_epi8(x_lo, x_dec_lo, dm_lo);
                            x_hi = _mm256_blendv_epi8(x_hi, x_dec_hi, dm_hi);
                        }
                    } else if carry_mask != 0 {
                        let (cy_lo, cy_hi) = avx2_mask_u32_lo_hi(carry_mask);
                        x_lo = _mm256_blendv_epi8(x_lo, x_cur_lo, cy_lo);
                        x_hi = _mm256_blendv_epi8(x_hi, x_cur_hi, cy_hi);
                    }

                    if end_frag != 0 {
                        let zero_x = end_frag & reset_mask;
                        if zero_x != 0 {
                            check_ends(zero_x, x_cur_lo, x_cur_hi)?;
                            let (zx_lo, zx_hi) = avx2_mask_u32_lo_hi(zero_x);
                            x_lo = _mm256_andnot_si256(zx_lo, x_lo);
                            x_hi = _mm256_andnot_si256(zx_hi, x_hi);
                        }
                        in_phase3 &= !end_frag;
                        let mut em = end_frag;
                        while em != 0 {
                            let j = em.trailing_zeros() as usize;
                            phase[j] = 0;
                            em &= em - 1;
                        }
                    }
                }
            }

            // 3. Round-robin byte schedule with branchless vpshufb scatter.
            let waiting = out_valid & done;
            let want = need & !waiting;
            let (can_take, take_mask, overflow) = schedule_take(want, src.len() - src_pos);

            if can_take > 0 {
                let raw = read_u64_tail(src, src_pos);
                let lo_m = (take_mask & 0xff) as usize;
                let hi_m = (take_mask >> 8) as usize;
                let lo_cnt = (lo_m as u32).count_ones();
                let raw_hi = raw.checked_shr(lo_cnt * 8).unwrap_or(0);
                unsafe {
                    let src_vec = _mm_set_epi64x(raw_hi as i64, raw as i64);
                    let shuf_lo = u64::from_le_bytes(EXPAND_SHUF[lo_m]);
                    let shuf_hi = u64::from_le_bytes(EXPAND_SHUF[hi_m]) | 0x0808_0808_0808_0808;
                    let shuf = _mm_set_epi64x(shuf_hi as i64, shuf_lo as i64);
                    let expanded = _mm_shuffle_epi8(src_vec, shuf);
                    let blend = avx2_mask_blend_u8(take_mask);
                    latch_bytes = _mm_blendv_epi8(latch_bytes, expanded, blend);
                }
                has_latch |= take_mask;
                src_pos += can_take;
            }

            stalled = waiting | overflow;

            // 4. Deliver decoded symbols into current row; flush when all lanes finish `pos`.
            let deliver = out_valid & !stalled;
            if deliver != 0 {
                unsafe {
                    let deliv_b = avx2_mask_blend_u8(deliver);
                    row_syms = _mm_blendv_epi8(row_syms, out_bytes, deliv_b);
                }
                out_valid &= !deliver;
                done |= deliver;
                idle = 0;
            } else if can_take > 0 {
                idle = 0;
            } else {
                idle += 1;
                if idle > 3 {
                    return Err(Error("the stream ends early or is corrupt"));
                }
            }
            // Once all symbols have been delivered, each pending byte is
            // either latched or awaiting a grant. A drain can finish on a
            // round with no deliveries.
            if done == active_mask && (!last || (has_latch | stalled) == 0) {
                if last {
                    check_ends(active_mask, x_lo, x_hi)?;
                }
                unsafe {
                    flush_row(records, n_lanes, per, stride, row, &mut row0, row_syms);
                }
                pos += 1;
                row += 1;
                if row == chunk_rows {
                    emit(records);
                    row = 0;
                }
                done = 0;
            }
        }
        if row != 0 {
            emit(&records[..row * n_lanes]);
        }
        Ok(())
    }
}

// Blocks.

/// The record's endpoint and index references.
fn references(s: &[u8], paired: bool) -> (usize, usize) {
    let (d, ix) = if paired {
        (interleave(s[0], s[1]), interleave(s[2], s[3]))
    } else {
        (s[0], s[1])
    };
    let delta = (d >> 1) ^ (d & 1).wrapping_neg();
    (usize::from(ix.wrapping_add(delta)), usize::from(ix))
}

/// Two bytes, the first on the even bits. Also used for the paired
/// four-bit references, which need only the low byte.
#[inline]
fn wide(a: u8, b: u8) -> u16 {
    const SPREAD: [u16; 256] = {
        let mut table = [0; 256];
        let mut i = 1;
        while i < 256 {
            table[i] = (table[i / 2] << 2) | (i as u16 & 1);
            i += 1;
        }
        table
    };
    SPREAD[usize::from(a)] | (SPREAD[usize::from(b)] << 1)
}

fn interleave(a: u8, b: u8) -> u8 {
    wide(a, b) as u8
}

/// Block `i`'s reference `r`: 0 none, else `r` blocks back, before the first
/// block into the dictionary.
fn pick<'a, T>(i: usize, r: usize, history: &'a [T], dictionary: &'a [T], zero: &'a T) -> &'a T {
    match r {
        0 => zero,
        r if r <= i => &history[(i - r) % HISTORY],
        r => &dictionary[r - i - 1],
    }
}

/// Zigzag residual (0, -1, 1, -2, ...) modulo 2^bits.
fn zz(v: u8, bits: u32) -> u8 {
    let mask = ((1u32 << bits) - 1) as u8;
    ((v >> 1) ^ if v & 1 != 0 { mask } else { 0 }) & mask
}

/// Element widths of the plain formats' endpoints and indices.
struct Widths {
    ep: [u8; 8],
    ix: [u8; 32],
    paired: bool,
}

const fn widths(ep: [u8; 8], ix3: usize, ix2: usize, paired: bool) -> Widths {
    let mut ix = [0; 32];
    let mut k = 0;
    while k < ix3 + ix2 {
        ix[k] = if k < ix3 { 3 } else { 2 };
        k += 1;
    }
    Widths { ep, ix, paired }
}

const BC1: Widths = widths([5, 6, 5, 5, 6, 5, 0, 0], 0, 16, false);
const BC3: Widths = widths([5, 6, 5, 5, 6, 5, 8, 8], 16, 16, true);
const BC4: Widths = widths([8, 8, 0, 0, 0, 0, 0, 0], 16, 0, false);
const BC5: Widths = widths([8, 8, 8, 8, 0, 0, 0, 0], 32, 0, true);

fn plain<'a>(
    blocks: impl Iterator<Item = Block<'a>>,
    history: &mut [Plain; HISTORY],
    dictionary: &[Plain],
    w: &Widths,
    residual: impl Fn(&[u8]) -> Plain,
    pack: fn(&Plain, &mut [u8]),
) -> Result<(), Error> {
    let zero = Plain::default();
    for (i, (s, block)) in blocks {
        let (ep_ref, ix_ref) = references(s, w.paired);
        let ep_ref = &pick(i, ep_ref, history, dictionary, &zero).ep;
        let ix_ref = &pick(i, ix_ref, history, dictionary, &zero).ix;
        let mut v = residual(s);
        for ((v, r), bits) in v.ep.iter_mut().zip(ep_ref).zip(w.ep) {
            *v = v.wrapping_add(*r) & ((1u16 << bits) - 1) as u8;
        }
        for ((v, r), bits) in v.ix.iter_mut().zip(ix_ref).zip(w.ix) {
            *v = v.wrapping_add(*r) & ((1u8 << bits) - 1);
        }
        history[i % HISTORY] = v;
        pack(&v, block);
    }
    Ok(())
}

/// 2-bit index residuals: one symbol per 2x2 quad.
fn quads(rank: &[u8; 256], s: &[u8], ix: &mut [u8]) {
    for (q, &sym) in s.iter().enumerate() {
        let v = rank[usize::from(sym)];
        let base = (q >> 1) * 8 + (q & 1) * 2;
        for (k, p) in [0, 1, 4, 5].into_iter().enumerate() {
            ix[base + p] = v >> (2 * k) & 3;
        }
    }
}

/// 3-bit index residuals: one symbol per two pixels in raster order.
fn pairs(rank: &[u8; 64], s: &[u8], ix: &mut [u8]) {
    for (k, &sym) in s.iter().enumerate() {
        let v = rank[usize::from(sym & 63)];
        ix[2 * k] = v & 7;
        ix[2 * k + 1] = v >> 4 & 7;
    }
}

fn bc1_residual(t: &Tables, s: &[u8]) -> Plain {
    let mut v = Plain::default();
    for (k, bits) in [5, 6, 5, 5, 6, 5].into_iter().enumerate() {
        v.ep[k] = zz(s[2 + k], bits);
    }
    quads(&t.rank1, &s[8..12], &mut v.ix);
    v
}

fn bc3_residual(t: &Tables, s: &[u8]) -> Plain {
    // Colour lanes carry each channel's two endpoints together.
    let mut v = Plain {
        ep: [
            zz(s[14], 5),
            zz(s[16], 6),
            zz(s[18], 5),
            zz(s[15], 5),
            zz(s[17], 6),
            zz(s[19], 5),
            zz(s[4], 8),
            zz(s[5], 8),
        ],
        ..Default::default()
    };
    pairs(&t.rank3a, &s[6..14], &mut v.ix[..16]);
    quads(&t.rank3c, &s[20..24], &mut v.ix[16..]);
    v
}

fn bc4_residual(t: &Tables, s: &[u8]) -> Plain {
    let mut v = Plain::default();
    v.ep[..2].copy_from_slice(&[zz(s[2], 8), zz(s[3], 8)]);
    pairs(&t.rank4, &s[4..12], &mut v.ix[..16]);
    v
}

fn bc5_residual(t: &Tables, s: &[u8]) -> Plain {
    let mut v = Plain::default();
    for k in 0..4 {
        v.ep[k] = zz(s[4 + k], 8);
    }
    pairs(&t.rank5, &s[8..24], &mut v.ix);
    v
}

/// Indices along the endpoint line -> BC1 and BC4 codes.
const BC1_CODE: [u32; 4] = [0, 2, 3, 1];
const BC4_CODE: [u64; 8] = [0, 2, 3, 4, 5, 6, 7, 1];

fn bc1_color(ep: &[u8], ix: &[u8], out: &mut [u8]) {
    let c0 = u16::from(ep[0]) << 11 | u16::from(ep[1]) << 5 | u16::from(ep[2]);
    let c1 = u16::from(ep[3]) << 11 | u16::from(ep[4]) << 5 | u16::from(ep[5]);
    let bits = (0..16).fold(0, |acc, p| {
        acc | BC1_CODE[usize::from(ix[p] & 3)] << (2 * p)
    });
    out[..2].copy_from_slice(&c0.to_le_bytes());
    out[2..4].copy_from_slice(&c1.to_le_bytes());
    out[4..8].copy_from_slice(&bits.to_le_bytes());
}

/// BC4 half: endpoints are kept 128 below their stored value.
fn bc4_alpha(e0: u8, e1: u8, ix: &[u8], out: &mut [u8]) {
    let bits = (0..16).fold(0u64, |acc, p| {
        acc | BC4_CODE[usize::from(ix[p] & 7)] << (16 + 3 * p)
    });
    let v = u64::from(e0 ^ 0x80) | u64::from(e1 ^ 0x80) << 8 | bits;
    out[..8].copy_from_slice(&v.to_le_bytes());
}

fn bc1_pack(v: &Plain, out: &mut [u8]) {
    bc1_color(&v.ep, &v.ix, out);
}

fn bc3_pack(v: &Plain, out: &mut [u8]) {
    bc4_alpha(v.ep[6], v.ep[7], &v.ix[..16], &mut out[..8]);
    bc1_color(&v.ep, &v.ix[16..], &mut out[8..]);
}

fn bc4_pack(v: &Plain, out: &mut [u8]) {
    bc4_alpha(v.ep[0], v.ep[1], &v.ix, out);
}

fn bc5_pack(v: &Plain, out: &mut [u8]) {
    bc4_alpha(v.ep[0], v.ep[1], &v.ix[..16], &mut out[..8]);
    bc4_alpha(v.ep[2], v.ep[3], &v.ix[16..], &mut out[8..]);
}

/// A byte's even and odd bits as two zigzag-coded 4-bit residuals.
#[inline]
fn nibbles(b: u8, odd_first: bool) -> [i16; 2] {
    const LUT: [[i16; 2]; 256] = {
        let mut table = [[0i16; 2]; 256];
        let mut i = 0usize;
        while i < 256 {
            let mut even = 0u8;
            let mut odd = 0u8;
            let mut k = 0usize;
            while k < 4 {
                even |= (((i >> (2 * k)) & 1) as u8) << k;
                odd |= (((i >> (2 * k + 1)) & 1) as u8) << k;
                k += 1;
            }
            let ze = ((even >> 1) as i16) ^ -((even & 1) as i16);
            let zo = ((odd >> 1) as i16) ^ -((odd & 1) as i16);
            table[i] = [ze, zo];
            i += 1;
        }
        table
    };
    let [even, odd] = LUT[usize::from(b)];
    if odd_first { [odd, even] } else { [even, odd] }
}

/// Index residual plus reference, both left-aligned to 16 bits at their own
/// widths, back to `bits` bits (signed).
fn add_index(cur: i16, bits: u8, refv: i16, ref_bits: u8) -> i16 {
    let up = |v: i16, b: u8| {
        if b == 0 || b > 16 {
            0
        } else {
            (v as u16) << (16 - b)
        }
    };
    let sum = up(cur, bits).wrapping_add(up(refv, ref_bits)) as i16;
    if bits == 0 { 0 } else { sum >> (16 - bits) }
}

/// Little-endian bit writer for one 128-bit block.
#[derive(Default)]
struct Bits {
    v: u128,
    at: u32,
}

impl Bits {
    fn put(&mut self, value: u64, n: u32) {
        if n > 0 && self.at < 128 {
            self.v |= (u128::from(value) & ((1u128 << n) - 1)) << self.at;
        }
        self.at += n;
    }

    /// A set of 16 indices fits in one word: at most four bits each,
    /// with the high bit omitted at each partition's anchor.
    fn indices(&mut self, values: &[i16; 16], bits: u8, anchors: u16, bias: u16) {
        debug_assert!((2..=4).contains(&bits));
        let mut word = 0u64;
        let mut at = 0;
        for (p, &value) in values.iter().enumerate() {
            let n = u32::from(bits) - u32::from((anchors >> p) & 1);
            let field = (value as u16).wrapping_add(bias) & ((1 << n) - 1);
            word |= u64::from(field) << at;
            at += n;
        }
        self.put(word, at);
    }
}

// BC7.

/// Public BC7 anchor indices: second subset of two; second and third of three.
const ANCHOR2: [u8; 64] = [
    15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 2, 8, 2, 2, 8, 8, 15, 2, 8,
    2, 2, 8, 8, 2, 2, 15, 15, 6, 8, 2, 8, 15, 15, 2, 8, 2, 2, 2, 15, 15, 6, 6, 2, 6, 8, 15, 15, 2,
    2, 15, 15, 15, 15, 15, 2, 2, 15,
];
const ANCHOR3A: [u8; 64] = [
    3, 3, 15, 15, 8, 3, 15, 15, 8, 8, 6, 6, 6, 5, 3, 3, 3, 3, 8, 15, 3, 3, 6, 10, 5, 8, 8, 6, 8, 5,
    15, 15, 8, 15, 3, 5, 6, 10, 8, 15, 15, 3, 15, 5, 15, 15, 15, 15, 3, 15, 5, 5, 5, 8, 5, 10, 5,
    10, 8, 13, 15, 12, 3, 3,
];
const ANCHOR3B: [u8; 64] = [
    15, 8, 8, 3, 15, 15, 3, 8, 15, 15, 15, 15, 15, 15, 15, 8, 15, 8, 15, 3, 15, 8, 15, 8, 3, 15, 6,
    10, 15, 15, 10, 8, 15, 3, 15, 10, 10, 8, 9, 10, 6, 15, 8, 15, 3, 6, 6, 8, 15, 3, 15, 15, 15,
    15, 15, 15, 15, 15, 15, 15, 3, 15, 15, 8,
];

/// Endpoint bits of R G B A per mode (public), before p-bits and rotation.
const BC7_BITS: [[u8; 4]; 8] = [
    [4, 4, 4, 0],
    [6, 6, 6, 0],
    [5, 5, 5, 0],
    [7, 7, 7, 0],
    [5, 5, 5, 6],
    [7, 7, 7, 8],
    [7, 7, 7, 7],
    [5, 5, 5, 5],
];
/// Index bits of the primary and secondary sets per mode.
const BC7_INDEX: [[u8; 2]; 8] = [
    [3, 0],
    [3, 0],
    [2, 0],
    [2, 0],
    [3, 2],
    [2, 2],
    [4, 0],
    [2, 0],
];

fn pbits(mode: u16) -> bool {
    matches!(mode, 0 | 1 | 3 | 6 | 7)
}

/// Channel precisions: the p-bit is red's lowest bit; rotation swaps alpha
/// with the rotated channel.
fn bc7_precision(ctrl: u16) -> [u8; 4] {
    let (mode, rot) = (ctrl & 7, usize::from(ctrl >> 3 & 3));
    let mut p = BC7_BITS[usize::from(mode)];
    if rot != 0 {
        p.swap(3, rot - 1);
    } else if pbits(mode) {
        p[0] += 1;
    }
    p
}

fn bc7<'a>(
    blocks: impl Iterator<Item = Block<'a>>,
    history: &mut [(Bc7Ep, Bc7Ix); HISTORY],
    t: &Tables,
) -> Result<(), Error> {
    let zero = (Bc7Ep::default(), Bc7Ix::default());
    for (i, (s, block)) in blocks {
        let (ep_ref, ix_ref) = references(s, true);
        let ctrl = t.ctrl7[usize::from(s[31] & 15) << 5 | usize::from(s[30] & 31)];
        if ctrl == 0 {
            return Err(Error("unused BC7 control code"));
        }
        let mode = usize::from(ctrl & 7);
        let subsets = usize::from((ctrl & 0xff) >> 6);
        let prec = bc7_precision(ctrl);
        let three = subsets == 3;
        let or0 = |v: u8| if three { 0 } else { v };
        let if3 = |v: u8| if three { v } else { 0 };
        let stored = [
            [s[4], s[5], s[6], s[7], s[8], s[9], or0(s[10]), or0(s[11])],
            [
                s[12],
                s[13],
                s[14],
                s[15],
                s[16],
                s[17],
                or0(s[18]),
                or0(s[19]),
            ],
            [
                s[20],
                s[21],
                if3(s[10]),
                if3(s[11]),
                if3(s[18]),
                if3(s[19]),
                0,
                0,
            ],
        ];
        let r = &pick(i, ep_ref, history, &t.bc7, &zero).0;
        let mut ep = Bc7Ep {
            ctrl,
            ..Default::default()
        };
        // Rows the reference lacks build on its first row.
        let common = subsets.min(usize::from((r.ctrl & 0xff) >> 6));
        let columns = if prec[3] > 0 { 8 } else { 6 };
        for c in 0..columns {
            let p = prec[c / 2];
            if p == 0 {
                continue;
            }
            let mask = 0xffffu16 << (16 - p);
            for (row, st) in stored.iter().enumerate().take(subsets) {
                let v = st[c];
                let residual =
                    (u16::from(v >> 1) ^ (v & 1).wrapping_neg() as i8 as u16) << (16 - p);
                let base = r.rows[if row < common { row } else { 0 }][c] & mask;
                ep.rows[row][c] = base.wrapping_add(residual);
            }
        }
        let bits = BC7_INDEX[mode];
        let rx = &pick(i, ix_ref, history, &t.bc7, &zero).1;
        let mut ix = Bc7Ix {
            bits,
            ..Default::default()
        };
        for (set, offsets) in [[22, 24, 26, 28], [12, 14, 16, 20]].into_iter().enumerate() {
            if bits[set] == 0 {
                continue;
            }
            for (k, o) in offsets.into_iter().enumerate() {
                for (b, &byte) in s[o..o + 2].iter().enumerate() {
                    let pair = nibbles(byte, k < 3);
                    for (h, &v) in pair.iter().enumerate() {
                        let p = 4 * k + 2 * b + h;
                        ix.ix[set][p] = add_index(v, bits[set], rx.ix[set][p], rx.bits[set]);
                    }
                }
            }
        }
        history[i % HISTORY] = (ep, ix);
        bc7_pack(&ep, &ix, prec, block);
    }
    Ok(())
}

fn bc7_pack(ep: &Bc7Ep, ix: &Bc7Ix, prec: [u8; 4], out: &mut [u8]) {
    let ctrl = ep.ctrl;
    let mode = ctrl & 7;
    let subsets = usize::from((ctrl & 0xff) >> 6);
    let part = usize::from(ctrl >> 8 & 63);
    let rot = usize::from(ctrl >> 3 & 3);
    let mut w = Bits::default();
    w.put(1 << mode, u32::from(mode) + 1);
    match mode {
        0 => w.put(part as u64, 4),
        1 | 2 | 3 | 7 => w.put(part as u64, 6),
        4 => {
            w.put(rot as u64, 2);
            w.put(u64::from(ctrl >> 5 & 1), 1);
        }
        5 => w.put(rot as u64, 2),
        _ => {}
    }
    let ends = 2 * subsets;
    let field = |row: usize, col: usize, p: u8| u64::from(ep.rows[row][col] >> (16 - p));
    let mut order = [0, 1, 2, 3];
    if rot != 0 {
        order.swap(3, rot - 1);
    }
    for ch in order {
        let p = prec[ch];
        if p == 0 {
            continue;
        }
        let drop = u32::from(ch == 0 && pbits(mode));
        for e in 0..ends {
            w.put(field(e / 2, 2 * ch + e % 2, p) >> drop, u32::from(p) - drop);
        }
    }
    match mode {
        1 => (0..subsets).for_each(|row| w.put(field(row, 0, prec[0]) & 1, 1)),
        m if pbits(m) => (0..ends).for_each(|e| w.put(field(e / 2, e % 2, prec[0]) & 1, 1)),
        _ => {}
    }
    let anchors = match subsets {
        2 => 1 | (1 << ANCHOR2[part]),
        3 => 1 | (1 << ANCHOR3A[part]) | (1 << ANCHOR3B[part]),
        _ => 1,
    };
    let mut indices = |set: usize| w.indices(&ix.ix[set], ix.bits[set], anchors, 0);
    match mode {
        4 => {
            indices(1);
            indices(0);
        }
        5 => {
            indices(0);
            indices(1);
        }
        _ => indices(0),
    }
    out.copy_from_slice(&w.v.to_le_bytes());
}

// BC6H.

/// Bits of endpoint 0, then of the other endpoints' R, G, B, per mode 1-14.
const BC6_BITS: [[u8; 4]; 15] = [
    [0; 4],
    [10, 5, 5, 5],
    [7, 6, 6, 6],
    [11, 5, 4, 4],
    [11, 4, 5, 4],
    [11, 4, 4, 5],
    [9, 5, 5, 5],
    [8, 6, 5, 5],
    [8, 5, 6, 5],
    [8, 5, 5, 6],
    [6, 6, 6, 6],
    [10, 10, 10, 10],
    [11, 9, 9, 9],
    [12, 8, 8, 8],
    [16, 4, 4, 4],
];
/// Mode code and its width, modes 1-14.
const BC6_CODE: [(u64, u32); 15] = [
    (0, 0),
    (0, 2),
    (1, 2),
    (2, 5),
    (6, 5),
    (10, 5),
    (14, 5),
    (18, 5),
    (22, 5),
    (26, 5),
    (30, 5),
    (3, 5),
    (7, 5),
    (11, 5),
    (15, 5),
];

/// A run of the public BC6H layout: `len` bits of channel `ch` (0-2; 3 is
/// the partition) of endpoint `ep`, from bit `first` up.
#[derive(Clone, Copy)]
struct Run {
    ch: u8,
    ep: u8,
    first: u8,
    len: u8,
}

const fn r(ch: u8, ep: u8, first: u8, len: u8) -> Run {
    Run { ch, ep, first, len }
}

const R: u8 = 0;
const G: u8 = 1;
const B: u8 = 2;
const D: Run = r(3, 0, 0, 5);

/// The header after the mode bits, per mode 1-14. Modes 13 and 14 write the
/// high base bits in ascending order (what the console's packer does).
#[rustfmt::skip]
const BC6_LAYOUT: [&[Run]; 15] = [
    &[],
    &[
        r(G, 2, 4, 1), r(B, 2, 4, 1), r(B, 3, 4, 1), r(R, 0, 0, 10), r(G, 0, 0, 10), r(B, 0, 0, 10),
        r(R, 1, 0, 5), r(G, 3, 4, 1), r(G, 2, 0, 4), r(G, 1, 0, 5), r(B, 3, 0, 1), r(G, 3, 0, 4),
        r(B, 1, 0, 5), r(B, 3, 1, 1), r(B, 2, 0, 4), r(R, 2, 0, 5), r(B, 3, 2, 1), r(R, 3, 0, 5),
        r(B, 3, 3, 1), D,
    ],
    &[
        r(G, 2, 5, 1), r(G, 3, 4, 1), r(G, 3, 5, 1), r(R, 0, 0, 7), r(B, 3, 0, 1), r(B, 3, 1, 1),
        r(B, 2, 4, 1), r(G, 0, 0, 7), r(B, 2, 5, 1), r(B, 3, 2, 1), r(G, 2, 4, 1), r(B, 0, 0, 7),
        r(B, 3, 3, 1), r(B, 3, 5, 1), r(B, 3, 4, 1), r(R, 1, 0, 6), r(G, 2, 0, 4), r(G, 1, 0, 6),
        r(G, 3, 0, 4), r(B, 1, 0, 6), r(B, 2, 0, 4), r(R, 2, 0, 6), r(R, 3, 0, 6), D,
    ],
    &[
        r(R, 0, 0, 10), r(G, 0, 0, 10), r(B, 0, 0, 10), r(R, 1, 0, 5), r(R, 0, 10, 1), r(G, 2, 0, 4),
        r(G, 1, 0, 4), r(G, 0, 10, 1), r(B, 3, 0, 1), r(G, 3, 0, 4), r(B, 1, 0, 4), r(B, 0, 10, 1),
        r(B, 3, 1, 1), r(B, 2, 0, 4), r(R, 2, 0, 5), r(B, 3, 2, 1), r(R, 3, 0, 5), r(B, 3, 3, 1), D,
    ],
    &[
        r(R, 0, 0, 10), r(G, 0, 0, 10), r(B, 0, 0, 10), r(R, 1, 0, 4), r(R, 0, 10, 1), r(G, 3, 4, 1),
        r(G, 2, 0, 4), r(G, 1, 0, 5), r(G, 0, 10, 1), r(G, 3, 0, 4), r(B, 1, 0, 4), r(B, 0, 10, 1),
        r(B, 3, 1, 1), r(B, 2, 0, 4), r(R, 2, 0, 4), r(B, 3, 0, 1), r(B, 3, 2, 1), r(R, 3, 0, 4),
        r(G, 2, 4, 1), r(B, 3, 3, 1), D,
    ],
    &[
        r(R, 0, 0, 10), r(G, 0, 0, 10), r(B, 0, 0, 10), r(R, 1, 0, 4), r(R, 0, 10, 1), r(B, 2, 4, 1),
        r(G, 2, 0, 4), r(G, 1, 0, 4), r(G, 0, 10, 1), r(B, 3, 0, 1), r(G, 3, 0, 4), r(B, 1, 0, 5),
        r(B, 0, 10, 1), r(B, 2, 0, 4), r(R, 2, 0, 4), r(B, 3, 1, 1), r(B, 3, 2, 1), r(R, 3, 0, 4),
        r(B, 3, 4, 1), r(B, 3, 3, 1), D,
    ],
    &[
        r(R, 0, 0, 9), r(B, 2, 4, 1), r(G, 0, 0, 9), r(G, 2, 4, 1), r(B, 0, 0, 9), r(B, 3, 4, 1),
        r(R, 1, 0, 5), r(G, 3, 4, 1), r(G, 2, 0, 4), r(G, 1, 0, 5), r(B, 3, 0, 1), r(G, 3, 0, 4),
        r(B, 1, 0, 5), r(B, 3, 1, 1), r(B, 2, 0, 4), r(R, 2, 0, 5), r(B, 3, 2, 1), r(R, 3, 0, 5),
        r(B, 3, 3, 1), D,
    ],
    &[
        r(R, 0, 0, 8), r(G, 3, 4, 1), r(B, 2, 4, 1), r(G, 0, 0, 8), r(B, 3, 2, 1), r(G, 2, 4, 1),
        r(B, 0, 0, 8), r(B, 3, 3, 1), r(B, 3, 4, 1), r(R, 1, 0, 6), r(G, 2, 0, 4), r(G, 1, 0, 5),
        r(B, 3, 0, 1), r(G, 3, 0, 4), r(B, 1, 0, 5), r(B, 3, 1, 1), r(B, 2, 0, 4), r(R, 2, 0, 6),
        r(R, 3, 0, 6), D,
    ],
    &[
        r(R, 0, 0, 8), r(B, 3, 0, 1), r(B, 2, 4, 1), r(G, 0, 0, 8), r(G, 2, 5, 1), r(G, 2, 4, 1),
        r(B, 0, 0, 8), r(G, 3, 5, 1), r(B, 3, 4, 1), r(R, 1, 0, 5), r(G, 3, 4, 1), r(G, 2, 0, 4),
        r(G, 1, 0, 6), r(G, 3, 0, 4), r(B, 1, 0, 5), r(B, 3, 1, 1), r(B, 2, 0, 4), r(R, 2, 0, 5),
        r(B, 3, 2, 1), r(R, 3, 0, 5), r(B, 3, 3, 1), D,
    ],
    &[
        r(R, 0, 0, 8), r(B, 3, 1, 1), r(B, 2, 4, 1), r(G, 0, 0, 8), r(B, 2, 5, 1), r(G, 2, 4, 1),
        r(B, 0, 0, 8), r(B, 3, 5, 1), r(B, 3, 4, 1), r(R, 1, 0, 5), r(G, 3, 4, 1), r(G, 2, 0, 4),
        r(G, 1, 0, 5), r(B, 3, 0, 1), r(G, 3, 0, 4), r(B, 1, 0, 6), r(B, 2, 0, 4), r(R, 2, 0, 5),
        r(B, 3, 2, 1), r(R, 3, 0, 5), r(B, 3, 3, 1), D,
    ],
    &[
        r(R, 0, 0, 6), r(G, 3, 4, 1), r(B, 3, 0, 1), r(B, 3, 1, 1), r(B, 2, 4, 1), r(G, 0, 0, 6),
        r(G, 2, 5, 1), r(B, 2, 5, 1), r(B, 3, 2, 1), r(G, 2, 4, 1), r(B, 0, 0, 6), r(G, 3, 5, 1),
        r(B, 3, 3, 1), r(B, 3, 5, 1), r(B, 3, 4, 1), r(R, 1, 0, 6), r(G, 2, 0, 4), r(G, 1, 0, 6),
        r(G, 3, 0, 4), r(B, 1, 0, 6), r(B, 2, 0, 4), r(R, 2, 0, 6), r(R, 3, 0, 6), D,
    ],
    &[r(R, 0, 0, 10), r(G, 0, 0, 10), r(B, 0, 0, 10), r(R, 1, 0, 10), r(G, 1, 0, 10), r(B, 1, 0, 10)],
    &[
        r(R, 0, 0, 10), r(G, 0, 0, 10), r(B, 0, 0, 10), r(R, 1, 0, 9), r(R, 0, 10, 1), r(G, 1, 0, 9),
        r(G, 0, 10, 1), r(B, 1, 0, 9), r(B, 0, 10, 1),
    ],
    &[
        r(R, 0, 0, 10), r(G, 0, 0, 10), r(B, 0, 0, 10), r(R, 1, 0, 8), r(R, 0, 10, 2), r(G, 1, 0, 8),
        r(G, 0, 10, 2), r(B, 1, 0, 8), r(B, 0, 10, 2),
    ],
    &[
        r(R, 0, 0, 10), r(G, 0, 0, 10), r(B, 0, 0, 10), r(R, 1, 0, 4), r(R, 0, 10, 6), r(G, 1, 0, 4),
        r(G, 0, 10, 6), r(B, 1, 0, 4), r(B, 0, 10, 6),
    ],
];

fn bc6_index_bits(mode: u8) -> u8 {
    match mode {
        1..=10 => 3,
        11..=14 => 4,
        _ => 0,
    }
}

fn bc6<'a>(
    blocks: impl Iterator<Item = Block<'a>>,
    history: &mut [(Bc6Ep, Bc6Ix); HISTORY],
    dictionary: &[(Bc6Ep, Bc6Ix)],
) -> Result<(), Error> {
    let zero = (
        Bc6Ep::default(),
        Bc6Ix {
            mode: 11,
            ..Default::default()
        },
    );
    let z = |v: u16| (v >> 1) ^ (v & 1).wrapping_neg();
    for (i, (s, block)) in blocks {
        let (ep_ref, ix_ref) = references(s, true);
        let mode = s[30].wrapping_add(1);
        if !(1..=14).contains(&mode) {
            return Err(Error("BC6H mode out of range"));
        }
        let two = mode < 11;
        let shift = BC6_BITS[usize::from(mode)].map(|b| 16 - u32::from(b));
        let e0 = [wide(s[4], s[5]), wide(s[6], s[7]), wide(s[8], s[9])].map(z);
        let e1 = [wide(s[10], s[11]), wide(s[12], s[13]), wide(s[14], s[15])].map(z);
        let (e2, e3) = if two {
            (
                [s[16], s[18], s[20]].map(|v| z(v.into())),
                [s[17], s[19], s[21]].map(|v| z(v.into())),
            )
        } else {
            (e0, e1)
        };
        let r = &pick(i, ep_ref, history, dictionary, &zero).0;
        let mut ep = Bc6Ep::default();
        // Endpoint 0 at the base precision, the others per channel; the
        // reference is cut by the mask after the sum.
        let mask = |sh: u32| 0xffffu16 << sh;
        for ((e, &r), res) in ep.e[0].iter_mut().zip(&r.e[0]).zip(e0) {
            *e = r.wrapping_add(res << shift[0]) & mask(shift[0]);
        }
        for (k, res) in [e1, e2, e3]
            .iter()
            .enumerate()
            .take(if two { 3 } else { 1 })
        {
            for c in 0..3 {
                ep.e[k + 1][c] =
                    r.e[k + 1][c].wrapping_add(res[c] << shift[1 + c]) & mask(shift[1 + c]);
            }
        }
        if !two {
            for c in 0..3 {
                ep.e[2][c] = (ep.e[0][c] >> shift[0]) << shift[1];
            }
            ep.e[3] = ep.e[1];
        }
        let rx = &pick(i, ix_ref, history, dictionary, &zero).1;
        let bits = bc6_index_bits(mode);
        let mut ix = Bc6Ix {
            mode,
            ..Default::default()
        };
        for k in 0..8 {
            for (h, v) in nibbles(s[22 + k], k < 6).into_iter().enumerate() {
                let p = 2 * k + h;
                ix.ix[p] = add_index(v, bits, rx.ix[p], bc6_index_bits(rx.mode));
            }
        }
        history[i % HISTORY] = (ep, ix);
        // Fields: the working value has its top bit flipped.
        let field = |k: usize, c: usize| {
            let sh = if k == 0 { shift[0] } else { shift[1 + c] };
            u64::from((ep.e[k][c] ^ 0x8000) >> sh)
        };
        let mut w = Bits::default();
        let (code, n) = BC6_CODE[usize::from(mode)];
        w.put(code, n);
        let part = s[31] & 31;
        for run in BC6_LAYOUT[usize::from(mode)] {
            if run.ch == 3 {
                w.put(part.into(), 5);
            } else {
                w.put(
                    field(run.ep.into(), run.ch.into()) >> run.first,
                    run.len.into(),
                );
            }
        }
        let anchor = if two { ANCHOR2[usize::from(part)] } else { 0 };
        w.indices(&ix.ix, bits, 1 | (1 << anchor), 1 << (bits - 1));
        block.copy_from_slice(&w.v.to_le_bytes());
    }
    Ok(())
}

#[cfg(test)]
mod tests;
