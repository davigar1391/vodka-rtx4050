use std::collections::VecDeque;

use super::*;

// Synthetic streams and GDK BCPackDecompress results from @wish131400
// (larpcity/larp#1855), via @SergeAx in skuza-oss/vodka#470, GPL-3.0-or-later.
// https://github.com/SergeAx/vodka/blob/f099b08011fc508d6c58969e36fb8616b28046ce/crates/larp-formats/src/bcpack.rs#L50-L62
fn check_gdk_block(bc: u8, packed: &[u8; 72], expected: [u8; 8]) {
    let t = Tables::parse_with(BUILTIN, false).unwrap();
    let mut scalar = [0x11; 8];
    let mut dispatched = [0xee; 8];
    let scalar = decode_impl(bc, packed, &mut scalar, &t, false).map(|()| scalar);
    let dispatched = decode(bc, packed, &mut dispatched, &t).map(|()| dispatched);
    assert_eq!((scalar, dispatched), (Ok(expected), Ok(expected)), "BC{bc}");
    for simd in [false, true] {
        for cut in 0..packed.len() {
            let mut dst = [0x71; 8];
            assert!(decode_impl(bc, &packed[..cut], &mut dst, &t, simd).is_err());
            assert_eq!(dst, [0x71; 8]);
        }
        let mut padded = packed.to_vec();
        padded.extend([0xff; 12]);
        let mut dst = [0x71; 8];
        decode_impl(bc, &padded, &mut dst, &t, simd).unwrap();
        assert_eq!(dst, expected);
    }
}

#[test]
fn final_symbols_drain_declared_payload_before_retiring() {
    let t = Tables::parse_with(BUILTIN, false).unwrap();
    // The first eight lanes reach state 256 at their last symbol. Each
    // additional declared zero shifts that state by eight. Unlike synthetic
    // interleaving, this fixture does not ask the decoder which byte is next.
    let stream = |declared: u8, zeros: usize| {
        let mut src = Vec::new();
        for b in [0x1f, 3 + declared, 1, 0, 0xff, 0xfe] {
            src.extend([b; 8]);
        }
        src.resize(src.len() + 8 * zeros, 0);
        for b in [0x1f, 3, 1, 0, 0xff, 0xfe] {
            src.extend([b; 4]);
        }
        src
    };
    for simd in [false, true] {
        for zeros in 0..=2 {
            let src = stream(zeros, usize::from(zeros));
            let mut dst = [0x71; 8];
            decode_impl(1, &src, &mut dst, &t, simd).unwrap();
            assert_eq!(dst, [0x99, 0xce, 0x95, 0xad, 0x89, 0x11, 0xd9, 0x3f]);
        }
        let mut illegal = stream(1, 1);
        illegal[48] = 1; // 65,537 instead of 65,536.
        for src in [stream(2, 1), stream(3, 3), illegal] {
            let mut dst = [0x71; 8];
            assert!(decode_impl(1, &src, &mut dst, &t, simd).is_err());
            assert_eq!(dst, [0x71; 8]);
        }
    }
}

#[test]
fn split_refills_allow_the_other_lanes_to_read_their_headers() {
    let t = Tables::parse_with(BUILTIN, false).unwrap();
    let payload = [1, 0, 0xff, 0xfe];
    // Fixed byte order checked against the clocked fast-bcpack 0.2.0
    // reference. The four later lanes receive their headers while the
    // first eight drain a short refill, before the next length byte.
    for cut in 1..=3 {
        let mut src = Vec::new();
        let mut emit = |bytes: &[u8], lanes| {
            for &byte in bytes {
                src.extend(std::iter::repeat_n(byte, lanes));
            }
        };
        emit(&[0x0f, cut - 1], 8);
        emit(&payload[..usize::from(cut)], 8);
        emit(&[0x1f], 4);
        emit(&[0x1f, 3 - cut], 8);
        emit(&payload[usize::from(cut)..], 8);
        emit(&[3, 1, 0, 0xff, 0xfe], 4);
        for simd in [false, true] {
            let mut dst = [0x71; 8];
            decode_impl(1, &src, &mut dst, &t, simd).unwrap();
            assert_eq!(dst, [0x99, 0xce, 0x95, 0xad, 0x89, 0x11, 0xd9, 0x3f]);
        }
    }
}

#[test]
fn sixteen_lanes_drain_after_a_pending_second_symbol() {
    let t = Tables::parse_with(BUILTIN, false).unwrap();
    let (_, widths, per) = bc_params(7);
    // Exercise the lane scheduler independently of BC7 control decoding.
    // The first group has its second symbol pending while the other group
    // still needs its first. Both have two declared zero bytes to drain.
    let mut src = Vec::new();
    for b in [
        0x1f, 3, 1, 0, 0xff, 0xfe, 0x1f, 0x1f, 5, 1, 0, 0xff, 0xfe, 3, 1, 0, 0xff, 0xfe, 0, 0,
        0x1f, 5, 1, 0, 0xff, 0xfe, 0, 0,
    ] {
        src.extend([b; 8]);
    }
    let expected: Vec<_> = widths
        .iter()
        .flat_map(|&w| [((2u16 << w) - 2) as u8; 2])
        .collect();
    let check = |data: &[u8], valid| {
        let mut bytes = data.iter().copied();
        let mut scalar = vec![0; expected.len()];
        let mut dispatched = scalar.clone();
        assert_eq!(
            lanes(&t, widths, per, 1, |_| bytes.next(), &mut scalar, &mut |_| {}).is_ok(),
            valid
        );
        assert_eq!(
            lanes_decode(&t, widths, per, 1, data, &mut dispatched, &mut |_| {}).is_ok(),
            valid
        );
        if valid {
            assert_eq!(scalar, expected);
            assert_eq!(dispatched, expected);
        }
    };
    check(&src, true);
    check(&src[..src.len() - 1], false);
    for i in (144..160).chain(208..224) {
        src[i] = 1;
        check(&src, false);
        src[i] = 0;
    }
}

#[test]
fn short_reset_refill_drains_before_the_next_block() {
    let t = Tables::parse_with(BUILTIN, false).unwrap();
    // Keep one of the two legal trailing zeroes in the first eight
    // fragments. Their reset must not steal the remaining four headers.
    let mut src = Vec::new();
    for b in [0x1f, 4, 1, 0, 0xff, 0xfe, 0] {
        src.extend([b; 8]);
    }
    src.extend([0x1f; 4]);
    for b in [0x1f, 3, 1, 0, 0xff, 0xfe] {
        src.extend([b; 8]);
    }
    for b in [3, 1, 0, 0xff, 0xfe, 0x1f, 3, 1, 0, 0xff, 0xfe] {
        src.extend([b; 4]);
    }
    for simd in [false, true] {
        let mut dst = [0x71; 16];
        decode_impl(1, &src, &mut dst, &t, simd).unwrap();
        assert_eq!(
            dst,
            [
                0x99, 0xce, 0x95, 0xad, 0x89, 0x11, 0xd9, 0x3f, 0x9b, 0xf7, 0x77, 0xd6, 0x8d, 0x51,
                0x89, 0x7f,
            ]
        );
    }
}

