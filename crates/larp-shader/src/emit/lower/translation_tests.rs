//! Instruction lowering checks using the image-load fixture's root constants and UAV sink.

use super::int_image_load_tests::{
    dxil_names, dxil_records, emit_image_load_cs, emit_program, image_program, s_mov_b32, vop1,
    vop2, vop3,
};
use crate::emit::validator::Validator;
use crate::ir;
use crate::native::{HwStage, StageIo};

#[test]
fn lowering_retries_share_lane_analysis_only_within_one_program_form() {
    let native = image_program(&[vop1(0x002, 0, 257), vop1(0x001, 0, 0)]); // readfirstlane s0, v1
    let p = ir::build(&native.code, native.wave64, native.vgprs).unwrap();
    let st = crate::structure::structure(&p).unwrap();
    let res = crate::resource::track(&p, &native.layout, native.stage, Some(&st)).unwrap();
    let io = crate::io::raise(&p, &native).unwrap();
    let x = super::Parts {
        native: &native,
        p: &p,
        st: &st,
        io: &io,
        res: &res,
        inputs: Vec::new(),
        outputs: Vec::new(),
        prims: Vec::new(),
        mesh_stride: 0,
    };
    super::with_forced_wave32(|| {
        let shared = super::Shared::of(&x);
        assert!(shared.alike.get().is_none());
        let bad = Default::default();
        let empty = Default::default();
        let attempt = || super::Lower::new(&x, &shared, &bad, &empty, &empty, &empty);
        let first = attempt().alike.expect("native readfirstlane analysis");
        let retry = attempt().alike.unwrap();
        assert!(std::ptr::eq(first, retry));

        let next = super::Shared::of(&x);
        assert!(next.alike.get().is_none());
        assert!(!std::ptr::eq(first, next.alike(&x).unwrap()));
    });
}

// Evaluate the short, straight-line expressions emitted by the helpers
// below. LLVM operand IDs count back from the next value. Keep raw bits so
// sign, NaN payload and the two zeros are observable without a GPU.
fn scalar_bits(build: impl FnOnce(&mut super::Shader, usize) -> super::V) -> u32 {
    let mut shader = super::Shader::new(false);
    let c = shader.entry;
    let result = build(&mut shader, c);
    shader.m.terminate(c, super::Term::Ret);
    let mut values = Vec::<u32>::new();
    let mut constants = 0;
    dxil_records(&shader.m.write(), |block, code, ops| {
        let read = |i: usize| values[values.len() - ops[i] as usize];
        let f = |i| f32::from_bits(read(i));
        let bits = match (block, code) {
            (11, 4) => {
                let n = (ops[0] >> 1) as u32;
                if ops[0] & 1 == 0 { n } else { n.wrapping_neg() }
            }
            (11, 6) => ops[0] as u32,
            (12, 1) => {
                constants = values.len();
                return;
            }
            (12, 2) if ops[2] == super::Bin::Sub as u64 => (f(0) - f(1)).to_bits(),
            (12, 2) if ops[2] == super::Bin::Add as u64 => (f(0) + f(1)).to_bits(),
            (12, 2) if ops[2] == super::Bin::And as u64 => read(0) & read(1),
            (12, 3) if ops[2] == super::Cast::Bitcast as u64 => read(0),
            (12, 28) if ops[2] == u64::from(super::pred::OLE) => u32::from(f(0) <= f(1)),
            (12, 28) if ops[2] == u64::from(super::pred::OGE) => u32::from(f(0) >= f(1)),
            (12, 28) if ops[2] == u64::from(super::pred::NE) => u32::from(read(0) != read(1)),
            (12, 28) if ops[2] == u64::from(super::pred::EQ) => u32::from(read(0) == read(1)),
            (12, 29) => read(usize::from(read(2) == 0)),
            (12, 34) if read(4) == 27 => f(5).floor().to_bits(),
            (12, 10) => return,
            (12, _) => panic!("unexpected scalar instruction {code}: {ops:?}"),
            _ => return,
        };
        values.push(bits);
    });
    match result {
        super::V::Inst(i) => values[constants + i as usize],
        super::V::Const(i) => values[i as usize],
        _ => unreachable!(),
    }
}

