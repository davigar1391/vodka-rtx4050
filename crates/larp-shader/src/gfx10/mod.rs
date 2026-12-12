//! GFX10 machine code: instruction boundaries, encodings and opcodes.
//!
//! Instructions are found by following control flow from offset 0, not by a
//! linear sweep: compilers place data (constant tables) in the code region
//! after the end of the program. [`Instruction::fields`] decodes the operand
//! fields and [`Instruction::text`] prints them in AMD's SP3 syntax.
//!
//! Encodings by the top bits of the first dword:
//!
//! ```text
//! 0xxxxxxx  VOP2; 0111111 VOP1; 0111110 VOPC
//! 10        SOP2; 1011 SOPK; 101111101 SOP1; 101111110 SOPC; 101111111 SOPP
//! 110010 VINTRP  110011 VOP3P  110101 VOP3  110110 DS  110111 FLAT/GLOBAL/SCRATCH
//! 111000 MUBUF   111010 MTBUF  111100 MIMG  111101 SMEM  111110 EXP
//! ```

mod fields;
mod opcodes;
mod sp3;

pub use fields::{Cache, Dpp, Fields, NULL, Operand, Sdwa, Valu};

use crate::ShaderError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Encoding {
    Sop2,
    Sopk,
    Sop1,
    Sopc,
    Sopp,
    Smem,
    Vop2,
    Vop1,
    Vopc,
    Vop3,
    Vop3p,
    Vintrp,
    Ds,
    Mubuf,
    Mtbuf,
    Mimg,
    Exp,
    Flat,
    Global,
    Scratch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instruction {
    /// Byte offset in the program.
    pub offset: usize,
    pub encoding: Encoding,
    pub opcode: u16,
    /// Every dword of the instruction, including literals and extra dwords.
    pub words: Vec<u32>,
}

impl Instruction {
    /// AMD's name for the opcode, if it is in our table.
    pub fn name(&self) -> Option<&'static str> {
        name(self.encoding, self.opcode)
    }
}

/// Decodes every instruction reachable from offset 0, sorted by offset.
pub fn decode(code: &[u8]) -> Result<Vec<Instruction>, ShaderError> {
    if !code.len().is_multiple_of(4) {
        return Err(isa(code.len(), "code size is not a multiple of 4"));
    }
    let words = code.len() / 4;
    // Straight-line decoding never revisits an offset. Only a branch needs
    // the visited index, and unused trailing words need no slots.
    let mut slot = Vec::<u32>::new();
    let mut list: Vec<Instruction> = Vec::with_capacity((words / 2).min(4096));
    let mut pending = vec![0usize];
    while let Some(mut offset) = pending.pop() {
        while slot.get(offset / 4).is_none_or(|&id| id == u32::MAX) {
            let inst = instruction(code, offset)?;
            let next = offset + 4 * inst.words.len();
            let flow = control(&inst, code.len(), |at| {
                if slot.is_empty() {
                    // The first branch can be a compiler-generated far jump.
                    return list.iter().rev().find(|i| i.offset < at);
                }
                let end = at.div_ceil(4).min(slot.len());
                (0..end)
                    .rev()
                    .find_map(|idx| (slot[idx] != u32::MAX).then(|| &list[slot[idx] as usize]))
            })?;
            if slot.is_empty() && matches!(flow, Flow::Jump(_) | Flow::Branch(_)) {
                // A back edge can target any instruction in the prefix.
                slot.resize((offset / 4 + 1).max(1024).min(words), u32::MAX);
                for (i, item) in list.iter().enumerate() {
                    slot[item.offset / 4] = i as u32;
                }
            }
            if !slot.is_empty() {
                let index = offset / 4;
                if index >= slot.len() {
                    slot.resize((slot.len() * 2).max(index + 1).min(words), u32::MAX);
                }
                slot[index] = list.len() as u32;
            }
            list.push(inst);
            match flow {
                Flow::Next => offset = next,
                Flow::Stop => break,
                Flow::Jump(target) => offset = target,
                Flow::Branch(target) => {
                    pending.push(target);
                    offset = next;
                }
            }
        }
    }
    if slot.is_empty() {
        return Ok(list);
    }
    list.sort_unstable_by_key(|i| i.offset);
    if let Some(w) = list
        .windows(2)
        .find(|w| w[0].offset + 4 * w[0].words.len() > w[1].offset)
    {
        return Err(isa(w[1].offset, "a branch lands inside an instruction"));
    }
    Ok(list)
}