#[test]
fn bc1_matches_gdk_single_block() {
    let packed = [
        0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03,
        0x03, 0x01, 0x01, 0x20, 0x40, 0x20, 0x20, 0x40, 0x20, 0x01, 0x01, 0x04, 0x10, 0x04, 0x04,
        0x10, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02, 0x02, 0x05, 0x11, 0x05,
        0x05, 0x11, 0x05, 0x10, 0x10, 0x10, 0x10, 0x03, 0x03, 0x03, 0x03, 0x01, 0x01, 0x01, 0x01,
        0x01, 0x01, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x02, 0x02, 0x02, 0x02,
    ];
    check_gdk_block(1, &packed, [0, 0, 0, 0, 0xaa, 0xaa, 0xaa, 0xaa]);
}

#[test]
fn bc4_matches_gdk_single_block() {
    let packed = [
        0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03, 0x03,
        0x03, 0x01, 0x01, 0x01, 0x01, 0x40, 0x40, 0x40, 0x40, 0x01, 0x01, 0x01, 0x01, 0x10, 0x10,
        0x10, 0x10, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02, 0x02, 0x02, 0x02, 0x11,
        0x11, 0x11, 0x11, 0x10, 0x10, 0x10, 0x10, 0x03, 0x03, 0x03, 0x03, 0x40, 0x40, 0x40, 0x40,
        0x10, 0x10, 0x10, 0x10, 0x00, 0x00, 0x00, 0x00, 0x11, 0x11, 0x11, 0x11,
    ];
    check_gdk_block(4, &packed, [0x80, 0x80, 0x49, 0x92, 0x24, 0x49, 0x92, 0x24]);
}

/// The BC7 dictionary as the console's decoder reads it: the word after
/// the widths is pixel 0's index (the widths again in all entries but the
/// first), so set 1 holds only the spilled 32nd word. The old reading
/// (`LARP_BCPACK_OLD_BC7=1`) is the same words one pixel earlier.
#[test]
fn bc7_dictionary_indices_line_up() {
    let (new, old) = (
        Tables::parse_with(BUILTIN, false).unwrap(),
        Tables::parse_with(BUILTIN, true).unwrap(),
    );
    for (k, ((_, ix), (_, was))) in new.bc7.iter().zip(&old.bc7).enumerate() {
        assert!(
            ix.bits[1] != 0 || ix.ix[1][1..] == [0; 15],
            "entry {k}: {:?}",
            ix.ix
        );
        if k > 0 {
            let widths = i16::from(ix.bits[0]) | i16::from(ix.bits[1]) << 8;
            assert_eq!(ix.ix[0][0], widths, "entry {k}");
        }
        assert_eq!(
            ix.ix.as_flattened()[1..],
            was.ix.as_flattened()[..31],
            "entry {k}"
        );
    }
}

#[test]
fn streaming_keeps_history_across_full_and_partial_chunks() {
    let t = Tables::builtin().unwrap();
    let blocks = 2 * CHUNK_BLOCKS + 1;
    for bc in [1, 3, 4, 5, 6, 7] {
        let (block, _, _) = bc_params(bc);
        let (src, _) = build_stream(&t, bc, blocks, 0x4411 + u64::from(bc), 37, false);
        let mut whole = vec![0; blocks * block];
        let mut records = vec![[0; MAX_STRIDE]; blocks];
        decode_buffered(bc, &src, &mut whole, &t, false, &mut records).unwrap();
        for capacity in [1, 7, CHUNK_BLOCKS - 1, CHUNK_BLOCKS, CHUNK_BLOCKS + 1] {
            for simd in [false, true] {
                let mut out = vec![0x55; whole.len()];
                decode_buffered(bc, &src, &mut out, &t, simd, &mut records[..capacity]).unwrap();
                assert_eq!(out, whole, "BC{bc} chunk={capacity} simd={simd}");
            }
        }
    }
}

#[test]
fn a_late_lane_error_still_precedes_an_invalid_early_block() {
    let mut t = Tables::builtin().unwrap();
    let blocks = 2 * CHUNK_BLOCKS + 1;
    let (src, _) = build_stream(&t, 7, blocks, 0x5EED, 29, false);
    let short = &src[..src.len() * 3 / 4];
    let mut out = vec![0; blocks * 16];
    // A prefix need not end in a legal terminal lane state. Decode with
    // the actual block count and verify that the first chunk was emitted.
    let mut reference = vec![0; out.len()];
    decode(7, &src, &mut reference, &t).unwrap();
    let first = CHUNK_BLOCKS * 16;
    for simd in [false, true] {
        out.fill(!reference[0]);
        assert!(decode_impl(7, short, &mut out, &t, simd).is_err());
        assert_eq!(out[..first], reference[..first]);
    }
    t.ctrl7.fill(0);
    for simd in [false, true] {
        assert_eq!(
            decode_impl(7, &src, &mut out, &t, simd),
            Err(Error("unused BC7 control code"))
        );
        assert_eq!(
            decode_impl(7, short, &mut out, &t, simd),
            Err(Error("the stream ends early or is corrupt"))
        );
    }
}

struct Rng(u64);
impl Rng {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn u32(&mut self) -> u32 {
        self.next_u64() as u32
    }
    fn range(&mut self, n: usize) -> usize {
        (self.next_u64() as usize) % n
    }
    /// Geometric-ish small symbol biased toward 0..16, like real residuals.
    fn small_sym(&mut self, max_exclusive: usize) -> u8 {
        let r = self.u32();
        let v = if r & 3 != 0 {
            (r >> 2) as usize % max_exclusive.min(4)
        } else if r & 0x3c != 0 {
            (r >> 6) as usize % max_exclusive.min(16)
        } else {
            (r >> 10) as usize % max_exclusive
        };
        v as u8
    }
}

fn bc_params(bc: u8) -> (usize, &'static [u8], usize) {
    match bc {
        1 => (8, &[7, 7, 4, 5, 4, 4, 5, 4, 7, 7, 7, 7], 1),
        3 => (16, &[3, 3, 7, 5, 5, 5, 5, 4, 5, 4, 7, 7], 2),
        4 => (8, &[7, 7, 7, 7, 5, 5, 5, 5, 5, 5, 5, 5], 1),
        5 => (16, &[3, 3, 7, 7, 5, 5, 5, 5, 5, 5, 5, 5], 2),
        6 => (16, &[3, 3, 7, 7, 7, 4, 4, 4, 5, 5, 5, 7, 7, 7, 7, 4], 2),
        7 => (16, &[3, 3, 7, 7, 7, 7, 7, 6, 6, 4, 5, 7, 7, 7, 7, 4], 2),
        _ => unreachable!(),
    }
}

