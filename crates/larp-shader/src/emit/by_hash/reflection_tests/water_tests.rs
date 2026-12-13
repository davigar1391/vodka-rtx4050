//! The water reflection passes' rules for full-resolution reflections: the resolve's (`CODE`,
//! 9a33a94e28209a2f) and, in `generator`, the tile generator's (5e7cd6d3557a6c35). They
//! exercise the compiled table, without game files.
use super::super::{Feed, code_rules_for, feed_code, lds_rule};

const LEN: usize = 78528;
const FNV: u64 = 0x50dd_1599_dd20_8467;
const S_NOP: u32 = 0xBF80_0000;

/// The rules' stretches: where each starts and its words.
fn stretches() -> Vec<(usize, &'static [u32])> {
    code_rules_for(LEN, FNV)
        .map(|r| (r.from, r.words))
        .collect()
}

/// `words`, which start at `at` in the program, in SP3 syntax; `s_cbranch_vccnz` with its
/// target's place in the program (its word holds the distance in words from the instruction
/// after it). None of these words is an instruction's second.
fn text_at(at: usize, words: &[u32]) -> Vec<String> {
    let branch = |w: u32| w >> 16 == 0xBF87;
    let mut bytes: Vec<u8> = words
        .iter()
        .flat_map(|&w| (if branch(w) { S_NOP } else { w }).to_le_bytes())
        .collect();
    bytes.extend(0xBF81_0000u32.to_le_bytes()); // s_endpgm, so the decoder ends there
    let insts = crate::gfx10::decode(&bytes).unwrap();
    assert_eq!(insts.len(), words.len() + 1);
    let mut out: Vec<String> = insts[..words.len()].iter().map(|i| i.text(true)).collect();
    for (k, &w) in words.iter().enumerate().filter(|(_, w)| branch(**w)) {
        let to = (at + 4 * k + 4).wrapping_add_signed(4 * isize::from(w as u16 as i16));
        out[k] = format!("s_cbranch_vccnz {to:#x}");
    }
    out
}

#[test]
fn the_water_resolve_has_six_stretches_in_its_key() {
    let rules: Vec<_> = code_rules_for(LEN, FNV).collect();
    assert_eq!(
        rules.iter().map(|r| (r.from, r.to)).collect::<Vec<_>>(),
        [
            (0xfc, 0x100),
            (0x114, 0x118),
            (0x1d0, 0x1dc),
            (0x11e8c, 0x11ea8),
            (0x12f90, 0x12f94),
            (0x13058, 0x1305c)
        ]
    );
    let mut occupied = vec![false; LEN];
    let mut expected = Feed(blake3::Hasher::new());
    for r in &rules {
        assert!(r.every_host);
        assert_eq!((r.from % 4, r.to % 4), (0, 0));
        // Only the candidates' stretch is padded: by the title's own `s_nop`.
        let padding = usize::from(r.from == 0x11e8c);
        assert_eq!(r.to, r.from + 4 * (r.words.len() + padding));
        assert!(!occupied[r.from..r.to].contains(&true));
        occupied[r.from..r.to].fill(true);
        for v in [
            1,
            LEN as u64,
            FNV,
            r.from as u64,
            r.to as u64,
            r.words.len() as u64,
        ] {
            expected.u64(v);
        }
        for &word in r.words {
            expected.u32(word);
        }
        expected.bool(true);
    }
    // No shared memory of its own, and the program's cache key takes exactly these rules.
    assert_eq!(lds_rule(LEN, FNV), None);
    let mut actual = Feed(blake3::Hasher::new());
    assert!(feed_code(&mut actual, LEN, FNV));
    assert_eq!(actual.0.finalize(), expected.0.finalize());
    for (len, fnv) in [(LEN + 4, FNV), (LEN, FNV ^ 1)] {
        assert_eq!(code_rules_for(len, fnv).count(), 0);
    }
}

