//! The tiled cascade shadow programs' three cases (our VIctory commit 077f9da, Bruno Magalhães),
//! as small programs of GFX10 words: an early-out through a far jump, scalar phis that only pass
//! one value on, and a scalar pair parked in lanes that hold other scalars elsewhere.

use super::*;

const S_ENDPGM: u32 = 0xBF81_0000;

/// The IR of `words` (a wave64 program that ends with `s_endpgm`).
fn built(words: &[u32]) -> Program {
    built_on(words, true)
}

fn built_on(words: &[u32], wave64: bool) -> Program {
    let mut words = words.to_vec();
    words.push(S_ENDPGM);
    let code: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    build(&code, wave64, 16).expect("ir::build")
}

fn branches_named(p: &Program, name: &str) -> usize {
    p.blocks
        .iter()
        .filter(|b| b.insts.last().is_some_and(|i| i.name() == name))
        .count()
}

/// A program that leaves early when no lane is below s0, as the console's compiler does when
/// the end of the program is too far for a branch: `s_cbranch_execnz` over a far jump to the
/// end. `extra` are words that go into the far jump's block before it, and `work_at_end` puts an
/// instruction between the jump's target and the end of the program. After it a store that
/// every lane that is still running makes.
fn far_early_out(extra: &[u32], work_at_end: bool) -> Program {
    let rest = [
        0x7E02_0281, // v_mov_b32 v1, 1
        0x3404_0082, // v_lshlrev_b32 v2, 2, v0
        0x38 << 26 | 0x1C << 18 | 1 << 12,
        0x80 << 24 | 2 << 16 | 1 << 8 | 2, // buffer_store_dword v1, v2, s[8:11], 0 offen
    ];
    let jump = [
        0xBE8E_1F00, // s_getpc_b64 s[14:15]
        0x800E_FF0E,
        4 * (4 + rest.len() as u32), // s_add_u32 s14, s14, the way to the end
        0x820F_800F,                 // s_addc_u32 s15, s15, 0
        0xBE80_200E,                 // s_setpc_b64 s[14:15]
    ];
    let mut words = vec![
        0x7D88_0000,                                     // v_cmp_gt_u32 vcc, s0, v0
        0xBE8C_246A,                                     // s_and_saveexec_b64 s[12:13], vcc
        0xBF89_0000 | (extra.len() + jump.len()) as u32, // s_cbranch_execnz over the jump
    ];
    words.extend_from_slice(extra);
    words.extend_from_slice(&jump);
    words.extend_from_slice(&rest);
    if work_at_end {
        words.push(0x7E06_0281); // v_mov_b32 v3, 1
    }
    built(&words)
}

#[test]
fn a_far_early_out_is_left_out_by_both_stripped_forms() {
    let p = far_early_out(&[], false);
    assert_eq!(branches_named(&p, "s_cbranch_execnz"), 1);
    // (with the marks of the programs that keep their left-out branches, too: this branch has
    // none, its instruction goes)
    for gone in [false, true] {
        let forms = with_gone(gone, || {
            [
                ("early-outs", without_early_outs(&p)),
                ("skips", without_skips(&p, false)),
                ("deep", without_skips(&p, true)),
            ]
        });
        for (name, form) in forms {
            let form = form
                .unwrap_or_else(|| panic!("without {name}, gone {gone}: the far early-out stays"));
            assert_eq!(
                branches_named(&form, "s_cbranch_execnz"),
                0,
                "without {name}, gone {gone}"
            );
        }
    }
}

#[test]
fn what_follows_a_left_out_far_early_out_is_the_code_every_lane_runs() {
    let p = far_early_out(&[], false);
    let form = without_early_outs(&p).expect("left out");
    let stores = |p: &Program| {
        let store = |b: &Block| b.insts.iter().any(|i| i.name() == "buffer_store_dword");
        p.blocks.iter().position(store).expect("the store")
    };
    let b = stores(&form);
    assert!(form.blocks[b].preds.len() == 1, "reached by one way only");
    let before = form.blocks[b].preds[0];
    assert_eq!(form.blocks[before].exit, Exit::Jump(b));
    assert!(left(&form).is_empty());
}