fn sym_freq_slot(t: &Tables, model: usize, sym: u8) -> (u32, u32) {
    if sym == 0 {
        (t.freq[model][0] - 1, 1)
    } else {
        let b = (u32::BITS - u32::from(sym).leading_zeros()) as usize;
        let q_sym = u32::from(sym) - (1u32 << (b - 1));
        let f = t.freq[model][b];
        (f, t.start[model][b] + q_sym * f)
    }
}

/// Encode one fragment for a single lane starting from `x_init == 0`
/// (`reset` controls whether `x` resets at fragment end).
fn encode_fragment(
    t: &Tables,
    width: u8,
    shrink: u8,
    shape: u8,
    reset: bool,
    syms: &[u8],
) -> Vec<u8> {
    let group = usize::from(width - shrink);
    let model = group * 16 + usize::from(shape & 15);
    assert!(!syms.is_empty());
    let (f_last, _) = sym_freq_slot(t, model, *syms.last().unwrap());
    assert!(f_last >= 1);
    // Start with a legal terminal state. Only the last symbol's zero
    // renormalization bytes may be omitted from the payload.
    let mut x = LOW;
    while u64::from(x) >= u64::from(f_last) << 16 {
        x >>= 8;
    }
    let mut rev = Vec::with_capacity(syms.len() + 4);
    for &sym in syms.iter().rev() {
        let (f, slot_base) = sym_freq_slot(t, model, sym);
        assert!(f >= 1);
        let limit = u64::from(f) << 16;
        while u64::from(x) >= limit {
            rev.push((x & 0xff) as u8);
            x >>= 8;
        }
        let q = x / f;
        let r = x % f;
        x = (q << 16) | (slot_base + r);
        debug_assert!(x > LOW);
    }
    while x > 0 {
        rev.push((x & 0xff) as u8);
        x >>= 8;
    }
    rev.reverse();
    assert!(!rev.is_empty() && rev.len() <= 65792);
    let long = rev.len() > 256;
    let hdr = (shrink << 6) | (u8::from(long) << 5) | (u8::from(reset) << 4) | (shape & 15);
    let mut out = Vec::with_capacity(rev.len() + 3);
    out.push(hdr);
    if long {
        let v = rev.len() - 257;
        out.push((v & 0xff) as u8);
        out.push((v >> 8) as u8);
    } else {
        out.push((rev.len() - 1) as u8);
    }
    out.extend_from_slice(&rev);
    out
}

/// Interleave per-lane byte queues using the exact scalar `lanes()` schedule,
/// optionally checking decoded records against `expected`.
fn interleave_lanes(
    t: &Tables,
    widths: &[u8],
    per: usize,
    blocks: usize,
    mut lane_bytes: Vec<VecDeque<u8>>,
    expected: Option<&[u8]>,
) -> Vec<u8> {
    let mut interleaved = Vec::new();
    let mut check = vec![0u8; blocks * widths.len() * per];
    lanes(
        t,
        widths,
        per,
        blocks,
        |j| {
            let b = lane_bytes[j].pop_front()?;
            interleaved.push(b);
            Some(b)
        },
        &mut check,
        &mut |_| {},
    )
    .expect("synthetic stream must schedule cleanly");
    assert!(lane_bytes.iter().all(VecDeque::is_empty));
    if let Some(expected) = expected {
        assert_eq!(check, expected);
    }
    interleaved
}

fn min_group_for_max(max_s: u8) -> u8 {
    if max_s == 0 {
        0
    } else {
        (u8::BITS - max_s.leading_zeros()) as u8 - 1
    }
}

/// Build a valid BCPack stream for `bc` with `blocks` blocks using either a
/// realistic compressible symbol distribution (`realistic == true`) or a
/// higher-entropy random-shape stress distribution (`realistic == false`).
fn build_stream(
    t: &Tables,
    bc: u8,
    blocks: usize,
    seed: u64,
    frag_len: usize,
    realistic: bool,
) -> (Vec<u8>, Vec<u8>) {
    let mut rng = Rng(seed);
    let (_, widths, per) = bc_params(bc);
    let n_lanes = widths.len();
    let stride = n_lanes * per;
    let valid_ctrl7: Vec<u16> = (0..512u16)
        .filter(|&i| t.ctrl7[usize::from(i)] != 0)
        .collect();

    let mut expected_records = vec![0u8; blocks * stride];
    for blk in 0..blocks {
        let rec = &mut expected_records[blk * stride..(blk + 1) * stride];
        for j in 0..n_lanes {
            let max_sym = 1usize << (widths[j] + 1);
            for p in 0..per {
                rec[j * per + p] = if realistic {
                    let r = rng.u32();
                    let v = if (r & 0xff) < 150 {
                        0
                    } else if (r & 0xff) < 220 {
                        1 + ((r >> 8) as usize % max_sym.min(3))
                    } else if (r & 0xff) < 248 {
                        (r >> 8) as usize % max_sym.min(8)
                    } else {
                        (r >> 8) as usize % max_sym.min(32)
                    };
                    v as u8
                } else {
                    rng.small_sym(max_sym)
                };
            }
        }
        if bc == 6 {
            rec[30] = rng.range(if realistic { 4 } else { 14 }) as u8;
        } else if bc == 7 {
            let limit = if realistic {
                valid_ctrl7.len().min(4)
            } else {
                valid_ctrl7.len()
            };
            let idx = valid_ctrl7[rng.range(limit)];
            rec[30] = (idx & 31) as u8;
            rec[31] = ((idx >> 5) & 15) as u8;
        }
    }

    // Encode exactly the symbols the destination requests.
    let total_syms = blocks * per;
    let mut lane_bytes = Vec::with_capacity(n_lanes);
    for j in 0..n_lanes {
        let mut syms = Vec::with_capacity(total_syms);
        for blk in 0..blocks {
            for p in 0..per {
                syms.push(expected_records[blk * stride + j * per + p]);
            }
        }
        let mut stream = Vec::new();
        if realistic {
            let max_s = syms.iter().copied().max().unwrap_or(0);
            let shrink = widths[j].saturating_sub(min_group_for_max(max_s)).min(3);
            let group = usize::from(widths[j] - shrink);
            let mut best_shape = 0u8;
            let mut best_cost = f64::INFINITY;
            for sh in 0..16u8 {
                let m = group * 16 + usize::from(sh);
                if t.freq[m][0] <= 1 {
                    continue;
                }
                let mut cost = 0.0f64;
                for &s in &syms[..syms.len().min(2048)] {
                    let (f, _) = sym_freq_slot(t, m, s);
                    cost -= (f as f64).log2();
                }
                if cost < best_cost {
                    best_cost = cost;
                    best_shape = sh;
                }
            }
            for chunk in syms.chunks(frag_len) {
                stream.extend_from_slice(&encode_fragment(
                    t, widths[j], shrink, best_shape, true, chunk,
                ));
            }
        } else {
            for chunk in syms.chunks(frag_len) {
                let max_s = chunk.iter().copied().max().unwrap_or(0);
                let max_shrink = widths[j].saturating_sub(min_group_for_max(max_s)).min(3);
                let shrink = if max_shrink > 0 && rng.range(4) == 0 {
                    rng.range(usize::from(max_shrink) + 1) as u8
                } else {
                    0
                };
                let group = usize::from(widths[j] - shrink);
                let mut shape = rng.range(16) as u8;
                for _ in 0..16 {
                    if t.freq[group * 16 + usize::from(shape)][0] > 1 {
                        break;
                    }
                    shape = (shape + 1) & 15;
                }
                stream
                    .extend_from_slice(&encode_fragment(t, widths[j], shrink, shape, true, chunk));
            }
        }
        lane_bytes.push(stream.into());
    }

    let interleaved = interleave_lanes(t, widths, per, blocks, lane_bytes, Some(&expected_records));
    (interleaved, expected_records)
}