/// Where execution goes after an instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Flow {
    Next,
    /// End of the program, or an indirect jump that is not a far jump.
    Stop,
    Jump(usize),
    /// Conditional: to the target or the next instruction.
    Branch(usize),
}

/// Control flow after `inst`, resolving far jumps. `before(at)` returns the
/// decoded instruction with the highest offset below `at`, if any.
pub(crate) fn control<'a>(
    inst: &Instruction,
    len: usize,
    before: impl Fn(usize) -> Option<&'a Instruction>,
) -> Result<Flow, ShaderError> {
    Ok(match flow(inst, inst.offset + 4 * inst.words.len(), len)? {
        Flow::Stop if inst.name() == Some("s_setpc_b64") => {
            far_jump(before, inst, len)?.map_or(Flow::Stop, Flow::Jump)
        }
        flow => flow,
    })
}

fn flow(inst: &Instruction, next: usize, len: usize) -> Result<Flow, ShaderError> {
    let target = || {
        let delta = 4 * i64::from(inst.words[0] as u16 as i16);
        usize::try_from(next as i64 + delta)
            .ok()
            .filter(|&t| t < len)
            .ok_or(isa(inst.offset, "branch target outside the code"))
    };
    Ok(match (inst.encoding, inst.name().unwrap_or("")) {
        (
            Encoding::Sopp,
            "s_endpgm" | "s_endpgm_saved" | "s_endpgm_ordered_ps_done" | "s_code_end",
        ) => Flow::Stop,
        (Encoding::Sopp, "s_branch") => Flow::Jump(target()?),
        (Encoding::Sopp, name) if name.starts_with("s_cbranch_") => Flow::Branch(target()?),
        (Encoding::Sopk, "s_call_b64") => Flow::Branch(target()?),
        // Indirect jump; `decode` resolves the compiler's far-jump form.
        (Encoding::Sop1, "s_setpc_b64") => Flow::Stop,
        _ => Flow::Next,
    })
}

/// Resolves the far jump compilers emit beyond the reach of a branch offset:
/// `s_getpc_b64 s[n:n+1]`, `s_add_u32|s_sub_u32 sn, sn, literal`, a carry
/// into s(n+1), `s_setpc_b64 s[n:n+1]`, looking back over the straight-line
/// run just decoded. Any other `s_setpc_b64` (e.g. a handover to the next
/// merged stage through registers) gives `None`.
fn far_jump<'a>(
    before: impl Fn(usize) -> Option<&'a Instruction>,
    setpc: &Instruction,
    len: usize,
) -> Result<Option<usize>, ShaderError> {
    let n = setpc.words[0] & 0xFF;
    let mut delta = None;
    let mut at = setpc.offset;
    for _ in 0..4 {
        let Some(prev) = before(at) else {
            break;
        };
        if prev.offset + 4 * prev.words.len() != at {
            break;
        }
        let w = prev.words[0];
        let (sdst, ssrc0, ssrc1) = ((w >> 16) & 0x7F, w & 0xFF, (w >> 8) & 0xFF);
        match (prev.encoding, prev.name()) {
            (Encoding::Sop2, Some(op @ ("s_add_u32" | "s_sub_u32")))
                if sdst == n && ssrc0 == n && ssrc1 == 0xFF && delta.is_none() =>
            {
                // The low dword of a signed 64-bit offset: a backward jump
                // adds a negative one (its high dword is -1).
                let literal = i64::from(prev.words[1] as i32);
                delta = Some(if op == "s_add_u32" { literal } else { -literal });
            }
            (Encoding::Sop1, Some("s_getpc_b64")) if sdst == n => {
                let Some(delta) = delta else { break };
                // s_getpc_b64 yields the address of the instruction after it.
                return usize::try_from(prev.offset as i64 + 4 + delta)
                    .ok()
                    .filter(|&t| t < len)
                    .map(Some)
                    .ok_or(isa(setpc.offset, "far jump target outside the code"));
            }
            _ => {}
        }
        at = prev.offset;
    }
    Ok(None)
}