#[test]
fn the_water_resolve_words_are_these_instructions() {
    let text: Vec<(usize, Vec<String>)> = stretches()
        .into_iter()
        .map(|(at, words)| (at, text_at(at, words)))
        .collect();
    let expected: [(usize, &[&str]); 6] = [
        (0xfc, &["s_sub_i32 s90, 2, s75"]),
        (0x114, &["s_lshl_b32 s89, s90, 1"]),
        (
            0x1d0,
            &[
                "v_lshlrev_b32 v1, s90, v11",
                "v_lshlrev_b32 v0, s90, v10",
                "s_mul_i32 s2, s74, s89",
            ],
        ),
        (
            0x11e8c,
            &[
                "s_and_b64 vcc, exec, s[6:7]",
                "v_cvt_u32_f32 v14, v14",
                "v_cvt_u32_f32 v15, v15",
                "s_cbranch_vccnz 0x11f48",
                "v_lshrrev_b32 v14, 1, v14",
                "v_lshrrev_b32 v15, 1, v15",
            ],
        ),
        (0x12f90, &["v_add_nc_u32 v6, s90, v0"]),
        (0x13058, &["v_add_nc_u32 v1, s90, v1"]),
    ];
    assert_eq!(text.len(), expected.len());
    for ((at, got), (want_at, want)) in text.iter().zip(expected) {
        assert_eq!(*at, want_at);
        assert_eq!(got, want, "at {at:#x}");
    }
}

/// The registers the rules' instructions name, by name.
#[derive(Default)]
struct Regs(std::collections::HashMap<String, u32>);

impl Regs {
    fn get(&self, op: &str) -> u32 {
        match op.parse::<u32>() {
            Ok(n) => n,
            Err(_) => *self.0.get(op).unwrap_or_else(|| panic!("operand {op}")),
        }
    }

    fn set(&mut self, name: &str, value: u32) {
        self.0.insert(name.to_owned(), value);
    }

    /// One of the rules' integer instructions (the only kinds they have besides the mask,
    /// the conversions and the branch).
    fn run(&mut self, text: &str) {
        let (name, ops) = text.split_once(' ').unwrap();
        let ops: Vec<&str> = ops.split(", ").collect();
        let (a, b) = (self.get(ops[1]), self.get(ops[2]));
        let r = match name {
            "s_sub_i32" => a.wrapping_sub(b),
            "s_lshl_b32" => a << (b & 31),
            "s_mul_i32" => a.wrapping_mul(b),
            // dst = b << a, dst = b >> a
            "v_lshlrev_b32" => b << (a & 31),
            "v_lshrrev_b32" => b >> (a & 31),
            "v_add_nc_u32" => a.wrapping_add(b),
            _ => panic!("instruction {text}"),
        };
        self.set(ops[0], r);
    }
}

/// The pixel of each of the four passes and of each of the four stores for the thread
/// coordinate `(x, y)`, with the select `s75` (1 at half resolution, 2 at full): the rules'
/// instructions in the program's order, around the title's own (the offset table at 0x131e0
/// read with the index `s2`, the pixel `(s0 + v0, s1 + v1)` at 0x210 and 0x214, the stores
/// at `(v0, v1)`, `(v6, v1)`, then after 0x13058 `(v0, v1)` and `(v6, v1)`).
fn pixels(s75: u32, x: u32, y: u32) -> ([(u32, u32); 4], [(u32, u32); 4]) {
    const OFFSETS: [(u32, u32); 4] = [(0, 0), (1, 0), (0, 1), (1, 1)];
    let rule = |at: usize| -> Vec<String> {
        let (_, words) = stretches().into_iter().find(|s| s.0 == at).unwrap();
        text_at(at, words)
    };
    let mut r = Regs::default();
    r.set("s75", s75);
    r.set("v10", x);
    r.set("v11", y);
    for at in [0xfc, 0x114] {
        r.run(&rule(at)[0]);
    }
    let head = rule(0x1d0);
    r.run(&head[0]);
    r.run(&head[1]);
    let mut passes = [(0, 0); 4];
    for (k, pass) in passes.iter_mut().enumerate() {
        r.set("s74", k as u32);
        r.run(&head[2]); // 0x1d8, the head of the passes' loop
        let index = r.get("s2") as usize;
        assert_eq!(index % 2, 0, "the table's entries are two words");
        let d = OFFSETS[index / 2];
        *pass = (d.0 + r.get("v0"), d.1 + r.get("v1"));
    }
    let mut stores = [(0, 0); 4];
    r.run(&rule(0x12f90)[0]);
    stores[0] = (r.get("v0"), r.get("v1"));
    stores[1] = (r.get("v6"), r.get("v1"));
    r.run(&rule(0x13058)[0]);
    stores[2] = (r.get("v0"), r.get("v1"));
    stores[3] = (r.get("v6"), r.get("v1"));
    (passes, stores)
}