fn verify_all_backends_lanes(
    t: &Tables,
    widths: &[u8],
    per: usize,
    blocks: usize,
    src: &[u8],
    label: &str,
) {
    let stride = widths.len() * per;
    let mut rec_scalar = vec![0xAAu8; blocks * stride];
    let mut next = src.iter().copied();
    let res_scalar = lanes(t, widths, per, blocks, |_| next.next(), &mut rec_scalar, &mut |_| {});

    let mut rec_dispatch = vec![0x77u8; blocks * stride];
    let res_dispatch = lanes_decode(t, widths, per, blocks, src, &mut rec_dispatch, &mut |_| {});
    assert_eq!(
        res_dispatch, res_scalar,
        "{label}: lanes_decode result mismatch vs scalar"
    );
    if res_scalar.is_ok() {
        assert_eq!(
            rec_dispatch, rec_scalar,
            "{label}: lanes_decode output bytes differ from scalar"
        );
    }

    #[cfg(target_arch = "x86_64")]
    if std::arch::is_x86_feature_detected!("avx2") {
        let mut rec_avx2 = vec![0x55u8; blocks * stride];
        let res_avx2 = unsafe {
            simd::lanes_avx2(t, widths, per, blocks, src, &mut rec_avx2, &mut |_| {})
        };
        assert_eq!(
            res_avx2, res_scalar,
            "{label}: AVX2 result mismatch vs scalar"
        );
        if res_scalar.is_ok() {
            assert_eq!(
                rec_avx2, rec_scalar,
                "{label}: AVX2 output bytes differ from scalar"
            );
        }
    }
}

#[test]
fn simd_matches_scalar_all_bc_formats() {
    let t = Tables::builtin().unwrap();
    for &bc in &[1u8, 3, 4, 5, 6, 7] {
        let (block_sz, widths, per) = bc_params(bc);
        for &blocks in &[1usize, 2, 3, 7, 15, 16, 17, 64, 255, 256, 257, 1024] {
            for &frag_len in &[13usize, 128, 512] {
                let seed = 0xDEAD_BEEF
                    ^ (u64::from(bc) << 32)
                    ^ (blocks as u64)
                    ^ ((frag_len as u64) << 16);
                let (src, expected) = build_stream(&t, bc, blocks, seed, frag_len, false);
                verify_all_backends_lanes(
                    &t,
                    widths,
                    per,
                    blocks,
                    &src,
                    &format!("BC{bc} blocks={blocks} frag={frag_len}"),
                );
                let mut dst_ref = vec![0u8; blocks * block_sz];
                let mut dst_simd = vec![0u8; blocks * block_sz];
                decode_impl(bc, &src, &mut dst_ref, &t, false).unwrap();
                decode(bc, &src, &mut dst_simd, &t).unwrap();
                assert_eq!(
                    dst_simd, dst_ref,
                    "BC{bc} blocks={blocks} full decode mismatch"
                );
                let mut replay = vec![0; expected.len()];
                lanes_decode(&t, widths, per, blocks, &src, &mut replay, &mut |_| {}).unwrap();
                assert_eq!(replay, expected);
            }
        }
        let (src, _) = build_stream(&t, bc, 2048, 0xCAFE_BABE + u64::from(bc), 4096, true);
        verify_all_backends_lanes(&t, widths, per, 2048, &src, &format!("BC{bc} realistic"));
        let mut dst_ref = vec![0u8; 2048 * block_sz];
        let mut dst_simd = vec![0u8; 2048 * block_sz];
        decode_impl(bc, &src, &mut dst_ref, &t, false).unwrap();
        decode(bc, &src, &mut dst_simd, &t).unwrap();
        assert_eq!(dst_simd, dst_ref, "BC{bc} realistic full decode mismatch");
    }
}

#[test]
fn simd_matches_scalar_tail_and_truncation() {
    let t = Tables::builtin().unwrap();
    for &bc in &[1u8, 3, 4, 5, 6, 7] {
        let (_, widths, per) = bc_params(bc);
        let blocks = 24;
        let (src, _) = build_stream(&t, bc, blocks, 0x7777 + u64::from(bc), 19, false);

        // Trailing extra bytes must be ignored identically.
        for extra in [1usize, 3, 7, 8, 9, 64] {
            let mut padded = src.clone();
            padded.extend((0..extra).map(|i| ((i * 37) ^ 0xA5) as u8));
            verify_all_backends_lanes(
                &t,
                widths,
                per,
                blocks,
                &padded,
                &format!("BC{bc} trailing+{extra}"),
            );
        }

        // Every truncated prefix must fail, even when both backends agree.
        let mut replay = vec![0; blocks * widths.len() * per];
        for cut in 0..src.len() {
            assert!(lanes_decode(&t, widths, per, blocks, &src[..cut], &mut replay, &mut |_| {}).is_err());
            verify_all_backends_lanes(
                &t,
                widths,
                per,
                blocks,
                &src[..cut],
                &format!("BC{bc} truncated@{cut}/{}", src.len()),
            );
        }
    }
}