#[test]
fn a_far_jump_that_does_work_is_not_an_early_out() {
    for (name, p) in [
        ("work in the jump", far_early_out(&[0xBE94_0385], false)), // s_mov_b32 s20, 5
        ("work at the target", far_early_out(&[], true)),
    ] {
        assert_eq!(branches_named(&p, "s_cbranch_execnz"), 1, "{name}");
        assert!(without_early_outs(&p).is_none(), "{name}");
        assert!(without_skips(&p, false).is_none(), "{name}");
        assert!(without_skips(&p, true).is_none(), "{name}");
    }
}

/// `if (t < s0) { park s[20:21]; if (s1 == 0) {..} else {..}; take it back }` and a read of
/// s[20:21] after the join, as the console's compiler leaves a parked scalar across an inner
/// branch. `then` is the inner branch's first arm; the second one leaves the parked scalar alone.
fn parked_across_an_inner_branch(then: u32) -> Program {
    let body = [
        0xBE96_0414, // s_mov_b64 s[22:23], s[20:21]
        0xBF06_8001, // s_cmp_eq_u32 s1, 0
        0xBF85_0002, // s_cbranch_scc1 to the second arm
        then,
        0xBF82_0001, // s_branch to the join
        0xBE98_0382, // s_mov_b32 s24, 2
        0xBE94_0416, // s_mov_b64 s[20:21], s[22:23]
    ];
    let mut words = vec![
        0xBE94_0406,                     // s_mov_b64 s[20:21], s[6:7]
        0x7D88_0000,                     // v_cmp_gt_u32 vcc, s0, v0
        0xBE8C_246A,                     // s_and_saveexec_b64 s[12:13], vcc
        0xBF88_0000 | body.len() as u32, // s_cbranch_execz past the body
    ];
    words.extend_from_slice(&body);
    words.extend_from_slice(&[
        0xBEFE_040C, // s_mov_b64 exec, s[12:13]
        0x7E02_0214, // v_mov_b32 v1, s20
    ]);
    built(&words)
}

#[test]
fn a_skip_whose_scalars_pass_an_inner_branch_unchanged_is_left_out() {
    // (s22 comes back through a phi of the inner join whose two arguments are copies of one
    // value: only `deep` follows it)
    let p = parked_across_an_inner_branch(0xBE96_0314); // s_mov_b32 s22, s20
    assert_eq!(branches_named(&p, "s_cbranch_execz"), 1);
    assert!(without_skips(&p, false).is_none());
    let deep = without_skips(&p, true).expect("left out");
    assert_eq!(branches_named(&deep, "s_cbranch_execz"), 0);
}

#[test]
fn a_skip_whose_scalar_an_inner_branch_changes_is_kept() {
    let p = parked_across_an_inner_branch(0xBE96_0387); // s_mov_b32 s22, 7
    assert_eq!(branches_named(&p, "s_cbranch_execz"), 1);
    for gone in [false, true] {
        assert!(
            with_gone(gone, || without_skips(&p, false)).is_none(),
            "gone {gone}"
        );
        assert!(
            with_gone(gone, || without_skips(&p, true)).is_none(),
            "gone {gone}"
        );
    }
}

#[test]
fn a_skip_whose_scalars_pass_an_inner_branch_unchanged_is_left_out_as_a_mark_too() {
    let p = parked_across_an_inner_branch(0xBE96_0314); // s_mov_b32 s22, s20
    assert!(with_gone(true, || without_skips(&p, false)).is_none());
    let deep = with_gone(true, || without_skips(&p, true)).expect("left out");
    assert_eq!(left(&deep).len(), 1);
}