#[test]
fn water_fallback_uses_the_guided_taps_ray_flag() {
    for (id, accepted) in [
        (0, 1),
        (0x1fff_ffff, 1),
        (0x2000_0000, 0),
        (0x2000_0001, 0),
        (0xdfff_ffff, 1),
        (0xffff_ffff, 0),
    ] {
        let actual = scalar_bits(|s, c| {
            let id = s.m.i32(id);
            super::water_ray_accepted(s, c, id)
        });
        assert_eq!(actual, accepted, "ray ID {id:#x}");
    }
}

#[test]
fn heap_load_kind_guards_raw_and_constant_reads_on_radeon() {
    use crate::emit::{SLOT_STRIDE_CBV, VIEW_INTEGER, VIEW_SIGNED, VIEW_STRIDE_BITS};
    for (amd, word, expected) in [
        (true, 0, (0, 0)),
        (true, SLOT_STRIDE_CBV, (0, 1)),
        (true, 1, (1, 0)),
        (true, 2048, (1, 0)),
        (true, VIEW_INTEGER | VIEW_SIGNED | 4, (1, 0)),
        (false, 0, (0, 1)),
        (false, 16, (1, 0)),
    ] {
        let evaluate = |cbv: bool| {
            scalar_bits(|s, c| {
                let word = s.m.i32(word);
                let mask = s.m.i32(VIEW_STRIDE_BITS);
                let stride = s.m.bin(c, super::Bin::And, word, mask);
                let (raw, marker) = super::heap_load_kind(s, c, stride, amd);
                if cbv {
                    s.m.cmp(c, super::pred::EQ, stride, marker)
                } else {
                    raw
                }
            })
        };
        assert_eq!((evaluate(false), evaluate(true)), expected, "amd={amd}, word={word:#x}");
    }
}

#[test]
fn explicit_format_buffer_loads_use_the_raw_heap_guard() {
    use crate::emit::SLOT_STRIDE_CBV;
    // GFX10 format 1 is R8_UNORM. A four-channel read also synthesizes
    // alpha, so the guard must cover conversion as well as the raw read.
    assert!(super::raw_buffer_handle(true, Some(1)));
    assert!(super::raw_buffer_handle(false, None));
    assert!(!super::raw_buffer_handle(true, None));

    for (stride, active, expected) in [
        (0, None, 0),
        (SLOT_STRIDE_CBV, None, 0),
        (1, None, 1),
        (4, Some(false), 0),
        (4, Some(true), 1),
        (0, Some(true), 0),
        (SLOT_STRIDE_CBV, Some(true), 0),
    ] {
        let actual = scalar_bits(|s, c| {
            let stride = s.m.i32(stride);
            let active = active.map(|enabled| {
                let flag = s.m.i32(u32::from(enabled));
                let zero = s.m.i32(0);
                s.m.cmp(c, super::pred::NE, flag, zero)
            });
            super::raw_heap_load_guard(s, c, stride, active)
        });
        assert_eq!(actual, expected, "stride={stride}, active={active:?}");
    }
}

#[test]
fn ray_start_clamps_before_validation_and_preserves_nan_bits() {
    for x in [
        f32::NEG_INFINITY,
        -3.0,
        -0.0,
        0.0,
        0.25,
        f32::INFINITY,
        f32::from_bits(0xff80_0123),
        f32::from_bits(0x7fc0_1234),
    ] {
        let bits = scalar_bits(|s, c| {
            let input = s.m.i32(x.to_bits());
            super::rayquery::clamp_tmin(s, c, input)
        });
        assert_eq!(bits, if x <= 0.0 { 0 } else { x.to_bits() });
        let start = f32::from_bits(bits);
        assert!(start.is_nan() || start > -1.0);
        assert_eq!(start <= 0.0, x <= 0.0);
    }
}

#[test]
fn round_rpi_handles_both_sides_of_ties_and_large_odd_integers() {
    for x in [
        -8_388_609.0f32,
        -1.5,
        -0.5,
        0.5,
        1.5,
        8_388_609.0,
        16_777_215.0,
    ] {
        for a in [x.next_down(), x, x.next_up()] {
            let bits = scalar_bits(|s, c| {
                let input = s.m.f32(a.to_bits());
                super::round_rpi(s, c, input)
            });
            assert_eq!(
                f32::from_bits(bits) as i32,
                (f64::from(a) + 0.5).floor() as i32,
                "{a}"
            );
        }
    }
}