#[test]
fn simd_matches_scalar_renorm_and_fragment_edge_cases() {
    let t = Tables::builtin().unwrap();

    // 1. Models with freq[m][b] == 1 (127 buckets in BUILTIN, e.g. m=11 b=1, m=28 b=1,2).
    //    Craft payloads exercising every bucket b=0..8, freq==1, and x >= 0x8000_0000.
    for &bc in &[1u8, 5, 7] {
        let (_, widths, per) = bc_params(bc);
        let n_lanes = widths.len();
        let blocks = 32;
        let total = blocks * per;
        let mut lane_bytes = Vec::with_capacity(n_lanes);
        for j in 0..n_lanes {
            let shape = (11 + (j % 5)) as u8;
            let max_sym = 1usize << (widths[j] + 1);
            let syms: Vec<u8> = (0..total)
                .map(|k| ((k * 7 + j * 13) % max_sym) as u8)
                .collect();
            let mut stream = Vec::new();
            let mut off = 0;
            let mut step = 1usize;
            while off < syms.len() {
                let end = (off + step).min(syms.len());
                stream.extend_from_slice(&encode_fragment(
                    &t,
                    widths[j],
                    0,
                    shape,
                    true,
                    &syms[off..end],
                ));
                off = end;
                step = match step {
                    1 => 7,
                    7 => 3,
                    _ => 1,
                };
            }
            lane_bytes.push(stream.into());
        }
        let interleaved = interleave_lanes(&t, widths, per, blocks, lane_bytes, None);
        verify_all_backends_lanes(
            &t,
            widths,
            per,
            blocks,
            &interleaved,
            &format!("BC{bc} freq1+shortfrags"),
        );
    }

    // 2. Non-reset fragments (reset=false), slot==0 (x=0x0200_0000), x==LOW (0x0100_0000),
    //    x >= 0x8000_0000, and end-of-fragment byte-read-does-not-reach-carried-state.
    let crafted_cases: &[(&str, u8, usize, &[u8])] = &[
        ("all_zeros_bc1", 1, 4, &[0u8; 256]),
        ("all_zeros_bc7", 7, 4, &[0u8; 512]),
        ("all_ff_bc7", 7, 8, &[0xffu8; 1024]),
        (
            "slot_zero_bc7",
            7,
            8,
            &[0x00, 0x08, 0x02, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00].repeat(64),
        ),
        (
            "x_eq_low_bc1",
            1,
            4,
            &[
                0x00, 0x03, 0x01, 0x00, 0x00, 0x00, 0x10, 0x03, 0x01, 0x00, 0x00, 0x00,
            ]
            .repeat(32),
        ),
        ("empty_bc1", 1, 1, &[]),
        ("empty_bc7", 7, 1, &[]),
        ("short3_bc7", 7, 1, &[0x10, 0x05, 0x80]),
        (
            "short7_bc7",
            7,
            1,
            &[0x10, 0x05, 0x80, 0x00, 0x01, 0x02, 0x03],
        ),
        (
            "short8_bc7",
            7,
            1,
            &[0x10, 0x05, 0x80, 0x00, 0x01, 0x02, 0x03, 0x04],
        ),
        (
            "short9_bc7",
            7,
            1,
            &[0x10, 0x05, 0x80, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05],
        ),
    ];
    for &(name, bc, blocks, src) in crafted_cases {
        let (_, widths, per) = bc_params(bc);
        verify_all_backends_lanes(&t, widths, per, blocks, src, name);
    }

    // 3. Long fragment (> 256 payload bytes) with reset=false carried into a second fragment.
    {
        let (_, widths, per) = bc_params(7);
        let blocks = 512;
        let mut queued = Vec::new();
        let mut expected = vec![0; blocks * widths.len() * per];
        for (j, &width) in widths.iter().enumerate() {
            let syms: Vec<_> = (0..blocks * per)
                .map(|i| ((i + j) % (1 << (width + 1))) as u8)
                .collect();
            for (rec, pair) in expected
                .chunks_exact_mut(widths.len() * per)
                .zip(syms.chunks_exact(per))
            {
                rec[j * per..(j + 1) * per].copy_from_slice(pair);
            }
            // Split the encoded bytes of one valid fragment, leaving
            // the first header unflushed and the symbol stream intact.
            let f = encode_fragment(&t, width, 0, 7, true, &syms);
            assert_ne!(f[0] & 0x20, 0);
            let (first, tail) = f[3..].split_at(257);
            let mut bytes = vec![0x27, 0, 0];
            bytes.extend_from_slice(first);
            if tail.len() > 256 {
                bytes.push(0x37);
                bytes.extend_from_slice(&((tail.len() - 257) as u16).to_le_bytes());
            } else {
                bytes.extend([0x17, (tail.len() - 1) as u8]);
            }
            bytes.extend_from_slice(tail);
            queued.push(bytes.into());
        }
        let src = interleave_lanes(&t, widths, per, blocks, queued, Some(&expected));
        let mut records = vec![0; expected.len()];
        lanes_decode(&t, widths, per, blocks, &src, &mut records, &mut |_| {}).unwrap();
        assert_eq!(records, expected);
        verify_all_backends_lanes(&t, widths, per, blocks, &src, "BC7 long+no-reset");
    }

    // 4. Custom synthetic Tables with freq[m][0] == 1 and freq[m][b] == 1.
    {
        let mut custom_bytes = BUILTIN.to_vec();
        custom_bytes[0..2].copy_from_slice(&1u16.to_le_bytes());
        custom_bytes[2..4].copy_from_slice(&65535u16.to_le_bytes());
        custom_bytes[18..20].copy_from_slice(&65535u16.to_le_bytes());
        custom_bytes[20..22].copy_from_slice(&1u16.to_le_bytes());
        let custom_t = Tables::parse(&custom_bytes).unwrap();
        let (_, widths, per) = bc_params(7);
        let mut rng = Rng(0x9999);
        for case in 0..64 {
            let len = 16 + rng.range(256);
            let data: Vec<u8> = (0..len)
                .map(|i| {
                    if i < 16 {
                        0xC0 | (case as u8 & 1)
                    } else {
                        rng.u32() as u8
                    }
                })
                .collect();
            verify_all_backends_lanes(
                &custom_t,
                widths,
                per,
                4,
                &data,
                &format!("custom_tbl_{case}"),
            );
        }
    }
}

#[test]
fn simd_matches_scalar_malformed_and_fuzz() {
    let t = Tables::builtin().unwrap();
    let mut rng = Rng(0xF00D_FACE_1234_5678);
    let bcs = [1u8, 3, 4, 5, 6, 7];
    for iter in 0..120usize {
        let bc = bcs[iter % bcs.len()];
        let (_, widths, per) = bc_params(bc);
        let blocks = 1 + rng.range(64);
        let src: Vec<u8> = if iter % 3 == 0 {
            let len = rng.range(512);
            (0..len).map(|_| rng.u32() as u8).collect()
        } else if iter % 3 == 1 {
            let (mut s, _) =
                build_stream(&t, bc, blocks, rng.next_u64(), 17 + rng.range(64), false);
            if !s.is_empty() {
                let flips = 1 + rng.range(8);
                for _ in 0..flips {
                    let idx = rng.range(s.len());
                    s[idx] ^= (1 + rng.range(255)) as u8;
                }
            }
            s
        } else {
            const BIAS: [u8; 8] = [0x00, 0x01, 0x10, 0x20, 0x40, 0x80, 0xFE, 0xFF];
            let len = rng.range(384);
            (0..len).map(|_| BIAS[rng.range(BIAS.len())]).collect()
        };
        verify_all_backends_lanes(
            &t,
            widths,
            per,
            blocks,
            &src,
            &format!("fuzz_{iter}_BC{bc}"),
        );
    }
}