/// At half resolution a texel is its quad of pixels, as in the title's code; at full
/// resolution the four passes and the four stores are the texel's own pixel.
#[test]
fn a_water_texel_is_its_quad_at_half_resolution_and_its_pixel_at_full() {
    for (x, y) in [
        (0, 0),
        (1, 0),
        (7, 3),
        (640, 359),
        (1279, 719),
        (2559, 1439),
    ] {
        let quad = [
            (2 * x, 2 * y),
            (2 * x + 1, 2 * y),
            (2 * x, 2 * y + 1),
            (2 * x + 1, 2 * y + 1),
        ];
        assert_eq!(pixels(1, x, y), (quad, quad));
        assert_eq!(pixels(2, x, y), ([(x, y); 4], [(x, y); 4]));
    }
}

/// A candidate of the history: with the title's code `uint(0.5 * float(p))` at either
/// ratio; with the rule the pixel itself at full resolution, and at half resolution the
/// conversion and a shift, which is the title's number for every whole value that is not
/// negative.
#[test]
fn a_water_history_candidate_is_halved_at_half_resolution_only() {
    let words = stretches().into_iter().find(|s| s.0 == 0x11e8c).unwrap().1;
    let text = text_at(0x11e8c, words);
    // The mask, the conversions and the branch come first: at full resolution (`s[6:7]`
    // is every lane's) the shifts are not reached.
    assert_eq!(text[3], "s_cbranch_vccnz 0x11f48");
    assert!(text[..3].iter().all(|t| !t.starts_with("v_lshrrev_b32")));
    for p in (0..4096u32).chain([8191, 16383, 65535, (1 << 24) - 1]) {
        let title = (0.5f32 * p as f32) as u32;
        let converted = (p as f32) as u32;
        assert_eq!(converted, p);
        let mut r = Regs::default();
        r.set("v14", converted);
        r.set("v15", converted);
        r.run(&text[4]);
        r.run(&text[5]);
        assert_eq!((r.get("v14"), r.get("v15")), (title, title));
    }
}

/// The water tile generator's rules (`CODE`, 5e7cd6d3557a6c35): its count at +64 at full
/// resolution.
mod generator {
    use super::super::super::{Feed, code_rules_for, feed_code};

    const LEN: usize = 1344;
    const FNV: u64 = 0x837b_25ca_afc3_cdd5;

    fn rules() -> Vec<(usize, usize, &'static [u32])> {
        code_rules_for(LEN, FNV)
            .map(|r| (r.from, r.to, r.words))
            .collect()
    }

    #[test]
    fn the_water_generator_has_three_stretches_in_its_key() {
        assert_eq!(
            rules().iter().map(|r| (r.0, r.1)).collect::<Vec<_>>(),
            [(0x174, 0x188), (0x1b8, 0x1c4), (0x1d0, 0x1d8)]
        );
        let mut expected = Feed(blake3::Hasher::new());
        for r in code_rules_for(LEN, FNV) {
            assert!(r.every_host);
            // Only the first stretch is padded (the title's test of the widths, left out).
            let padding = if r.from == 0x174 { 3 } else { 0 };
            assert_eq!(r.to, r.from + 4 * (r.words.len() + padding));
            for v in [
                1,
                LEN as u64,
                FNV,
                r.from as u64,
                r.to as u64,
                r.words.len() as u64,
            ] {
                expected.u64(v);
            }
            for &word in r.words {
                expected.u32(word);
            }
            expected.bool(true);
        }
        let mut actual = Feed(blake3::Hasher::new());
        assert!(feed_code(&mut actual, LEN, FNV));
        assert_eq!(actual.0.finalize(), expected.0.finalize());
        for (len, fnv) in [(LEN + 4, FNV), (LEN, FNV ^ 1)] {
            assert_eq!(code_rules_for(len, fnv).count(), 0);
        }
    }