#[test]
fn move_and_select_modifiers_match_integer_masks() {
    // v_mov_b32 v0, -abs(v1) must clear the sign before flipping it.
    let [lo, hi] = vop3(0x181, 0, 257, 0, 0);
    let mov = emit_image_load_cs(&[lo | 1 << 8, hi | 1 << 29]);
    let [a0, a1] = vop3(0x11b, 6, 257, 255, 0);
    let [x0, x1] = vop3(0x11d, 0, 262, 255, 0);
    let masks = emit_image_load_cs(&[a0, a1, 0x7fff_ffff, x0, x1, 0x8000_0000]);
    assert!(mov == masks, "modified move differs from AND then XOR");

    // v_cndmask_b32 v0, -v1, abs(v2), vcc. The mask is a separate operand.
    let cmp = 0x7c00_0000 | 0xc2 << 17 | 3 << 9 | 128;
    let [lo, hi] = vop3(0x101, 0, 257, 258, 106);
    let selected = emit_image_load_cs(&[cmp, lo | 2 << 8, hi | 1 << 29]);
    let [x0, x1] = vop3(0x11d, 6, 257, 255, 0);
    let [a0, a1] = vop3(0x11b, 7, 258, 255, 0);
    let masks = emit_image_load_cs(&[
        cmp,
        x0,
        x1,
        0x8000_0000,
        a0,
        a1,
        0x7fff_ffff,
        vop2(1, 0, 7, 262),
    ]);
    assert!(
        selected == masks,
        "select modified the wrong arm or used float arithmetic"
    );
}

#[test]
fn modifiers_follow_sdwa_and_dpp_and_keep_output_clamp() {
    // v_mov_b32 v0, -v1 with either SDWA (high word) or DPP (quad permutation).
    // The same selection followed by a separate XOR must give the same DXIL.
    for (src, ext) in [
        (0xf9, 5 << 16 | 6 << 8 | 1),
        (0xfa, 0xff00_0000 | 0xb1 << 8 | 1),
    ] {
        let mov = emit_image_load_cs(&[vop1(1, 0, src), ext | 1 << 20]);
        let [x0, x1] = vop3(0x11d, 0, 262, 255, 0);
        let masks = emit_image_load_cs(&[vop1(1, 6, src), ext, x0, x1, 0x8000_0000]);
        assert!(mov == masks, "wrong modifier order on src0 {src:#x}");
    }

    let cmp = 0x7c00_0000 | 0xc2 << 17 | 3 << 9 | 128;
    let [lo, hi] = vop3(0x101, 0, 257, 258, 106);
    let clamped = emit_image_load_cs(&[cmp, lo | 1 << 15, hi | 1 << 29]);
    assert!(dxil_names(&clamped).iter().any(|n| n == "dx.op.unary.f32"));
}