#[test]
#[ignore = "benchmark"]
fn bcpack_throughput_compare() {
    let t = Tables::builtin().unwrap();
    #[cfg(target_arch = "x86_64")]
    let has_avx2 = std::arch::is_x86_feature_detected!("avx2");
    #[cfg(not(target_arch = "x86_64"))]
    let has_avx2 = false;
    println!("CPU features: avx2={has_avx2}");

    fn median_mbs(out_mb_per_trial: f64, trials: usize, mut f: impl FnMut()) -> f64 {
        let mut vals = Vec::with_capacity(trials);
        for _ in 0..trials {
            let t0 = std::time::Instant::now();
            f();
            vals.push(out_mb_per_trial / t0.elapsed().as_secs_f64());
        }
        vals.sort_by(f64::total_cmp);
        vals[trials / 2]
    }

    for &(mode_name, realistic) in &[
        ("Real-shaped compressible (~42-56% ratio)", true),
        ("High-entropy stress (~100-152% ratio)", false),
    ] {
        println!("\n=== {mode_name} (median of 5 trials, 1 core) ===");
        println!(
            "{:<4} | {:>7} | {:>10} | {:>10} | {:>10} | {:>10} | {:>8}",
            "Fmt", "Ratio", "Sc lanes", "AVX2 lanes", "Sc full", "SIMD full", "Speedup"
        );
        for &bc in &[1u8, 3, 4, 5, 6, 7] {
            let (block_sz, widths, per) = bc_params(bc);
            let blocks = 32768; // 256 KB (BC1/4) or 512 KB (BC3/5/6/7)
            let (src, _) = if realistic {
                build_stream(&t, bc, blocks, 0xABCD_0000 + u64::from(bc), 4096, true)
            } else {
                build_stream(&t, bc, blocks, 0x1234_5678 + u64::from(bc), 2048, false)
            };
            let mut dst = vec![0u8; blocks * block_sz];
            let mut rec = vec![0u8; blocks * widths.len() * per];
            let iters = 10usize;
            let out_mb = (blocks * block_sz * iters) as f64 / (1024.0 * 1024.0);

            decode(bc, &src, &mut dst, &t).unwrap();

            let sc_lanes_mbs = median_mbs(out_mb, 5, || {
                for _ in 0..iters {
                    let mut next = src.iter().copied();
                    lanes(&t, widths, per, blocks, |_| next.next(), &mut rec, &mut |_| {}).unwrap();
                    std::hint::black_box(&rec);
                }
            });

            let avx2_lanes_mbs = if has_avx2 {
                #[cfg(target_arch = "x86_64")]
                {
                    median_mbs(out_mb, 5, || {
                        for _ in 0..iters {
                            unsafe {
                                simd::lanes_avx2(&t, widths, per, blocks, &src, &mut rec, &mut |_| {})
                            }
                            .unwrap();
                            std::hint::black_box(&rec);
                        }
                    })
                }
                #[cfg(not(target_arch = "x86_64"))]
                {
                    0.0
                }
            } else {
                0.0
            };

            let sc_full_mbs = median_mbs(out_mb, 5, || {
                for _ in 0..iters {
                    decode_impl(bc, &src, &mut dst, &t, false).unwrap();
                    std::hint::black_box(&dst);
                }
            });

            let simd_full_mbs = median_mbs(out_mb, 5, || {
                for _ in 0..iters {
                    decode(bc, &src, &mut dst, &t).unwrap();
                    std::hint::black_box(&dst);
                }
            });

            let ratio = 100.0 * src.len() as f64 / dst.len() as f64;
            println!(
                "BC{bc:<2} | {:>6.1}% | {:>8.1}/s | {:>8.1}/s | {:>8.1}/s | {:>8.1}/s | {:>7.2}x",
                ratio,
                sc_lanes_mbs,
                avx2_lanes_mbs,
                sc_full_mbs,
                simd_full_mbs,
                simd_full_mbs / sc_full_mbs,
            );
        }
    }
}

#[test]
fn decode_refuses_bad_arguments() {
    let t = Tables::parse_with(BUILTIN, false).unwrap();
    let mut dst = [0u8; 32];
    for bc in [0, 2, 8, 255] {
        assert_eq!(
            decode(bc, &[0; 64], &mut dst, &t),
            Err(Error("unsupported BC format"))
        );
    }
    let whole = Error("destination is not a whole number of blocks");
    for bc in [1, 3, 4, 5, 6, 7] {
        let (block, ..) = bc_params(bc);
        assert_eq!(decode(bc, &[0; 64], &mut [], &t), Err(whole));
        assert_eq!(decode(bc, &[0; 64], &mut dst[..block - 1], &t), Err(whole));
        assert_eq!(decode(bc, &[0; 64], &mut dst[..block + 1], &t), Err(whole));
        for simd in [false, true] {
            assert_eq!(
                decode_impl(bc, &[], &mut dst[..block], &t, simd),
                Err(Error("the stream ends early or is corrupt"))
            );
        }
    }
}

#[test]
fn tables_refuse_files_that_are_not_tables() {
    assert_eq!(BUILTIN.len(), TABLES_SIZE);
    for len in [0, 1, TABLES_SIZE - 1, TABLES_SIZE + 1] {
        let bytes = vec![0u8; len];
        assert_eq!(
            Tables::parse_with(&bytes, false).err(),
            Some(Error("table file has the wrong size"))
        );
    }
    // Model `m`'s bucket `b` is the u16 at `(m * 9 + b) * 2`.
    let freq_at = |m: usize, b: usize| (m * BUCKETS + b) * 2;
    for (m, b) in [(0, 0), (0, 1), (127, 8), (64, 3)] {
        let mut bytes = BUILTIN.to_vec();
        bytes[freq_at(m, b)..][..2].fill(0);
        assert_eq!(
            Tables::parse_with(&bytes, false).err(),
            Some(Error("a model has an empty bucket")),
            "model {m} bucket {b}"
        );
        let mut bytes = BUILTIN.to_vec();
        let f = u16::from_le_bytes([bytes[freq_at(m, b)], bytes[freq_at(m, b) + 1]]);
        let other = if f == u16::MAX { f - 1 } else { f + 1 };
        bytes[freq_at(m, b)..][..2].copy_from_slice(&other.to_le_bytes());
        assert_eq!(
            Tables::parse_with(&bytes, false).err(),
            Some(Error("a model does not tile 65536")),
            "model {m} bucket {b}"
        );
    }
    // Buckets past a model's alphabet are not read: model 0 has two.
    let mut bytes = BUILTIN.to_vec();
    bytes[freq_at(0, 2)..freq_at(1, 0)].fill(0xa5);
    assert!(Tables::parse_with(&bytes, false).is_ok());
}