#[test]
fn a_stripped_region_only_leaks_exec_when_its_write_reaches_the_reader() {
    // Both programs restore all lanes. Only the first passes EXEC out of
    // the marked region to the two vector instructions in the next block.
    for (inside, outside, leaks) in [
        (0xBEFE_040C, 0xBE98_0382, true),
        (0xBE98_0382, 0xBEFE_040C, false),
    ] {
        let p = built(&[
            0x7D88_0000, // v_cmp_gt_u32 vcc, s0, v0
            0xBE8C_246A, // s_and_saveexec_b64 s[12:13], vcc
            0xBF88_0001, // s_cbranch_execz past one instruction
            inside,
            outside,
            0x7E02_0281, // v_mov_b32 v1, 1
            0x7E04_0281, // v_mov_b32 v2, 1
        ]);
        let Exit::Branch { not_taken, .. } = p.blocks[0].exit else { panic!("branch") };
        let form = with_gone(true, || strip(&p, vec![(0, not_taken)])).unwrap();
        assert_eq!(left(&form).len(), 1);
        let st = crate::structure::structure(&form).unwrap();
        assert_eq!(st.leaks.contains(&0), leaks);
    }
}

/// `if (t < s0) { s20 = a lane's value; loop s21 times }` where the loop is bounded by a scalar
/// counter, in front of a region that reads a lane and has a loop.
fn a_loop_bounded_by_a_counter() -> Program {
    let words = [
        0x7D88_0000,          // v_cmp_gt_u32 vcc, s0, v0
        0xBE8C_246A,          // s_and_saveexec_b64 s[12:13], vcc
        0xBF88_0000 | 5,      // s_cbranch_execz past the body
        0x7E28_0501,          // v_readfirstlane_b32 s20, v1
        0xBE95_0380,          // s_mov_b32 s21, 0
        0x8015_8115,          // s_add_u32 s21, s21, 1
        0xBF0A_1415,          // s_cmp_lt_u32 s21, s20
        0xBF85_0000 | 0xFFFD, // s_cbranch_scc1 back to the add
        0xBEFE_040C,          // s_mov_b64 exec, s[12:13]
    ];
    built(&words)
}

#[test]
fn a_skip_before_a_counted_loop_that_reads_a_lane_is_left_out_only_where_named() {
    let p = a_loop_bounded_by_a_counter();
    assert_eq!(branches_named(&p, "s_cbranch_execz"), 1);
    let plain = without_skips(&p, true);
    assert!(
        plain.is_none(),
        "the cautious half of the stall guard keeps it"
    );
    let only_marks = with_gone(true, || without_skips(&p, true));
    assert!(only_marks.is_none(), "marks alone do not open the guard");
    let marked = with_gone(true, || with_loops_open(true, || without_skips(&p, true)))
        .expect("left out, as a mark");
    assert_eq!(left(&marked).len(), 1);
    let (open, _) = without_stall_guard(|| without_skips(&p, true));
    assert!(open.is_some(), "the guard is what kept it");
}

/// `v_writelane_b32 vN, sX, K`.
fn writelane(n: u32, x: u32, lane: u32) -> Vec<u32> {
    vec![0xD761_0000 | n, (128 + lane) << 9 | x]
}

/// `v_readlane_b32 sX, vN, K`.
fn readlane(x: u32, n: u32, lane: u32) -> Vec<u32> {
    vec![0xD760_0000 | x, (128 + lane) << 9 | (256 + n)]
}

fn parked(words: &[Vec<u32>]) -> Program {
    built(&words.concat())
}

fn instructions<'a>(p: &'a Program, name: &str) -> Vec<&'a Inst> {
    p.blocks
        .iter()
        .flat_map(|b| &b.insts)
        .filter(|i| i.name() == name)
        .collect()
}

fn regs<T>(of: &[(Reg, T)]) -> Vec<Reg> {
    of.iter().map(|r| r.0).collect()
}