fn instruction(code: &[u8], offset: usize) -> Result<Instruction, ShaderError> {
    let word = |i: usize| {
        code.get(offset + 4 * i..offset + 4 * i + 4)
            .map(|b| u32::from_le_bytes(b.try_into().expect("4 bytes")))
            .ok_or(isa(offset, "instruction runs past the end of the code"))
    };
    let w = word(0)?;
    let (encoding, opcode, len) = if w >> 31 == 0 {
        let src0 = w & 0x1FF;
        // Literal constant, SDWA, DPP16, DPP8, DPP8 with fetch-inactive.
        let extra = usize::from(matches!(src0, 0xFF | 0xF9 | 0xFA | 0xE9 | 0xEA));
        match w >> 25 {
            0x3F => (Encoding::Vop1, (w >> 9) & 0xFF, 1 + extra),
            0x3E => (Encoding::Vopc, (w >> 17) & 0xFF, 1 + extra),
            op => {
                let mk_ak = name(Encoding::Vop2, op as u16).is_some_and(|n| {
                    matches!(
                        n,
                        "v_madmk_f32"
                            | "v_madak_f32"
                            | "v_fmamk_f32"
                            | "v_fmaak_f32"
                            | "v_madmk_f16"
                            | "v_madak_f16"
                            | "v_fmamk_f16"
                            | "v_fmaak_f16"
                    )
                });
                (Encoding::Vop2, op, 1 + extra.max(usize::from(mk_ak)))
            }
        }
    } else if w >> 30 == 0b10 {
        let literal = |srcs: &[u32]| 1 + usize::from(srcs.contains(&0xFF));
        match w >> 23 {
            0x17D => (Encoding::Sop1, (w >> 8) & 0xFF, literal(&[w & 0xFF])),
            0x17E => (
                Encoding::Sopc,
                (w >> 16) & 0x7F,
                literal(&[w & 0xFF, (w >> 8) & 0xFF]),
            ),
            0x17F => (Encoding::Sopp, (w >> 16) & 0x7F, 1),
            _ if w >> 28 == 0b1011 => {
                let op = (w >> 23) & 0x1F;
                let imm32 = name(Encoding::Sopk, op as u16) == Some("s_setreg_imm32_b32");
                (Encoding::Sopk, op, 1 + usize::from(imm32))
            }
            _ => (
                Encoding::Sop2,
                (w >> 23) & 0x7F,
                literal(&[w & 0xFF, (w >> 8) & 0xFF]),
            ),
        }
    } else {
        let vop3 =
            |w1: u32| 2 + usize::from([w1, w1 >> 9, w1 >> 18].iter().any(|s| s & 0x1FF == 0xFF));
        match w >> 26 {
            0x32 => (Encoding::Vintrp, (w >> 16) & 0x3, 1),
            0x33 => (Encoding::Vop3p, (w >> 16) & 0x7F, vop3(word(1)?)),
            0x35 => (Encoding::Vop3, (w >> 16) & 0x3FF, vop3(word(1)?)),
            0x36 => (Encoding::Ds, (w >> 18) & 0xFF, 2),
            0x37 => {
                let encoding = match (w >> 14) & 3 {
                    0 => Encoding::Flat,
                    1 => Encoding::Scratch,
                    2 => Encoding::Global,
                    _ => return Err(isa(offset, "reserved FLAT segment")),
                };
                (encoding, (w >> 18) & 0x7F, 2)
            }
            0x38 => (Encoding::Mubuf, (w >> 18) & 0x7F | (w >> 25 & 1) << 7, 2),
            0x3A => (
                Encoding::Mtbuf,
                (w >> 16) & 0x7 | (word(1)? >> 21 & 1) << 3,
                2,
            ),
            // Bits 2:1 count extra dwords of non-sequential address registers.
            0x3C => (
                Encoding::Mimg,
                (w >> 18) & 0x7F | (w & 1) << 7,
                2 + (w as usize >> 1 & 3),
            ),
            0x3D => (Encoding::Smem, (w >> 18) & 0xFF, 2),
            0x3E => (Encoding::Exp, 0, 2),
            _ => return Err(isa(offset, "unknown encoding")),
        }
    };
    Ok(Instruction {
        offset,
        encoding,
        opcode: opcode as u16,
        words: (0..len).map(word).collect::<Result<_, _>>()?,
    })
}