/// The window table and the reciprocals against their definitions: a slot's
/// bucket is the last that starts at or below it, and the offset inside the
/// bucket divides exactly.
#[test]
fn slot_lookup_matches_a_linear_search_and_a_division() {
    let t = Tables::parse_with(BUILTIN, false).unwrap();
    for m in 0..MODELS {
        let used = m / 16 + 2;
        assert_eq!(t.start[m][0], 0);
        assert!(t.start[m][used..].iter().all(|&s| s == 1 << 16));
        let edges = t.start[m][1..used].iter().flat_map(|&s| [s - 1, s]);
        for slot in (0..1u32 << 16).step_by(61).chain(edges).chain([0xffff]) {
            let b = bucket_of(&t, m as u8, slot);
            let linear = (0..used).rfind(|&b| t.start[m][b] <= slot).unwrap();
            assert_eq!(b, linear, "model {m} slot {slot}");
            let offset = slot - t.start[m][b];
            let q = ((u64::from(offset) * t.recip[m][b]) >> 32) as u32;
            assert_eq!(q, offset / t.freq[m][b], "model {m} slot {slot}");
            if b > 0 {
                assert!(q < 1 << (b - 1), "model {m} slot {slot}");
            }
        }
    }
}

#[test]
fn references_reach_history_then_the_dictionary() {
    // One symbol each: the endpoint reference is a zigzag step from the
    // index reference, modulo 256.
    assert_eq!(references(&[0, 0], false), (0, 0));
    assert_eq!(references(&[0, 7], false), (7, 7));
    assert_eq!(references(&[1, 7], false), (6, 7));
    assert_eq!(references(&[2, 7], false), (8, 7));
    assert_eq!(references(&[1, 0], false), (255, 0));
    assert_eq!(references(&[2, 255], false), (0, 255));
    // Two 4-bit symbols each, the first on the even bits.
    assert_eq!(references(&[0, 0, 1, 0], true), (1, 1));
    assert_eq!(references(&[0, 0, 0, 1], true), (2, 2));
    assert_eq!(references(&[0, 0, 15, 15], true), (255, 255));
    assert_eq!(references(&[1, 0, 3, 0], true), (4, 5));
    assert_eq!(references(&[0, 1, 0xf3, 0xf0], true), (6, 5));
    for (a, b) in (0..=255u8).zip((0..=255u8).cycle().skip(77)) {
        let naive = (0..4).fold(0, |acc, k| {
            acc | (a >> k & 1) << (2 * k) | (b >> k & 1) << (2 * k + 1)
        });
        assert_eq!(interleave(a, b), naive, "{a} {b}");
    }

    let history: Vec<usize> = (1000..1000 + HISTORY).collect();
    let dictionary: Vec<usize> = (2000..2000 + DICTIONARY).collect();
    let zero = 0;
    let at = |i, r| *pick(i, r, &history, &dictionary, &zero);
    assert_eq!(at(0, 0), 0);
    assert_eq!(at(700, 0), 0);
    // Block 0 has only the dictionary; block 3 three blocks of history.
    assert_eq!(at(0, 1), 2000);
    assert_eq!(at(0, 255), 2254);
    assert_eq!(at(3, 3), 1000);
    assert_eq!(at(3, 1), 1002);
    assert_eq!(at(3, 4), 2000);
    assert_eq!(at(3, 255), 2251);
    assert_eq!(at(254, 255), 2000);
    assert_eq!(at(255, 255), 1000);
    // The history is a ring of the last 256 blocks.
    assert_eq!(at(256, 1), 1255);
    assert_eq!(at(256, 255), 1001);
    assert_eq!(at(1000, 232), 1000);
}

#[test]
fn residuals_unfold_as_zigzag() {
    assert_eq!([0, 1, 2, 3, 4, 31].map(|v| zz(v, 5)), [0, 31, 1, 30, 2, 16]);
    assert_eq!([0, 1, 2, 63].map(|v| zz(v, 6)), [0, 63, 1, 32]);
    assert_eq!([0, 1, 2, 254, 255].map(|v| zz(v, 8)), [0, 255, 1, 127, 128]);
    // Even bits 0b0011 (zigzag 3 = -2), odd bits 0b0100 (zigzag 4 = 2).
    assert_eq!(nibbles(0b0010_0101, false), [-2, 2]);
    assert_eq!(nibbles(0b0010_0101, true), [2, -2]);
    assert_eq!(nibbles(0, false), [0, 0]);
    assert_eq!(nibbles(0xff, false), [-8, -8]);
    assert_eq!(nibbles(0x55, false), [-8, 0]);
    assert_eq!(nibbles(0x02, true), [-1, 0]);
}

#[test]
fn index_sums_wrap_at_their_width_and_rescale_the_reference() {
    assert_eq!(add_index(1, 3, 2, 3), 3);
    assert_eq!(add_index(3, 3, 3, 3), -2);
    assert_eq!(add_index(-4, 3, -1, 3), 3);
    assert_eq!(add_index(7, 4, 1, 4), -8);
    // A 2-bit reference under a 3-bit index counts double, and the reverse
    // loses its low bit.
    assert_eq!(add_index(0, 3, 1, 2), 2);
    assert_eq!(add_index(1, 3, -1, 2), -1);
    assert_eq!(add_index(0, 2, 3, 3), 1);
    assert_eq!(add_index(0, 2, -4, 3), -2);
    // No reference, or one whose width is no width; no index at all.
    assert_eq!(add_index(-3, 4, 5, 0), -3);
    assert_eq!(add_index(2, 4, 5, 17), 2);
    assert_eq!(add_index(5, 0, 5, 4), 0);
}

#[test]
fn interleaved_bytes_keep_each_bit() {
    for a in 0..=u8::MAX {
        for b in 0..=u8::MAX {
            let expected = (0..8).fold(0u16, |acc, k| {
                acc | u16::from(a >> k & 1) << (2 * k) | u16::from(b >> k & 1) << (2 * k + 1)
            });
            assert_eq!(wide(a, b), expected);
        }
    }
}

#[test]
fn packed_indices_match_individual_writes() {
    let values = [-8, -7, -6, -5, -4, -3, -2, -1, 0, 1, 2, 3, 4, 5, 6, 7];
    for bits in 2u8..=4 {
        for anchors in [1u16, 0x8001, 0x4101, 0x0021] {
            for bias in [0u16, 1 << (bits - 1)] {
                let mut expected = Bits::default();
                let mut actual = Bits::default();
                expected.put(0x55, 55);
                actual.put(0x55, 55);
                for (p, &v) in values.iter().enumerate() {
                    let short = anchors & (1 << p) != 0;
                    expected.put(
                        u64::from((v as u16).wrapping_add(bias)),
                        u32::from(bits) - u32::from(short),
                    );
                }
                actual.indices(&values, bits, anchors, bias);
                assert_eq!((actual.v, actual.at), (expected.v, expected.at));
            }
        }
    }
}