#[test]
fn a_pair_parked_in_lanes_that_hold_other_scalars_elsewhere_moves_as_a_pair() {
    // s[20:21] goes into lanes 4 and 5 of v10 and comes back into s[22:23]; later lane 4
    // holds s30 for a while: no lane of the two is the pair's alone
    let p = parked(&[
        writelane(10, 20, 4),
        writelane(10, 21, 5),
        vec![0x7E04_0281], // v_mov_b32 v2, 1
        readlane(22, 10, 4),
        readlane(23, 10, 5),
        writelane(10, 30, 4),
        readlane(31, 10, 4),
    ]);
    let wide = instructions(&p, "s_mov_b64");
    let [save, restore] = wide[..] else {
        panic!("one pair save and one pair restore: {} moves", wide.len())
    };
    assert_eq!(regs(&save.reads), [Reg::S(20), Reg::S(21)]);
    assert_eq!(regs(&restore.writes), [Reg::S(22), Reg::S(23)]);
    assert_eq!(regs(&restore.reads), regs(&save.writes));
    // the single scalar has its own lane register, not the pair's
    let narrow = instructions(&p, "s_mov_b32");
    let lone_save = narrow
        .iter()
        .find(|i| regs(&i.reads) == [Reg::S(30)])
        .expect("the save of s30");
    let lone_restore = narrow
        .iter()
        .find(|i| regs(&i.writes) == [Reg::S(31)])
        .expect("the restore into s31");
    assert_eq!(regs(&lone_restore.reads), regs(&lone_save.writes));
    assert!(
        regs(&lone_save.writes)
            .iter()
            .all(|r| !regs(&save.writes).contains(r))
    );
}

#[test]
fn a_pair_parked_for_a_wave32_program_stays_two_scalars() {
    let words = [
        writelane(10, 20, 4),
        writelane(10, 21, 5),
        vec![0x7E04_0281], // v_mov_b32 v2, 1
        readlane(22, 10, 4),
        readlane(23, 10, 5),
        writelane(10, 30, 4),
        readlane(31, 10, 4),
    ];
    let p = built_on(&words.concat(), false);
    assert!(instructions(&p, "s_mov_b64").is_empty());
    assert_eq!(instructions(&p, "s_mov_b32").len(), 6);
}

#[test]
fn a_parked_pair_another_save_or_restore_shares_stays_two_scalars() {
    let cases = [
        (
            "a lone restore of the lane",
            vec![
                writelane(10, 20, 4),
                writelane(10, 21, 5),
                readlane(22, 10, 4),
                readlane(23, 10, 5),
                readlane(24, 10, 4),
            ],
        ),
        (
            "another save of the lane on one path to the restore",
            vec![
                writelane(10, 20, 4),
                writelane(10, 21, 5),
                vec![0xBF06_8001, 0xBF85_0002], // s_cmp_eq_u32 s1, 0 and s_cbranch_scc1 over the save
                writelane(10, 30, 4),
                readlane(22, 10, 4),
                readlane(23, 10, 5),
            ],
        ),
    ];
    for (name, words) in cases {
        let p = parked(&words);
        assert!(instructions(&p, "s_mov_b64").is_empty(), "{name}");
        assert!(!instructions(&p, "s_mov_b32").is_empty(), "{name}");
    }
}

/// The pair of `a_pair_parked_in_lanes_that_hold_other_scalars_elsewhere_moves_as_a_pair`
/// (s[20:21] in lanes 4 and 5 of v10, lane 4 reused for s30), then
/// `fillers` other scalars parked one lane each (s40 into lanes of v11.. and back into s41).
/// Every parked lane takes a scalar code of its own and the pair two more, from the 240 the
/// program leaves free: 97 user codes it never names, 16 trap temporaries and 127 past the
/// machine's.
fn a_pair_among_fillers(fillers: u32) -> Program {
    let mut words = vec![
        writelane(10, 20, 4),
        writelane(10, 21, 5),
        vec![0x7E04_0281], // v_mov_b32 v2, 1
        readlane(22, 10, 4),
        readlane(23, 10, 5),
        writelane(10, 30, 4),
        readlane(31, 10, 4),
    ];
    for k in 0..fillers {
        let (v, lane) = (11 + k / 64, k % 64);
        words.push(writelane(v, 40, lane));
        words.push(readlane(41, v, lane));
    }
    parked(&words)
}