/// Builds a direct O(1) opcode lookup table at compile time from a sorted
/// `(opcode, name)` slice.
const fn lut<const N: usize>(entries: &[(u16, &'static str)]) -> [Option<&'static str>; N] {
    let mut out = [None; N];
    let mut i = 0;
    while i < entries.len() {
        let (op, label) = entries[i];
        assert!((op as usize) < N, "opcode exceeds LUT capacity");
        out[op as usize] = Some(label);
        i += 1;
    }
    out
}

const SOP2_LUT: [Option<&'static str>; 64] = lut(opcodes::SOP2);
const SOPK_LUT: [Option<&'static str>; 32] = lut(opcodes::SOPK);
const SOP1_LUT: [Option<&'static str>; 80] = lut(opcodes::SOP1);
const SOPC_LUT: [Option<&'static str>; 24] = lut(opcodes::SOPC);
const SOPP_LUT: [Option<&'static str>; 48] = lut(opcodes::SOPP);
const SMEM_LUT: [Option<&'static str>; 176] = lut(opcodes::SMEM);
const VOP2_LUT: [Option<&'static str>; 64] = lut(opcodes::VOP2);
const VOP1_LUT: [Option<&'static str>; 112] = lut(opcodes::VOP1);
const VOPC_LUT: [Option<&'static str>; 256] = lut(opcodes::VOPC);
const VOP3_LUT: [Option<&'static str>; 900] = lut(opcodes::VOP3);
const VOP3P_LUT: [Option<&'static str>; 40] = lut(opcodes::VOP3P);
const VINTRP_LUT: [Option<&'static str>; 4] = lut(opcodes::VINTRP);
const DS_LUT: [Option<&'static str>; 256] = lut(opcodes::DS);
const MUBUF_LUT: [Option<&'static str>; 144] = lut(opcodes::MUBUF);
const MTBUF_LUT: [Option<&'static str>; 16] = lut(opcodes::MTBUF);
const MIMG_LUT: [Option<&'static str>; 240] = lut(opcodes::MIMG);
const FLAT_LUT: [Option<&'static str>; 104] = lut(opcodes::FLAT);
const GLOBAL_LUT: [Option<&'static str>; 104] = lut(opcodes::GLOBAL);
const SCRATCH_LUT: [Option<&'static str>; 40] = lut(opcodes::SCRATCH);

#[inline]
fn name(encoding: Encoding, opcode: u16) -> Option<&'static str> {
    let (table, op): (&[Option<&'static str>], u16) = match encoding {
        Encoding::Sop2 => (&SOP2_LUT, opcode),
        Encoding::Sopk => (&SOPK_LUT, opcode),
        Encoding::Sop1 => (&SOP1_LUT, opcode),
        Encoding::Sopc => (&SOPC_LUT, opcode),
        Encoding::Sopp => (&SOPP_LUT, opcode),
        Encoding::Smem => (&SMEM_LUT, opcode),
        Encoding::Vop2 => (&VOP2_LUT, opcode),
        Encoding::Vop1 => (&VOP1_LUT, opcode),
        Encoding::Vopc => (&VOPC_LUT, opcode),
        // VOP3 also encodes the VOPC, VOP2 and VOP1 opcodes at fixed bases.
        Encoding::Vop3 => match opcode {
            0x000..0x100 => (&VOPC_LUT, opcode),
            0x100..0x140 => (&VOP2_LUT, opcode - 0x100),
            0x180..0x200 => (&VOP1_LUT, opcode - 0x180),
            _ => (&VOP3_LUT, opcode),
        },
        Encoding::Vop3p => (&VOP3P_LUT, opcode),
        Encoding::Vintrp => (&VINTRP_LUT, opcode),
        Encoding::Ds => (&DS_LUT, opcode),
        Encoding::Mubuf => (&MUBUF_LUT, opcode),
        Encoding::Mtbuf => (&MTBUF_LUT, opcode),
        Encoding::Mimg => (&MIMG_LUT, opcode),
        Encoding::Exp => return Some("exp"),
        Encoding::Flat => (&FLAT_LUT, opcode),
        Encoding::Global => (&GLOBAL_LUT, opcode),
        Encoding::Scratch => (&SCRATCH_LUT, opcode),
    };
    table.get(usize::from(op)).copied().flatten()
}

fn isa(offset: usize, reason: &'static str) -> ShaderError {
    ShaderError::Isa { offset, reason }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opcode_lut_matches_binary_search_for_all_encodings() {
        use opcodes as t;
        let check = |enc: Encoding, table: &[(u16, &'static str)], max_op: u16| {
            for op in 0..=max_op {
                let expected = table
                    .binary_search_by_key(&op, |&(o, _)| o)
                    .ok()
                    .map(|i| table[i].1);
                assert_eq!(name(enc, op), expected, "mismatch for {enc:?} op={op:#x}");
            }
        };
        check(Encoding::Sop2, t::SOP2, 0x40);
        check(Encoding::Sopk, t::SOPK, 0x20);
        check(Encoding::Sop1, t::SOP1, 0x50);
        check(Encoding::Sopc, t::SOPC, 0x18);
        check(Encoding::Sopp, t::SOPP, 0x30);
        check(Encoding::Smem, t::SMEM, 0xb0);
        check(Encoding::Vop2, t::VOP2, 0x40);
        check(Encoding::Vop1, t::VOP1, 0x70);
        check(Encoding::Vopc, t::VOPC, 0x100);
        check(Encoding::Vop3p, t::VOP3P, 0x28);
        check(Encoding::Vintrp, t::VINTRP, 0x04);
        check(Encoding::Ds, t::DS, 0x100);
        check(Encoding::Mubuf, t::MUBUF, 0x90);
        check(Encoding::Mtbuf, t::MTBUF, 0x10);
        check(Encoding::Mimg, t::MIMG, 0xf0);
        check(Encoding::Flat, t::FLAT, 0x68);
        check(Encoding::Global, t::GLOBAL, 0x68);
        check(Encoding::Scratch, t::SCRATCH, 0x28);
        // VOP3 aliases VOPC/VOP2/VOP1 at fixed bases plus its own range up to 0x380.
        for op in 0..=0x390u16 {
            let (tbl, adj) = match op {
                0x000..0x100 => (t::VOPC, op),
                0x100..0x140 => (t::VOP2, op - 0x100),
                0x180..0x200 => (t::VOP1, op - 0x180),
                _ => (t::VOP3, op),
            };
            let expected = tbl.binary_search_by_key(&adj, |&(o, _)| o).ok().map(|i| tbl[i].1);
            assert_eq!(name(Encoding::Vop3, op), expected, "Vop3 mismatch at {op:#x}");
        }
        assert_eq!(name(Encoding::Exp, 0), Some("exp"));
    }

    #[test]
    fn valu_dwords_matches_split_for_all_valu_opcodes() {
        for &(op, label) in opcodes::VOP1
            .iter()
            .chain(opcodes::VOP2)
            .chain(opcodes::VOPC)
            .chain(opcodes::VOP3)
            .chain(opcodes::VOP3P)
        {
            let _ = op;
            let got = fields::valu_dwords(label);
            let parts: Vec<&str> = label.split('_').collect();
            let expected = match label {
                "v_lshlrev_b64" | "v_lshrrev_b64" | "v_ashrrev_i64" => (2, [1, 2, 2]),
                "v_ldexp_f64" | "v_trig_preop_f64" | "v_cmp_class_f64" | "v_cmpx_class_f64" => {
                    (2, [2, 1, 2])
                }
                "v_mad_u64_u32" | "v_mad_i64_i32" => (2, [1, 1, 2]),
                "v_qsad_pk_u16_u8" | "v_mqsad_pk_u16_u8" => (2, [2, 1, 2]),
                "v_mqsad_u32_u8" => (4, [2, 1, 4]),
                "v_frexp_exp_i32_f64" => (1, [2; 3]),
                _ if parts.len() == 4 && parts[1] == "cvt" => {
                    (fields::type_dwords(parts[2]), [fields::type_dwords(parts[3]); 3])
                }
                _ => {
                    let n = fields::type_dwords(parts.last().copied().unwrap_or(""));
                    (n, [n; 3])
                }
            };
            assert_eq!(got, expected, "valu_dwords mismatch for {label}");
        }
    }

    #[test]
    fn decode_handles_branches_and_sorts_by_offset() {
        // Synthetic GFX10 program: s_cbranch_scc1 +2 -> v_add_f32 -> s_endpgm | v_mul_f32 -> s_endpgm
        let words: [u32; 5] = [
            0xBF85_0002, // offset 0:  s_cbranch_scc1 +2 (target offset 12)
            0x0600_0200, // offset 4:  v_add_f32 v0, v0, v1 (VOP2 op 3)
            0xBF81_0000, // offset 8:  s_endpgm
            0x0E00_0200, // offset 12: v_mul_f32 v0, v0, v1 (VOP2 op 7)
            0xBF81_0000, // offset 16: s_endpgm
        ];
        let code: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        let list = decode(&code).expect("decode synthetic program");
        let offsets: Vec<usize> = list.iter().map(|i| i.offset).collect();
        assert_eq!(offsets, vec![0, 4, 8, 12, 16]);
        assert_eq!(list[0].name(), Some("s_cbranch_scc1"));
        assert_eq!(list[2].name(), Some("s_endpgm"));
        assert_eq!(list[4].name(), Some("s_endpgm"));
    }

    #[test]
    fn first_jump_can_look_back_before_the_index_exists() {
        // The compiler's PC-relative jump skips word 5. The back edge
        // targets the prefix decoded before the first jump.
        let words = [
            0xbe80_1f00u32, // s_getpc_b64 s[0:1]
            0x8000_ff00,    // s_add_u32 s0, s0, 20
            20,
            0x8201_8001,    // s_addc_u32 s1, s1, 0
            0xbe80_2000,    // s_setpc_b64 s[0:1]
            0xbf81_0000,
            0xbf84_fff9,    // s_cbranch_scc0 to word 0
            0xbf81_0000,
        ];
        let decoded = decode(&words.map(u32::to_le_bytes).concat()).unwrap();
        assert_eq!(
            decoded.iter().map(|inst| inst.offset).collect::<Vec<_>>(),
            [0, 4, 12, 16, 24, 28]
        );
    }

    #[test]
    fn decode_fills_reachable_holes_and_ignores_a_trailing_payload() {
        // Jump ahead, then branch back into a gap. The back edge to the first
        // instruction must terminate, and the unreachable middle stays absent.
        let mut words = vec![0u32; 4099];
        words[0] = 0xbf82_0fff; // s_branch to word 4096
        words[2] = 0xbf82_fffd; // s_branch to word 0
        words[4096] = 0xbf84_f001; // s_cbranch_scc0 to word 2
        words[4097] = 0xbf81_0000; // s_endpgm
        let mut code: Vec<_> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        let decoded = decode(&code).unwrap();
        assert_eq!(
            decoded.iter().map(|inst| inst.offset).collect::<Vec<_>>(),
            [0, 8, 16384, 16388]
        );
        code.resize(code.len() + 32 * 1024, 0xff);
        assert_eq!(decode(&code).unwrap(), decoded);
    }

    #[test]
    #[ignore = "benchmark"]
    fn benchmark_decode_and_ir_build() {
        use std::time::Instant;
        // 2,000-instruction synthetic GFX10 program (v_add_f32 / v_mul_f32 / v_cvt_f32_u32 + s_endpgm).
        let n = 2_000usize;
        let mut words = Vec::with_capacity(n + 1);
        for i in 0..n {
            let dst = (i % 32) as u32;
            let src1 = ((i + 1) % 32) as u32;
            let src0 = 256 + ((i + 2) % 32) as u32; // VGPR
            let w = match i % 3 {
                0 => (0x03 << 25) | (dst << 17) | (src1 << 9) | src0, // v_add_f32
                1 => (0x07 << 25) | (dst << 17) | (src1 << 9) | src0, // v_mul_f32
                _ => (0x3F << 25) | (dst << 17) | (0x06 << 9) | src0, // v_cvt_f32_u32 (VOP1)
            };
            words.push(w);
        }
        words.push(0xBF81_0000); // s_endpgm
        let code: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();

        let iters = 200usize;
        let t0 = Instant::now();
        let mut count = 0usize;
        for _ in 0..iters {
            let p = crate::ir::build(&code, false, 64).expect("ir::build");
            count += p.blocks[0].insts.len();
        }
        let dt = t0.elapsed();
        std::hint::black_box(count);
        eprintln!(
            "gfx10::decode + ir::build ({iters} x {n} insts): {:.2} ms ({:.2} us/shader)",
            dt.as_secs_f64() * 1e3,
            dt.as_secs_f64() * 1e6 / iters as f64,
        );
    }
}