#[test]
fn block_writer_fills_from_the_low_bit() {
    let mut w = Bits::default();
    w.put(0b1, 1);
    w.put(0xff, 0);
    w.put(0xffff_fff5, 4);
    w.put(u64::MAX, 64);
    assert_eq!((w.v, w.at), ((u128::from(u64::MAX) << 5) | 0b01011, 69));
    w.put(0x2a5, 58);
    w.put(1, 1);
    // The block is full: what follows is dropped.
    w.put(1, 1);
    w.put(u64::MAX, 64);
    assert_eq!(w.at, 193);
    assert_eq!(
        w.v,
        1 << 127 | 0x2a5 << 69 | u128::from(u64::MAX) << 5 | 0b01011
    );
}

#[test]
fn bc7_precisions_follow_the_mode_the_p_bit_and_the_rotation() {
    // Mode in bits 0-2, rotation in bits 3-4.
    assert_eq!(bc7_precision(0), [5, 4, 4, 0]);
    assert_eq!(bc7_precision(1), [7, 6, 6, 0]);
    assert_eq!(bc7_precision(2), [5, 5, 5, 0]);
    assert_eq!(bc7_precision(6), [8, 7, 7, 7]);
    assert_eq!(bc7_precision(7), [6, 5, 5, 5]);
    assert_eq!(bc7_precision(4), [5, 5, 5, 6]);
    assert_eq!(bc7_precision(4 | 1 << 3), [6, 5, 5, 5]);
    assert_eq!(bc7_precision(4 | 2 << 3), [5, 6, 5, 5]);
    assert_eq!(bc7_precision(5 | 3 << 3), [7, 7, 8, 7]);
    // The other control bits play no part.
    assert_eq!(bc7_precision(5 | 0xffe0), [7, 7, 7, 8]);
}

/// A stream whose lanes decode to `records`: one fragment per lane at the
/// lane's full alphabet.
fn encode_records(t: &Tables, bc: u8, records: &[u8]) -> Vec<u8> {
    let (_, widths, per) = bc_params(bc);
    let stride = widths.len() * per;
    let lane_bytes = widths
        .iter()
        .enumerate()
        .map(|(j, &width)| {
            let syms: Vec<u8> = records
                .chunks_exact(stride)
                .flat_map(|r| &r[j * per..(j + 1) * per])
                .copied()
                .collect();
            let shape = (0..16)
                .find(|&s| t.freq[usize::from(width) * 16 + usize::from(s)][0] > 1)
                .unwrap();
            encode_fragment(t, width, 0, shape, true, &syms).into()
        })
        .collect();
    interleave_lanes(
        t,
        widths,
        per,
        records.len() / stride,
        lane_bytes,
        Some(records),
    )
}

/// Whole streams through [`decode`]: a block that names a dictionary entry,
/// the same block one further on (the entry is one more back), a block of
/// zero residuals on its predecessor, and a block on nothing.
#[test]
fn blocks_rebuild_from_the_dictionary_and_from_history() {
    let t = Tables::parse_with(BUILTIN, false).unwrap();
    // Per rank table, the symbol of index residuals of zero.
    let still = |rank: &[u8]| rank.iter().position(|&v| v == 0).unwrap() as u8;
    let (still1, still3a, still3c) = (still(&t.rank1), still(&t.rank3a), still(&t.rank3c));
    let (still4, still5) = (still(&t.rank4), still(&t.rank5));
    let valid_ctrl7: Vec<usize> = (0..512).filter(|&i| t.ctrl7[i] != 0).collect();
    let mut rng = Rng(0x0BAD_5EED_CAFE_F00D);
    for round in 0..24 {
        for bc in [1u8, 3, 4, 5, 6, 7] {
            let (block, widths, per) = bc_params(bc);
            let stride = widths.len() * per;
            let entry = 1 + rng.range(DICTIONARY - 1);
            // The reference symbols naming `r` for both endpoints and indices.
            let refer = |rec: &mut [u8], r: usize| {
                if per == 2 {
                    let even = (0..4).fold(0, |acc, k| acc | (r >> (2 * k) & 1) << k) as u8;
                    let odd = (0..4).fold(0, |acc, k| acc | (r >> (2 * k + 1) & 1) << k) as u8;
                    rec[..4].copy_from_slice(&[0, 0, even, odd]);
                } else {
                    rec[..2].copy_from_slice(&[0, r as u8]);
                }
            };
            let mut records = vec![0u8; 4 * stride];
            let (first, rest) = records.split_at_mut(stride);
            for (j, &width) in widths.iter().enumerate() {
                for p in 0..per {
                    first[j * per + p] = rng.small_sym(1 << (width + 1));
                }
            }
            if bc == 6 {
                first[30] = rng.range(14) as u8;
            } else if bc == 7 {
                let code = valid_ctrl7[rng.range(valid_ctrl7.len())];
                first[30] = (code & 31) as u8;
                first[31] = (code >> 5) as u8;
            }
            refer(first, entry);
            let (second, rest) = rest.split_at_mut(stride);
            second.copy_from_slice(first);
            refer(second, entry + 1);
            let (third, fourth) = rest.split_at_mut(stride);
            refer(third, 1);
            for rec in [third, fourth] {
                match bc {
                    1 => rec[8..].fill(still1),
                    3 => {
                        rec[6..14].fill(still3a);
                        rec[20..].fill(still3c);
                    }
                    4 => rec[4..].fill(still4),
                    5 => rec[8..].fill(still5),
                    // The mode and the partition are the block's own.
                    _ => rec[30..].copy_from_slice(&first[30..]),
                }
            }

            let src = encode_records(&t, bc, &records);
            let mut out = vec![0xeeu8; 4 * block];
            decode(bc, &src, &mut out, &t).unwrap();
            let mut scalar = vec![0x11u8; 4 * block];
            decode_impl(bc, &src, &mut scalar, &t, false).unwrap();
            assert_eq!(out, scalar, "BC{bc} round {round}");
            let blocks: Vec<&[u8]> = out.chunks_exact(block).collect();
            assert_eq!(blocks[0], blocks[1], "BC{bc} round {round}");
            assert_eq!(blocks[1], blocks[2], "BC{bc} round {round}");
            // Endpoints 0 are stored 128 up in BC4 halves; all else is 0.
            let nothing: &[u8] = match bc {
                1 => &[0; 8],
                3 => &[0x80, 0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
                4 => &[0x80, 0x80, 0, 0, 0, 0, 0, 0],
                5 => &[0x80, 0x80, 0, 0, 0, 0, 0, 0, 0x80, 0x80, 0, 0, 0, 0, 0, 0],
                _ => continue,
            };
            assert_eq!(blocks[3], nothing, "BC{bc} round {round}");
        }
    }
}