    /// The instructions of `words` (the branch's word apart: its distance is checked by hand).
    fn text(words: &[u32]) -> Vec<String> {
        let mut bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        bytes.extend(0xBF81_0000u32.to_le_bytes()); // s_endpgm, so the decoder ends there
        let insts = crate::gfx10::decode(&bytes).unwrap();
        insts[..insts.len() - 1]
            .iter()
            .map(|i| i.text(true))
            .collect()
    }

    #[test]
    fn the_water_generator_words_are_these_instructions() {
        let rules = rules();
        assert_eq!(
            text(rules[0].2),
            ["s_cmp_ge_u32 s2, s24", "s_cselect_b32 s40, 2, 0"]
        );
        assert_eq!(
            text(rules[1].2),
            [
                "s_bcnt1_i32_b64 s41, s[2:3]",
                "s_lshl_b32 s41, s41, s40",
                "v_mov_b32 v4, s41"
            ]
        );
        assert_eq!(text(&rules[2].2[..1]), ["s_cmp_lg_u32 s40, 0"]);
        // s_cbranch_scc1: the distance in words from the instruction after it, to 0x248
        // (the count of four groups a tile at +0, where the title's branch at 0x184 went).
        let branch = rules[2].2[1];
        assert_eq!(branch >> 16, 0xBF85);
        assert_eq!(0x1d4 + 4 + 4 * usize::from(branch as u16), 0x248);
    }

    /// What +64 takes for `tiles` water tiles of one wave, and whether the rest of the
    /// half-resolution part runs, for the reflections' and the screen's widths: a model of
    /// the instructions the test above decodes, not a run of the words.
    fn at_64(trace: f32, screen: f32, tiles: u32) -> (u32, bool) {
        let (s2, s24) = (trace.to_bits(), screen.to_bits());
        let s40 = if s2 >= s24 { 2 } else { 0 }; // s_cmp_ge_u32, s_cselect_b32
        assert_eq!(s2 >= s24, trace >= screen); // (the title's test was v_cmp_ge_f32)
        let s41 = tiles << s40; // s_bcnt1_i32_b64, s_lshl_b32
        (s41, s40 == 0) // s_cmp_lg_u32 s40, 0 and s_cbranch_scc1
    }

    #[test]
    fn the_water_resolve_count_is_four_groups_a_tile_at_full_resolution_only() {
        for tiles in [1, 7, 64] {
            // Half resolution: the title's own count, and its second list and +96 as before.
            assert_eq!(at_64(960.0, 1920.0, tiles), (tiles, true));
            assert_eq!(at_64(1280.0, 2560.0, tiles), (tiles, true));
            // Full resolution: as +0 counts (`s_lshl_b32 s2, s2, 2` at 0x274), nothing else.
            assert_eq!(at_64(1920.0, 1920.0, tiles), (tiles << 2, false));
            assert_eq!(at_64(3840.0, 3840.0, tiles), (tiles << 2, false));
        }
    }

    /// The rule adds a scalar branch, with which a form with the two host waves exchanging lane
    /// masks around group barriers would translate first: the program is named for the form it
    /// has had, each host wave a wave of its own.
    #[test]
    fn the_water_generator_keeps_host_waves_of_their_own() {
        use super::super::super::{Rule, WHOLE};
        let named: Vec<Rule> = WHOLE
            .iter()
            .filter(|e| e.0 == 0x5e7c_d6d3_557a_6c35)
            .map(|e| e.1)
            .collect();
        assert_eq!(named, [Rule::LocalWaves]);
    }
}