#[test]
fn a_pair_too_many_for_the_codes_left_leaves_the_others_moved_one_by_one() {
    // 236 fillers: the pair, its two lanes and the fillers take all 240 codes
    let fits = a_pair_among_fillers(236);
    assert_eq!(
        instructions(&fits, "s_mov_b64").len(),
        2,
        "the pair still fits"
    );
    // one more: the pair and every lane no longer fit together, every lane alone does
    let tight = a_pair_among_fillers(237);
    assert!(instructions(&tight, "s_mov_b64").is_empty());
    // (the pair's four sites, s30's two and two per filler)
    assert_eq!(
        instructions(&tight, "s_mov_b32").len(),
        6 + 2 * 237,
        "every parked scalar moves alone"
    );
    // two more: not every lane alone either, so the program stays as it is
    let full = a_pair_among_fillers(239);
    assert!(instructions(&full, "s_mov_b64").is_empty());
    assert!(instructions(&full, "s_mov_b32").is_empty());
    assert_eq!(instructions(&full, "v_writelane_b32").len(), 3 + 239);
}

/// `pairs` lane pairs that move together on their own (s[40:41] into two lanes of v11.. and
/// back into s[42:43]), then the web of
/// `a_pair_parked_in_lanes_that_hold_other_scalars_elsewhere_moves_as_a_pair` in v10 and again
/// in v14. The program names every even user code, so the user codes it leaves free are odd
/// ones with no neighbour free: the pairs come only from the 8 of the trap temporaries and the
/// 63 past the machine's.
fn pairs_and_two_webs(pairs: u32) -> Program {
    let mut words: Vec<Vec<u32>> = (0..105)
        .step_by(2)
        .map(|n| vec![0xBE80_0380 | n << 16]) // s_mov_b32 sN, 0
        .collect();
    for k in 0..pairs {
        let (v, lane) = (11 + k / 32, 2 * (k % 32));
        words.extend([
            writelane(v, 40, lane),
            writelane(v, 41, lane + 1),
            readlane(42, v, lane),
            readlane(43, v, lane + 1),
        ]);
    }
    for v in [10, 14] {
        words.extend([
            writelane(v, 20, 4),
            writelane(v, 21, 5),
            vec![0x7E04_0281], // v_mov_b32 v2, 1
            readlane(22, v, 4),
            readlane(23, v, 5),
            writelane(v, 30, 4),
            readlane(31, v, 4),
        ]);
    }
    parked(&words)
}

#[test]
fn webs_that_do_not_all_get_a_pair_keep_none() {
    // the saves of the pairs and the webs, each into a register pair of its own
    let saves = |p: &Program| -> Vec<Vec<Reg>> {
        let wide = instructions(p, "s_mov_b64");
        let save = |i: &&&Inst| {
            let from = regs(&i.reads);
            from == [Reg::S(40), Reg::S(41)] || from == [Reg::S(20), Reg::S(21)]
        };
        wide.iter().filter(save).map(|i| regs(&i.writes)).collect()
    };
    // 69 pairs leave two of the 71 register pairs: one for each web
    let fits = pairs_and_two_webs(69);
    assert_eq!(instructions(&fits, "s_mov_b64").len(), 2 * 69 + 2 * 2);
    let mut places = saves(&fits);
    let n = places.len();
    assert_eq!(n, 69 + 2);
    places.sort_unstable();
    places.dedup();
    assert_eq!(places.len(), n, "each save has a register pair of its own");
    // one more pair: the first web would still get one, the second not
    let short = pairs_and_two_webs(70);
    assert_eq!(
        instructions(&short, "s_mov_b64").len(),
        2 * 70,
        "only the pairs"
    );
    // (53 even codes named, and each web's six sites alone)
    assert_eq!(instructions(&short, "s_mov_b32").len(), 53 + 2 * 6);
}