// hodenbaer's cube-gradient regression from #1498 (8ebc2323).
#[test]
fn cube_gradient_sampling_clamps_the_level_only_for_image_sample_d_cl() {
    // Track the explicit LOD operand of SampleLevel through the generated DXIL.
    // A maximum of the two gradients already exists in both variants.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Value {
        Other,
        Bits(u64),
        Log,
        Clamped,
    }
    let mut validator = Validator::default_path().map(|path| Validator::load(Some(&path)).unwrap());
    for (a16, clamp) in [(false, false), (true, false), (false, true), (true, true)] {
        // The last address carries a distinctive 2.5 minimum, in v8 or
        // the upper half of v4 beside face zero for packed coordinates.
        let mut body: Vec<_> = (12..16).map(|s| s_mov_b32(s, 128)).collect();
        let minimum = 2.5f32.to_bits();
        if a16 {
            body.extend([vop1(1, 4, 255), 0x4100_0000]);
        } else {
            body.extend((0..3).map(|i| vop1(1, 5 + i, u16::from(i))));
            body.extend([vop1(1, 8, 255), minimum]);
        }
        let op = if clamp { 0x23 } else { 0x22 };
        body.extend([
            0x3c << 26 | op << 18 | 1 << 8 | 3 << 3,
            u32::from(a16) << 30 | 3 << 21 | 4 << 16 | 1,
        ]);
        let mut native = image_program(&body);
        native.vgprs = 12;
        let p = ir::build(&native.code, false, native.vgprs).unwrap();
        let mut dxil = emit_program(&native, &p);
        let mut values = Vec::new();
        let mut level = None;
        dxil_records(&dxil, |block, code, ops| {
            if level.is_some() {
                return;
            }
            let read = |i: usize| values[values.len() - ops[i] as usize];
            let value = match (block, code) {
                (11, 4) => Value::Bits(ops[0] >> 1),
                (11, 6) => Value::Bits(ops[0]),
                (11, 3 | 7) => Value::Other,
                (12, 1 | 10 | 11) => return,
                // With constant folding off, the high half is unpacked in DXIL.
                (12, 2) => match (ops[2], read(0), read(1)) {
                    (op, Value::Bits(x), Value::Bits(n)) if op == super::Bin::LShr as u64 => {
                        Value::Bits(x >> (n & 31))
                    }
                    (op, Value::Bits(x), Value::Bits(y)) if op == super::Bin::And as u64 => {
                        Value::Bits(x & y)
                    }
                    _ => Value::Other,
                },
                (12, 3) if ops[2] == super::Cast::Bitcast as u64 => read(0),
                (12, 34) => match read(4) {
                    Value::Bits(23) => Value::Log,
                    Value::Bits(131) if read(5) == Value::Bits(0x4100) => {
                        Value::Bits(minimum.into())
                    }
                    Value::Bits(35) if read(5) == Value::Log => {
                        assert_eq!(read(6), Value::Bits(minimum.into()), "a16={a16}");
                        Value::Clamped
                    }
                    Value::Bits(62) => {
                        level = Some(read(ops.len() - 1));
                        return;
                    }
                    _ => Value::Other,
                },
                (12, _) => Value::Other,
                _ => return,
            };
            values.push(value);
        });
        let expected = if clamp { Value::Clamped } else { Value::Log };
        assert_eq!(level, Some(expected), "a16={a16}, clamp={clamp}");
        if let Some(v) = &mut validator {
            v.validate(&mut dxil).expect("cube gradient DXIL");
        }
    }
}

#[test]
fn array_lod_reads_only_spatial_vgprs() {
    use crate::gfx10::{Fields, Operand};

    let mut validator = Validator::default_path().map(|path| Validator::load(Some(&path)).unwrap());
    for (dim, a16, count) in [(4, false, 1), (5, false, 2), (4, true, 1), (5, true, 1)] {
        // End exactly at v255. A phantom array slice would make IR
        // construction reject the query before the emitter can see it.
        let first = (256_u16 - u16::from(count)) as u8;
        let mut body: Vec<_> = (12..16).map(|s| s_mov_b32(s, 128)).collect();
        for i in 0..count {
            body.push(vop1(0x001, first + i, u16::from(i)));
        }
        body.extend([
            0x3c << 26 | 0x60 << 18 | 1 << 8 | dim << 3,
            u32::from(a16) << 30 | 3 << 21 | 4 << 16 | u32::from(first),
        ]);
        let mut native = image_program(&body);
        native.vgprs = 256;
        native.stage = HwStage::Ps;
        native.io = StageIo::Ps {
            inputs: vec![],
            input_addr: 0,
            db_shader_control: 0,
            cb_shader_mask: 0,
            patches: vec![],
        };
        let p = ir::build(&native.code, false, native.vgprs).unwrap();
        let lod = p.blocks[0]
            .insts
            .iter()
            .find(|i| i.name() == "image_get_lod")
            .unwrap();
        let Fields::Image { addr, .. } = &lod.fields else {
            unreachable!()
        };
        assert!(matches!(addr.as_slice(), [Operand::Vector { reg, dwords }]
            if *reg == first && *dwords == count));
        let mut dxil = emit_program(&native, &p);
        assert!(
            dxil_names(&dxil)
                .iter()
                .any(|n| n == "dx.op.calculateLOD.f32")
        );
        if let Some(v) = &mut validator {
            v.validate(&mut dxil).expect("array LOD DXIL");
        }
    }
}
