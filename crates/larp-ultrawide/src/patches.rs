//! The GTA VI v1.0.2.1 patches. Each group is one function returning (rva, expected bytes, new bytes) edits;
//! `patch_list` collects the groups the options ask for and checks every expected byte first (a different
//! game build, or an exe that is already patched, changes nothing). To add a fix: write a group function,
//! call it from `patch_list` under its option, add the key to options.rs.
#![allow(unsafe_code)]
use std::ffi::c_void;
use std::path::PathBuf;

use crate::options::{DisableUpscaling, Options};
use crate::sys::*;
use crate::tiles;

pub type Patch = (usize, Vec<u8>, Vec<u8>);
type Read<'a> = &'a dyn Fn(usize, usize) -> Option<Vec<u8>>;

const PRESET_TABLE: usize = 0x615C0C0; // 5 entries of (w, h, fps, 1)
const ASSERT: usize = 0x247AF2B;
const HOOK: usize = 0x4FA3227;
const CAVE: usize = 0x5F40966;
const BACK_COPY: usize = 0x4FA3249;
const BACK_CMP: usize = 0x4FA322C;
const CAVE2: usize = CAVE + 0x6C;
const ASPECT_TABLE: usize = 0x654FC80;
const FOV_HOOK: usize = 0x416324C;
const FOV_BACK: usize = 0x4163254;
const FALLBACK: usize = 0x615A3EC;
const SCREEN_RECT: usize = 0x58048D8;
const SCREEN_RECT_END: usize = 0x58048DC;
const BASE_ASPECT_GETTER: usize = 0x73C0D0;
const CAMERA_ASPECT_CALLS: [usize; 5] = [0x417AB11, 0x4193A69, 0x418AAC9, 0x41798AA, 0x4163225];
const STUB: usize = 0x5F409EE;
const FOV_ASPECT_DISP: usize = 0x4163244;

fn f32b(v: f64) -> [u8; 4] {
    (v as f32).to_le_bytes()
}
fn rel(target: usize, next: usize) -> [u8; 4] {
    (target as i64 - next as i64).to_le_bytes()[..4].try_into().unwrap()
}
fn hex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

fn ui_cave(w: f64, h: f64) -> Vec<u8> {
    let (a, a2, b, b2) = (f32b(2.0 / 3840.0), f32b(2.0 / w), f32b(-2.0 / 2160.0), f32b(-2.0 / h));
    let mut c = Vec::new();
    // Series S draws its UI (and pause map) into its own UI plane using (2/3840, -2/2160) already mapped to the full
    // plane; swapping to (2/w, -2/h) blew the 3D map terrain up by 3840/w x 2160/h and pushed it off screen.
    c.extend(hex("803d"));
    c.extend(rel(SERIES_S_UI, CAVE + c.len() + 5));
    c.push(0x00);
    let j_skip = c.len();
    c.extend(hex("7500")); // jne done
    c.extend(hex("488d9424c000000031c9"));
    let lp = c.len();
    c.extend(hex("8b048a3d"));
    c.extend(a);
    c.extend(hex("7509c7048a"));
    c.extend(a2);
    c.extend(hex("eb183d"));
    c.extend(b);
    c.extend(hex("7511817c8aec")); // jne next; cmp dword [rdx+rcx*4-0x14], a2
    c.extend(a2);
    c.extend(hex("7507c7048a"));
    c.extend(b2);
    c.extend(hex("ffc183f978"));
    c.extend([0x72, (lp as i64 - (c.len() as i64 + 2)) as u8]);
    let done = c.len();
    c[j_skip + 1] = (done - (j_skip + 2)) as u8;
    c.extend(hex("4584ff0f85"));
    c.extend(rel(BACK_COPY, CAVE + c.len() + 4));
    c.push(0xe9);
    c.extend(rel(BACK_CMP, CAVE + c.len() + 4));
    assert!(c.len() <= CAVE2 - CAVE);
    c
}

fn fov_cave(scale: f64, orig: &[u8]) -> Vec<u8> {
    let c2 = CAVE2;
    let mut c = hex("c5c2593d");
    c.extend(rel(c2 + 21, c2 + 8));
    let target = (FOV_HOOK as i64 + 8 + i32::from_le_bytes(orig[4..8].try_into().unwrap()) as i64) as usize;
    c.extend(hex("c5f82e3d"));
    c.extend(rel(target, c2 + 16));
    c.push(0xe9);
    c.extend(rel(FOV_BACK, c2 + 21));
    c.extend(f32b(scale));
    c
}

/// Pause submenus at console (4K) proportions: hooks Scaleform MovieImpl::SetViewport (rcx movie, rdx viewport,
/// rsi the game's movie wrapper when called from SETVP_CALLER). Every pause screen is the same generic movie built
/// by one init (0x13cba40 returning to GENERIC_INIT_RET), and which screen it shows is only known later. So: the
/// pause sidebar is the first one built and stays alive under its submenus. A generic movie built while the
/// remembered root is alive and is the sidebar (wrapper +0x70/+0x74 = SIDEBAR_ID by then) is a submenu (Settings,
/// Help, Photo Studio, Load): it is marked and each full-screen viewport for it gets a canvas of (w*s, h*s) drawn
/// back at Viewport.Scale s = ui_scale. Any other generic movie (the sidebar, layers built at boot) becomes the root.
/// MENU_STATE: root wrapper, root movie, marked wrapper, marked movie.
const SETVP: usize = 0x13CBCA0;
const SETVP_CALLER: usize = 0x13CBB37;
const GENERIC_INIT_RET: usize = 0x40421B0; // at [rsp+0xb0] on SetViewport entry
const MENU_CAVE: usize = 0x5F40B00;
// shortcut: the sidebar is recognised by wrapper fields +0x70/+0x74 (stable over three runs); if an update changes
// them the submenus simply stay unscaled. A dead root is read from freed heap, which the game's pools keep mapped.
const SIDEBAR_ID: (u32, u32) = (0x10, 0x7b);
static MENU_STATE: [std::sync::atomic::AtomicUsize; 4] = [const { std::sync::atomic::AtomicUsize::new(0) }; 4];

fn menu_cave(w: u32, h: u32, s: f64, state: usize) -> Vec<u8> {
    let (cw, ch) = ((w as f64 * s).round() as u32, (h as f64 * s).round() as u32);
    let mut c = Vec::new();
    let mut fix: Vec<(usize, &str)> = vec![]; // rel32 slots to patch once the labels are known
    let mut jcc = |c: &mut Vec<u8>, op: &str, to: &'static str| { c.extend(hex(op)); c.extend([0; 4]); fix.push((c.len() - 4, to)); };
    c.extend(hex("4c8d15")); c.extend(rel(SETVP_CALLER, MENU_CAVE + 7)); // lea r10, [caller]
    c.extend(hex("4c391424")); jcc(&mut c, "0f85", "done"); // cmp [rsp], r10
    c.extend(hex("49ba")); c.extend((state as u64).to_le_bytes()); // mov r10, MENU_STATE
    c.extend(hex("4c8d1d")); c.extend(rel(GENERIC_INIT_RET, MENU_CAVE + c.len() + 4)); // lea r11, [init ret]
    c.extend(hex("4c399c24b0000000")); jcc(&mut c, "0f85", "check"); // cmp [rsp+0xb0], r11
    c.extend(hex("4d8b1a")); // mov r11, [r10]: root wrapper
    c.extend(hex("4d85db")); jcc(&mut c, "0f84", "root"); // test r11, r11
    c.extend(hex("41817b70")); c.extend(SIDEBAR_ID.0.to_le_bytes()); jcc(&mut c, "0f85", "root");
    c.extend(hex("41817b74")); c.extend(SIDEBAR_ID.1.to_le_bytes()); jcc(&mut c, "0f85", "root");
    c.extend(hex("4d8b9bc0000000")); // mov r11, [r11+0xc0]: its movie
    c.extend(hex("4d3b5a08")); jcc(&mut c, "0f85", "root"); // cmp r11, [r10+8]
    c.extend(hex("49897210")); c.extend(hex("49894a18")); jcc(&mut c, "e9", "size"); // mark (rsi, rcx)
    let l_root = c.len();
    c.extend(hex("498932")); c.extend(hex("49894a08")); // root = (rsi, rcx)
    c.extend(hex("49c7421000000000")); jcc(&mut c, "e9", "done"); // mov qword [r10+0x10], 0
    let l_check = c.len();
    c.extend(hex("49397210")); jcc(&mut c, "0f85", "done"); // cmp [r10+0x10], rsi
    c.extend(hex("49394a18")); jcc(&mut c, "0f85", "done"); // cmp [r10+0x18], rcx
    let l_size = c.len();
    c.extend(hex("817a10")); c.extend(w.to_le_bytes()); jcc(&mut c, "0f85", "done");
    c.extend(hex("817a14")); c.extend(h.to_le_bytes()); jcc(&mut c, "0f85", "done");
    for (off, v) in [(0x08u8, 0u32), (0x0c, 0), (0x10, cw), (0x14, ch), (0x2c, (s as f32).to_bits()), (0x00, cw), (0x04, ch)] {
        if off == 0 { c.extend(hex("c702")); } else { c.extend([0xc7, 0x42, off]); }
        c.extend(v.to_le_bytes());
    }
    let l_done = c.len();
    for (at, to) in fix {
        let t = match to { "done" => l_done, "check" => l_check, "root" => l_root, _ => l_size };
        c[at..at + 4].copy_from_slice(&rel(t, at + 4));
    }
    c.extend(hex("56574883ec68e9")); // the replaced entry: push rsi; push rdi; sub rsp, 0x68
    c.extend(rel(SETVP + 6, MENU_CAVE + c.len() + 4));
    assert!(c.len() <= DEVICE_SLOT - MENU_CAVE, "past the end of the .text page tail");
    c
}

/// The settings' output size (+0x204/+0x208, from settings.xml, matched against the mode list) handed to the screen
/// size setter at +0x224352b. The saved size can be stale (e.g. 3440x1440 after switching to 7680x4320: no mode
/// matches and the title falls back to 2560x1440), so write the size asked for into the settings and set it, as
/// VIctory's VICTORY_OUTPUT does (its output_code, but that one only takes the title's own modes).
fn output_code(rx: u32, ry: u32) -> Vec<u8> {
    const AT: usize = 0x224352b;
    const LEN: usize = 61;
    let mut c = vec![0xb8];
    c.extend(rx.to_le_bytes());
    c.extend(hex("898604020000bf"));
    c.extend(ry.to_le_bytes());
    c.extend(hex("89be080200008b2d"));
    c.extend(rel(0xA9438D0, AT + c.len() + 4));
    c.extend(hex("89c189fae8"));
    c.extend(rel(0x2478130, AT + c.len() + 4));
    c.extend([0x39, 0xfd, 0x74, (LEN - (c.len() + 4)) as u8, 0xb1, 0x01, 0xe8]);
    c.extend(rel(0xd8c3a0, AT + c.len() + 4));
    c.extend([0xeb, (LEN - (c.len() + 2)) as u8]);
    assert!(c.len() <= LEN);
    c.resize(LEN, 0xcc);
    c
}

fn output(rx: u32, ry: u32) -> Patch {
    const AT: usize = 0x224352b;
    let old = hex("8b0d9b0370088b860402000039c1750d8b9608020000e8ea4b2300eb208bbe080200008b2d7c03700889c189fae8d34b230039fd7407b101e8388eb4fe");
    let c = output_code(rx, ry);
    assert_eq!(c.len(), old.len());
    (AT, old, c)
}

/// Accepts either the unpatched title bytes or an existing Dar*** `output_code(w, h)` patch.
fn resolve_output(rx: u32, ry: u32, cur: Vec<u8>) -> Option<Patch> {
    let (at, orig, new) = output(rx, ry);
    if cur == orig {
        Some((at, orig, new))
    } else if cur == new {
        None
    } else {
        let w = u32::from_le_bytes(cur[1..5].try_into().unwrap());
        let h = u32::from_le_bytes(cur[12..16].try_into().unwrap());
        let old = if cur == output_code(w, h) { cur } else { orig };
        Some((at, old, new))
    }
}

/// Pixels to size the render pools by (as a 4K-equivalent output) when the stock ones are too small, else None. The
/// title renders at 2/3 (4/9 of the pixels), so a native render (disable_upscaling) needs 9/4 as much; the UI target is the
/// UI size, which hud_scale below 1 grows (fine without growing up to 6450x2700; 12900x5400 failed in the heap).
fn pool_px(o: &Options) -> Option<u64> {
    let (rx, ry) = o.res?;
    let render = rx as u64 * ry as u64 * if o.disable_upscaling != DisableUpscaling::Off { 9 } else { 4 } / 4;
    let ui = hud_k(o).map_or(0, |k| (rx as f64 * k * ry as f64 * k) as u64);
    (render > 3840 * 2160 || ui > 6450 * 2700).then_some(render.max(ui))
}

/// VODKA: whether its own capacities (`apps/larp` hooks: a 3840 MB write-combined heap committed on demand, a 2 GB
/// page pool, the back-buffer block sized from the output) cover what this run would grow, so the Ultrawide toggle can
/// run `hosted` like a 16:10 Resolution. The render-target heap grows with `pool_px` from the stock 2199 MB (fits
/// 3840 MB up to ~14.4 M pixels). For native rendering use the host only
/// where even the stock pools fit, including a possible enlarged HUD.
pub fn host_covers(o: &Options) -> bool {
    if o.disable_upscaling == DisableUpscaling::Full {
        return o.res.is_some() && pool_px(o).is_none();
    }
    o.disable_upscaling == DisableUpscaling::Off && pool_px(o).is_none_or(|px| px <= 14_400_000)
}

/// Resolution and aspect: preset table, pool assert, UI composite projection, default viewport, in-game screen
/// rectangle, camera aspect (3D and cutscenes), FOV aspect factor.
fn resolution((rx, ry): (u32, u32), (uw, uh): (u32, u32), pool_px: Option<u64>, hosted: bool, read: Read) -> Option<Vec<Patch>> {
    let (w, h) = (rx as f64, ry as f64);
    let mut p: Vec<Patch> = Vec::new();
    for i in 0..5usize {
        let at = PRESET_TABLE + 16 * i;
        let cur = read(at, 16)?;
        let d = |k: usize| u32::from_le_bytes(cur[k..k + 4].try_into().unwrap());
        if i == 4 || d(0) as u64 * d(4) as u64 >= rx as u64 * ry as u64 {
            let mut new = cur.clone();
            new[..4].copy_from_slice(&rx.to_le_bytes());
            new[4..8].copy_from_slice(&ry.to_le_bytes());
            p.push((at, cur, new));
        }
    }
    if read(ASSERT, 2) != Some(hex("eb01")) {
        p.push((ASSERT, hex("7601"), hex("eb01")));
    }
    let cur = read(0x224352b, 61)?;
    if let Some(patch) = resolve_output(rx, ry, cur) {
        p.push(patch);
    }
    // Render-target heap (index 2 of the per-console heap sizes at +0x6186250, Series X row +0x50: 2199 MB) is sized for
    // 4K output at 2/3; past that grow it with the pixel count (7680x4320: a 59 MB target failed in it, int3 at
    // +0x2219650; 3440x1440 rendered natively failed there too).
    let heap = |row: usize| 0x6186250 + row + 8 + 2 * 8;
    // VODKA (`hosted`): its own capacities patch these heap rows, the page pool's count and the back buffers' block from
    // the output it was given, at sites it checks against the stock bytes; patching them here first would make those
    // checks fail and leave the smaller sizes. Only the resolution, aspect and UI patches below are made then.
    if !hosted {
        let x_cur = read(heap(0x50), 8)?;
        let mut x_size = u64::from_le_bytes(x_cur[..].try_into().unwrap());
        if let Some(px) = pool_px {
            // Its allocator keeps the size in 32 bits (+0x554f6d3), so stay under 4 GB (8796 MB wrapped to 604 MB).
            x_size = ((x_size * px / (3840 * 2160) + 0xfffff) & !0xfffff).min(0xfff0_0000);
            p.push((heap(0x50), x_cur, x_size.to_le_bytes().to_vec()));
            // Even 4 GB is not enough for native 8K (VICTORY_RENDER_SCALE=1). The target allocator (+0x193e1df) can take
            // title memory directly (+0x5f3fcc0) and only falls back to that heap when the call fails; the game picks
            // that path per resource (flag 0x40, [rsi+0x45] bit 4) and frees by the heap bit it sets (+0x193e274), so
            // send every target there first.
            p.push((0x193e1e3, hex("7514"), hex("eb14")));
            p.push((0x193e202, hex("742c"), hex("9090")));
            // The second pool (in 64 KB pages) grows in memory_only: its page array has to move first.
        }
        // Series S (row 0: 1277 MB) runs out at any custom output with the 4K-proportion UI (2560x1080: a 2 MB target, int3
        // at +0x2219650); give it what Series X gets.
        let s_cur = read(heap(0), 8)?;
        if u64::from_le_bytes(s_cur[..].try_into().unwrap()) < x_size {
            p.push((heap(0), s_cur, x_size.to_le_bytes().to_vec()));
        }
        // Its page pool too (+0x1d488ac `mov eax, 0x1290`: 297 MB; 2560x1080 needed 316 MB, int3 at +0x2473e88): Series X's
        // count fits the stock page array. Past 4K memory_only rewrites the whole block for both consoles.
        if pool_px.is_none() && read(0x1d488ac, 5) == Some(hex("b890120000")) {
            p.push((0x1d488ac, hex("b890120000"), hex("b8602c0000")));
        }
    }
    // Series S upscales with FSR4 (type 7, chosen at +0x7e93f0 when capability bit 0x40 is set), which only ships
    // 1920x1080 tables: any other output logs "maxUpscaleSize must be 1920x1080" and divides by zero at +0x28f03e8.
    // Take the title's own upscaler (type 6, what Series X uses) instead.
    if (rx, ry) != (1920, 1080) && read(0x7e9426, 3) != Some(hex("909090")) {
        p.push((0x7e9426, hex("0f45c1"), hex("909090")));
    }
    // UI_SIZE is the output size, except on Series S (flag +0xa9438f4) where +0x1de411f takes a fixed 3840x2160 and the
    // HUD came out 1.5x at 2560x1080. Always take the output size (Series X's branch).
    p.push((0x1de411f, hex("490f44c7490f44f6"), hex("4c89f8904c89f690")));
    // Series S (eax) also keeps its UI plane's two buffers there (UI size; 5120x2160 at 2560x1080 failed in 82 MB).
    // Targets are padded (a 3440x1440 one takes 3456x1536): 8 bytes/px ran out at 3440x1440, so 12.
    // VODKA (`hosted`) sizes this block itself (apps/larp hooks' backbuffer_budget).
    if !hosted {
        let mut pool_s = (((rx as u64 * ry as u64 + uw as u64 * uh as u64) * 12 + 0x200000 + 0xffff) & !0xffff).max(0x5200000) as u32;
        // Stock Series X has 64 MiB for its output pair. Padding on both axes
        // can exceed the old 2 MiB allowance (5440x1440 takes 64.5 MiB, #940).
        // When growing the block, cover the UI pair too, using the same tile
        // and block boundaries as the hosted backbuffer_budget_for.
        let pair = |w: u32, h: u32| u64::from(w.div_ceil(128)) * u64::from(h.div_ceil(128)) * 2 * 0x10000;
        let output = pair(rx, ry);
        let old = (u64::from(rx) * u64::from(ry) * 8 + 0x200000).next_multiple_of(0x10000);
        let mut pool_x = if old.max(output) > 0x4000000 {
            let combined = (output + pair(uw, uh)).next_multiple_of(0x200000);
            u32::try_from(combined.max(old).max(0x5200000)).ok()?
        } else {
            0x4000000
        };
        // A fork may have sized these already (Dar***'s Series X 1440 output: 94 MB): take its `mov eax/ecx` as the
        // expected bytes and never shrink either pool. A grown Series X pool also holds the UI plane's two buffers, as
        // Series S's does (2560x1080 with its 5120x2160 UI: int3 at +0x56a2afd in 94 MB), so size it by the same rule.
        let cur_pool = read(0x247ad45, 10)?;
        let expected_pool = if cur_pool[0] == 0xb8 && cur_pool[5] == 0xb9 {
            let cur_x = u32::from_le_bytes(cur_pool[6..10].try_into().unwrap());
            pool_s = pool_s.max(u32::from_le_bytes(cur_pool[1..5].try_into().unwrap()));
            pool_x = pool_x.max(cur_x);
            if cur_x > 0x4000000 {
                pool_x = pool_x.max(pool_s);
            }
            cur_pool
        } else {
            hex("b800002005b900000004")
        };
        let new_pool = [&[0xb8], &pool_s.to_le_bytes()[..], &[0xb9], &pool_x.to_le_bytes()[..]].concat();
        if new_pool != expected_pool {
            p.push((0x247ad45, expected_pool, new_pool));
        }
    }
    let cave = ui_cave(w, h);
    p.push((CAVE, vec![0xcc; cave.len()], cave));
    let mut j = vec![0xe9];
    j.extend(rel(CAVE, HOOK + 5));
    p.push((HOOK, hex("4584ff751d"), j));
    p.push((FALLBACK, [3840f32.to_le_bytes(), 2160f32.to_le_bytes()].concat(), [(w as f32).to_le_bytes(), (h as f32).to_le_bytes()].concat()));
    let cur_sr = read(SCREEN_RECT, 4)?;
    let expected_sr = if cur_sr == rel(0x0615C100, SCREEN_RECT_END) { cur_sr } else { rel(0xA9438EC, SCREEN_RECT_END).to_vec() };
    p.push((SCREEN_RECT, expected_sr, rel(0xA9438CC, SCREEN_RECT_END).to_vec()));
    // The pixel size the UI scales by (1/w, 1/h at 0xA9E8890) is also taken from the 4K size when a flag is set.
    p.push((0x1F77FC8, rel(0xA9438CC, 0x1F77FCC).to_vec(), rel(0xA9438EC, 0x1F77FCC).to_vec()));
    // Past 16:9 this writes a narrowed centered window (0x7659A3C/44) for the UI; always skip it (jbe -> jmp).
    p.push((0x32BE289, hex("762c"), hex("eb2c")));
    p.push((0x1F77FD7, rel(0xA9438D0, 0x1F77FDB).to_vec(), rel(0xA9438F0, 0x1F77FDB).to_vec()));
    // Series S only (flag +0xa9438f4): the UI plane's target, sized from the 4K slot. The UI draws into it 1:1 at the
    // UI size (output * K), so it gets that size; the output size here drew the HUD K times larger, minimap cut off.
    let mov = |op: &str, v: u32| [hex(op), v.to_le_bytes().to_vec(), vec![0x90]].concat();
    p.push((0x5EB2614, [hex("448b0d"), rel(0xA9438F0, 0x5EB261B).to_vec()].concat(), mov("41b9", uh)));
    p.push((0x5EB261B, [hex("448b05"), rel(0xA9438EC, 0x5EB2622).to_vec()].concat(), mov("41b8", uw)));
    let tbl: Vec<f32> = read(ASPECT_TABLE, 32)?.chunks(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect();
    let aspect = (w / h) as f32;
    let mut tbl2 = tbl.clone();
    if !tbl.iter().any(|t| (t - aspect).abs() < 0.005) {
        p.push((ASPECT_TABLE + 0x14, 1.25f32.to_le_bytes().to_vec(), aspect.to_le_bytes().to_vec()));
        tbl2[5] = aspect;
    }
    let i = (0..8).min_by(|&a, &b| (tbl2[a] - aspect).abs().total_cmp(&(tbl2[b] - aspect).abs())).unwrap();
    let entry = ASPECT_TABLE + 4 * i;
    let mut stub = hex("c5fa1005");
    stub.extend(rel(entry, STUB + 8));
    stub.push(0xc3);
    p.push((STUB, vec![0xcc; 9], stub));
    for c in CAMERA_ASPECT_CALLS {
        p.push((c + 1, rel(BASE_ASPECT_GETTER, c + 5).to_vec(), rel(STUB, c + 5).to_vec()));
    }
    p.push((FOV_ASPECT_DISP, rel(0x615A1C0, FOV_ASPECT_DISP + 4).to_vec(), rel(entry, FOV_ASPECT_DISP + 4).to_vec()));
    Some(p)
}

/// "LOAD SAVED GAME?" and its like are full-screen 3840x2160 canvases set to stretch, so on a wider screen the text
/// was drawn stretched. Where the layout fetches such a canvas's design size (+0x12a5002, rbx its owner, rdi the
/// viewport size), first widen the design to the viewport's aspect: the stretch is then uniform and the band still
/// spans the screen. Any other fit mode, design size, or a screen no wider than 16:9 is left as it was.
const FIT_HOOK: usize = 0x12a5002;
const FIT_CAVE: usize = 0x5F40A00; // zero-filled .text tail, before MENU_CAVE
const DESIGN_GETTER: usize = 0x7bcd50;

fn fit_cave() -> Vec<u8> {
    let mut a = Asm { at: FIT_CAVE, c: vec![], labels: vec![], fix: vec![] };
    a.b("488b83e8000000").b("4885c0").j("0f84", "out") // mov rax, [rbx+0xe8]; test rax, rax
        .b("83781c01").j("0f85", "out") // cmp dword [rax+0x1c], 1: stretch
        .b("80b95501000000").j("0f84", "out") // cmp byte [rcx+0x155], 0: has its own design size
        .b("48b8").d(3840f32.to_bits()).d(2160f32.to_bits()) // mov rax, (3840.0, 2160.0)
        .b("48398198000000").j("0f85", "out") // cmp [rcx+0x98], rax
        .b("837f0400").j("0f84", "out") // cmp dword [rdi+4], 0
        .b("c5fa10819c000000c5fa5907c5fa5e4704") // xmm0 = design.h * view.w / view.h
        .b("c5fa5f8198000000c5fa118198000000") // design.w = max(xmm0, design.w)
        .l("out").b("e9").to(DESIGN_GETTER);
    a.resolve();
    assert!(a.c.len() <= SHOWALL_CAVE - FIT_CAVE);
    a.c
}

/// Loading screen art: Scaleform movies of the loading screens (2560x1440 stage) are set to NoBorder (scale mode 3),
/// which zooms the stage until it covers the viewport, so on a wider screen the top and bottom of the art are cut off.
/// Where MovieImpl's view update reads the scale mode (+0x13cc16f `mov eax, [rsi+0xf0]`, the jump table over 0..3
/// next), NoBorder is taken as ShowAll (1): the whole stage, centred. Their layers reach past the stage (made to be
/// cropped), so at the update's entry (+0x13cc090, rcx the movie) such a movie also gets a scissor rect of the 16:9
/// stage (viewport at +0xa8: left, top, width, height at +0xb0..+0xbc, scissor +0xc0..+0xcc, flags +0xd0, 4 = use
/// scissor). SetViewport hands the game's viewport (no scissor) back each time it changes, and the update clips it
/// again. Only the loading screens were seen using NoBorder (every other movie is NoScale, laid out by the game).
const VIEW_UPDATE: usize = 0x13CC090;
const VIEW_ENTRY: &str = "565755534881ecc8000000";
const SCALE_MODE_READ: usize = 0x13CC16F;
const SHOWALL_CAVE: usize = FIT_CAVE + 0x6E; // right after FIT_CAVE's code (0x6e bytes), up to MENU_CAVE

fn showall_cave() -> (Vec<u8>, usize) {
    let mut a = Asm { at: SHOWALL_CAVE, c: vec![], labels: vec![], fix: vec![] };
    a.b("83b9f000000003").j("0f85", "out") // cmp dword [rcx+0xf0], 3 (NoBorder); jne out
        .b("8b81bc000000").b("6bc010").b("99").b("41b809000000").b("41f7f8") // eax = height * 16 / 9: the stage's width
        .b("448b89b8000000").b("4439c8").j("0f8d", "out") // r9d = width; cmp eax, r9d; jge out (not wider than 16:9)
        .b("4129c1").b("41d1f9").b("440389b0000000") // r9d = left + (width - eax) / 2
        .b("448989c0000000").b("448b91b4000000").b("448991c4000000") // scissor left; scissor top = top
        .b("8981c8000000").b("448b91bc000000").b("448991cc000000") // scissor width = eax; scissor height = height
        .b("8389d000000004") // or dword [rcx+0xd0], 4: use the scissor rect
        .l("out").b(VIEW_ENTRY).b("e9").to(VIEW_UPDATE + VIEW_ENTRY.len() / 2);
    let mode_at = a.c.len();
    a.b("8b86f0000000") // mov eax, [rsi+0xf0]: the movie's scale mode
        .b("83f803").b("7505").b("b801000000") // cmp eax, 3 (NoBorder); jne +5; mov eax, 1 (ShowAll)
        .b("e9").to(SCALE_MODE_READ + 6);
    a.resolve();
    (a.c, mode_at)
}

fn loading_art() -> Vec<Patch> {
    let (cave, mode_at) = showall_cave();
    let jmp = |from: usize, to: usize, len: usize| { let mut j = vec![0xe9]; j.extend(rel(to, from + 5)); j.resize(len, 0x90); j };
    vec![
        (SHOWALL_CAVE, vec![0; cave.len()], cave),
        (VIEW_UPDATE, hex(VIEW_ENTRY), jmp(VIEW_UPDATE, SHOWALL_CAVE, VIEW_ENTRY.len() / 2)),
        (SCALE_MODE_READ, hex("8b86f0000000"), jmp(SCALE_MODE_READ, SHOWALL_CAVE + mode_at, 6)),
    ]
}

/// Lighting past 4096 render px (tiles.rs), only for a render that wide: the game's D3D12XboxCreateDevice thunk jumps
/// through a slot holding the mod's function instead of its import.
const DEVICE_THUNK: usize = 0x5F3FD80;
const DEVICE_SLOT: usize = 0x5F40FF0; // zero-filled .text tail, after MENU_CAVE

fn lighting(o: &Options, native: bool, hook: u64) -> Vec<Patch> {
    let Some((rx, _)) = o.res else { return vec![] };
    if (if native { rx } else { rx * 2 / 3 }) <= 4096 { return vec![] }
    let jmp = |to: usize| [hex("ff25"), rel(to, DEVICE_THUNK + 6).to_vec()].concat();
    vec![(DEVICE_SLOT, vec![0; 8], hook.to_le_bytes().to_vec()), (DEVICE_THUNK, jmp(tiles::CREATE_DEVICE_IAT), jmp(DEVICE_SLOT))]
}

/// Patches that only exist in memory: the menu cave lives in the zero-filled tail of the last .text page,
/// which is not in the exe file, and points at a static of this dll. `hud_at`: RVA of HUD_MEM fresh bytes for
/// the HUD stubs (None = no HUD scaling).
fn memory_only(o: &Options, hud_at: Option<usize>, pages_at: Option<usize>) -> Vec<Patch> {
    let Some((rx, ry)) = o.res else { return vec![] };
    // The submenus are laid out at the HUD's factor (hud_k: 4K proportions, then hud_scale), not at 4K's: with hud_scale 1.2
    // the pause map's cursor ring and blips took the 4K layout while the rest of its UI took the scaled one.
    let menu_k = hud_k(o).filter(|k| *k > 1.001);
    let mut p = vec![];
    if let Some(at) = pages_at {
        // Page pool, 64 KB pages (+0x1d488b1 `mov esi, 0x2c60`: 710 MB Series X), checked at +0x2473e83 (int3 when the
        // frame's targets need more: 2.2 GB at 7680x4320). Its page addresses go in a static array of 0x2c60 qwords
        // (+0x75eaee0) that a bigger count overran (access violation at +0x5524010), so the array's four users point at
        // PAGES_MEM fresh bytes instead.
        // Sized for a native render (VICTORY_RENDER_SCALE=1: 2.25x the targets of the title's 2/3; 4.65 GB needed at
        // 7680x4320). The block +0x1d488ac..c4 (Series S/X page counts, `shl ecx, 16`, call +0x5eb2780) is rewritten
        // with the shift in 64 bits; the reserve call takes a 64-bit size.
        let px = (rx as u64 * ry as u64 * 9 / 4).max(pool_px(o).unwrap_or(0));
        let pages = (0x2c60 * px / (3840 * 2160)).min(PAGES_MEM as u64 / 8) as u32;
        const AT: usize = 0x1d488ac;
        let mut c = vec![0x90; 7];
        c.push(0xbe);
        c.extend(pages.to_le_bytes()); // mov esi, pages
        c.extend(hex("4889f148c1e110e8")); // mov rcx, rsi ; shl rcx, 16 ; call
        c.extend(rel(0x5eb2780, AT + c.len() + 4));
        p.push((AT, hex("b890120000be602c0000480f45f089f1c1e110e8bc9e1604"), c));
        for d in [0x2473fa4, 0x247407c, 0x24740ef, 0x5eb2790] {
            p.push((d, rel(0x75eaee0, d + 4).to_vec(), rel(at, d + 4).to_vec()));
        }
    }
    let cave = fit_cave();
    p.push((FIT_CAVE, vec![0; cave.len()], cave));
    let call = |to: usize| [vec![0xe8], rel(to, FIT_HOOK + 5).to_vec()].concat();
    p.push((FIT_HOOK, call(DESIGN_GETTER), call(FIT_CAVE)));
    if !o.loading_fill {
        p.extend(loading_art());
    }
    let mut entry = None;
    if let Some(k) = menu_k {
        let cave = menu_cave(rx, ry, k, MENU_STATE.as_ptr() as usize);
        p.push((MENU_CAVE, vec![0; cave.len()], cave));
        entry = Some(MENU_CAVE);
    }
    if let (Some(k), Some(at)) = (hud_k(o), hud_at) {
        let (code, mut sites) = hud_stubs(rx, ry, k, at);
        p.push((at, vec![0; code.len()], code));
        p.append(&mut sites);
    }
    if let Some(e) = entry {
        let mut j = vec![0xe9];
        j.extend(rel(e, SETVP + 5));
        j.push(0x90);
        p.push((SETVP, hex("56574883ec68"), j));
    }
    p
}

// ---- HUD scale ----
// The HUD lays itself out in the UI size (UI_SIZE, int w/h), read through 3 getters and 58 direct loads. In gameplay
// every one of them returns that size times K (a 4K-proportioned UI), so every movie is laid out, rendered and placed
// (D-pad-down markers included) for a K times larger screen and drawn back over the real one: 1/K the size. Scaling
// only the HUD lays it out wrong (the UI window is computed elsewhere), and switching sizes per UI mode (pause, D-pad
// view) left the HUD laid out for the other size, so it is the whole UI, all the time. A 16:9 UI size instead (HUD
// in a centered 16:9 box) stretches: the UI target is sized from it but D-pad markers stay in screen pixels.
// Notes: notes/HUD-SCALE.md (gitignored).
const UI_SIZE: usize = 0x92D7924;
const HUD_UPDATE: usize = 0x590C90; // per-wrapper update (rcx = wrapper): viewport re-apply, Advance, display
const HUD_HASHES: [u32; 2] = [0x944FA9D9, 0x3D88F3F5]; // joaat("hud"), joaat("minimap") at [[wrapper+0xb0]]
pub const HUD_MEM: usize = 0x2000;
/// Bytes for the moved page array of the page pool (its qword per 64 KB page; 0x20000 pages = 8 GB).
pub const PAGES_MEM: usize = 0x100000;
// Every instruction that loads UI_SIZE (+0 or +4) through a rip-relative operand, with its bytes.
const HUD_SITES: [(usize, &str); 66] = [(0x323910E, "4c8d350fe80906"), (0x323911C, "4c8d2505e80906"), (0x5B6D756, "488d15cba17603"), (0x5B6D7BF, "488d0d5ea17603"),(0x1204CA, "c5fa2a0552741b09"), (0x1204E1, "c5f22a0d3f741b09"), (0x20B464, "c5f96e05bcc40c09"), (0x20B46C, "c4e3792205aec40c0901"), (0x73C7C0, "c5fa2a055cb1b908"), (0x73C7C8, "c5f22a0d58b1b908"), (0x961776, "8b05ac619708"), (0x96177C, "448b0da1619708"), (0xCAB820, "8b05fec06208"), (0xCAB828, "8b05fac06208"), (0x156B7A7, "c5fa2a0575c1d607"), (0x156B7D7, "c5f22a0d49c1d607"), (0x17C0BFA, "3b05246db107"), (0x17C0C08, "3b051a6db107"), (0x1833FE3, "c5f22a0d3d39aa07"), (0x1833FED, "c5fa2a052f39aa07"), (0x1A4B883, "c5f96e0599c08807"), (0x1A4B88F, "c4e37922058fc0880701"), (0x1EDB02D, "8b0df5c83f07"), (0x1EDB046, "8b05d8c83f07"), (0x1EDC2B4, "448b0d6db63f07"), (0x1EDC2BB, "448b0562b63f07"), (0x1FB4E38, "8b35e62a3207"), (0x1FB4E3E, "8b2de42a3207"), (0x23402DD, "c5f96e053f76f906"), (0x23402F3, "c4e37922352b76f90601"), (0x25D3945, "8b05dd3fd006"), (0x25D394B, "448b0dd23fd006"), (0x25EFAD0, "8b054e7ece06"), (0x25EFAE0, "8b05427ece06"), (0x2627EEF, "8b052ffaca06"), (0x2627EF5, "8b0d2dfaca06"), (0x27F6BC7, "8b35570dae06"), (0x27F6BCD, "8b3d550dae06"), (0x28C0794, "c5f22a058871a106"), (0x28C07B1, "c5f22a0d6f71a106"), (0x28EDCBB, "c5f96e05619c9e06"), (0x28EDD00, "c4e37922051e9c9e0601"), (0x28FDE4A, "8b1dd89a9d06"), (0x28FDE50, "8b2dce9a9d06"), (0x32BCF46, "c5fa2a05d6a90106"), (0x32BCF56, "c5f22a0dcaa90106"), (0x32BE26D, "c5f22a05af960106"), (0x32BE275, "c5f22a0dab960106"), (0x3A00051, "c5f96e05cb788d05"), (0x3A00086, "c4e379220598788d0501"), (0x3C2DD60, "c5fa2a05bc9b6a05"), (0x3C2DD68, "c5f22a0db89b6a05"), (0x4F21F00, "8b05225a3b04"), (0x4F21F10, "8b050e5a3b04"), (0x5B67ADC, "448b0d45fe7603"), (0x5B67AE3, "448b053afe7603"), (0x5B67BBA, "448b0d67fd7603"), (0x5B67BC1, "448b055cfd7603"), (0x5B6D9CA, "c5fa2a35529f7603"), (0x5B6D9D2, "c5fa2a3d4e9f7603"), (0x5BC2A2C, "8b1df24e7103"), (0x5BC2A32, "8b2df04e7103"), (0x5BFA640, "8b05ded26d03"), (0x5BFA648, "448b05d9d26d03"), (0x5EFBD20, "8b05febb3d03"), (0x5EFBD28, "8b05fabb3d03")];

/// The menus and HUD are designed for 3840x2160: the factor that lays them out for a screen at least that big in both
/// directions. Below 16:9 the width decides (by height alone, 4:3 got 2880 wide and menu columns overlapped).
fn ui_scale(w: u32, h: u32) -> f64 {
    (2160.0 / h as f64).max(3840.0 / w as f64).max(1.0)
}

/// K = UI size multiplier (UI drawn 1/K the size); None = leave the UI alone.
fn hud_k(o: &Options) -> Option<f64> {
    let (rx, ry) = o.res?;
    // 4K proportions (ui_scale), then hud_scale on top: 0.8 = 20% smaller. The UI target
    // can't be wider or taller than 16384 (the largest 2D texture), so very wide screens get a slightly larger UI.
    let k = (ui_scale(rx, ry) / o.hud_scale.unwrap_or(1.0)).min(16384.0 / rx.max(ry) as f64);
    if (k - 1.0).abs() > 1e-3 {
        return Some(k);
    }
    // VI-Ultrawide b97f616: the scaled UI path also aligns the pause map ring off 16:9.
    (rx * 9 != ry * 16).then_some(1.01)
}

/// Tiny assembler: bytes at RVA `at`, rel32 to RVAs or to labels resolved by `done`.
struct Asm { at: usize, c: Vec<u8>, labels: Vec<(&'static str, usize)>, fix: Vec<(usize, &'static str)> }
impl Asm {
    fn b(&mut self, h: &str) -> &mut Self { self.c.extend(hex(h)); self }
    fn d(&mut self, v: u32) -> &mut Self { self.c.extend(v.to_le_bytes()); self }
    fn to(&mut self, rva: usize) -> &mut Self { let n = self.at + self.c.len() + 4; self.c.extend(rel(rva, n)); self }
    fn j(&mut self, op: &str, l: &'static str) -> &mut Self { self.b(op); self.fix.push((self.c.len(), l)); self.c.extend([0; 4]); self }
    fn l(&mut self, l: &'static str) -> &mut Self { self.labels.push((l, self.c.len())); self }
    /// disp32 to `rva` for an instruction that has one imm8 after the displacement
    fn to_imm(&mut self, rva: usize) -> &mut Self { let n = self.at + self.c.len() + 5; self.c.extend(rel(rva, n)); self }
    /// cmp byte [rip+rva], 0
    fn cmp0(&mut self, rva: usize) -> &mut Self { self.cmp_b(rva, 0) }
    /// cmp byte [rip+rva], imm8
    fn cmp_b(&mut self, rva: usize, imm: u8) -> &mut Self { self.b("803d"); let n = self.at + self.c.len() + 5; self.c.extend(rel(rva, n)); self.c.push(imm); self }
    fn rva(&self, l: &str) -> usize { self.at + self.labels.iter().find(|x| x.0 == l).unwrap().1 }
    fn resolve(&mut self) {
        for (p, l) in std::mem::take(&mut self.fix) {
            let t = self.labels.iter().find(|x| x.0 == l).unwrap_or_else(|| panic!("label {l}")).1;
            self.c[p..p + 4].copy_from_slice(&rel(t, p + 4));
        }
    }
    /// r10d = [[reg+0xb0]] when that is a plausible pointer; jump to `yes` for the hud/minimap hashes, else `no`.
    fn hud_hash(&mut self, rcx: bool, yes: &'static str, no: &'static str) -> &mut Self {
        self.b(if rcx { "4c8b91b0000000" } else { "4c8b96b0000000" }) // mov r10, [rcx/rsi+0xb0]
            .b("4981fa00000100").j("0f82", no) // cmp r10, 0x10000; jb
            .b("49bbffffffffff7f0000").b("4d39da").j("0f87", no) // cmp r10, 0x7fffffffffff; ja
            .b("41f6c207").j("0f85", no) // test r10b, 7; jnz
            .b("458b12"); // mov r10d, [r10]
        for h in HUD_HASHES { self.b("4181fa").d(h).j("0f84", yes); }
        self.j("e9", no)
    }
}

/// The HUD stub page at RVA `at`: (its bytes, the jumps into it). Page layout: 8 thread ids (threads inside a
/// hud/minimap update), the scaled UI size (+0x20), the switch byte (+0x28, 0 unless changed live with
/// notes/tools/vp.py), then code. Switch 0: every read of the UI size returns the scaled size; the game then sizes
/// every movie's render target and viewport for it and draws it back over the screen. 1: everything native.
/// 2: like 0, but only threads inside a hud/minimap update.
fn hud_stubs(w: u32, h: u32, k: f64, at: usize) -> (Vec<u8>, Vec<Patch>) {
    let (tids, gs, off) = (at, at + 0x20, at + 0x28);
    let r = |v: f64| v.round() as u32;
    let mut a = Asm { at, c: vec![0; 0x20], labels: vec![], fix: vec![] };
    a.d(r(w as f64 * k)).d(r(h as f64 * k)).c.resize(0x80, 0);
    // chk: ZF = the current thread is in a hud/minimap update. Keeps every register but the flags.
    a.l("chk").b("50").b("658b042548000000"); // push rax; mov eax, gs:[0x48] (thread id)
    for i in 0..8 { a.b("3b05").to(tids + 4 * i).j("0f84", "chk_y"); }
    a.b("58c3").l("chk_y").b("58c3");
    // HUD_UPDATE entry: hud/minimap wrappers run the original with this thread's id in a free slot.
    let upd = "5657534883ec30";
    // Pause map overlays (see pause_map) were given the target map size ((w, h) on Series X, (3840, 2160) on CNF
    // Series S) before their movie existed: while the movie viewport (movie +0xa8, ints) is still the scaled size,
    // flag the viewport for re-apply (+0xcc |= 0x40).
    let (sw, sh) = (r(w as f64 * k), r(h as f64 * k));
    let pair = |x: u32, y: u32| (x as f32).to_bits() as u64 | ((y as f32).to_bits() as u64) << 32;
    a.l("upd").b("4c8b91a0000000").b("49bb").c.extend(pair(w, h).to_le_bytes());
    a.cmp0(SERIES_S_UI).j("0f84", "upd_chk")
        .cmp_b(SETTINGS_APPLY, 0x41).j("0f84", "upd_hash")
        .b("49bb").c.extend(pair(3840, 2160).to_le_bytes());
    a.l("upd_chk").b("4d39da").j("0f85", "upd_hash") // mov r10, [rcx+0xa0]; cmp r10, r11; jne
        .b("4c8b91c0000000").b("4d85d2").j("0f84", "upd_hash").b("49bb").c.extend((sw as u64 | (sh as u64) << 32).to_le_bytes());
    a.b("4d399aa8000000").j("0f85", "upd_hash").b("8089cc00000040"); // cmp [movie+0xa8], (sw, sh) ints; jne; or byte [rcx+0xcc], 0x40
    a.l("upd_hash").hud_hash(true, "upd_hud", "upd_orig")
        .l("upd_orig").b(upd).b("e9").to(HUD_UPDATE + upd.len() / 2)
        .l("upd_hud").b("534883ec20").b("65448b0c2548000000") // push rbx; sub rsp, 0x20; mov r9d, gs:[0x48]
        .b("488d1d").to(tids).b("4531db") // lea rbx, [tids]; xor r11d, r11d
        .l("upd_s1").b("31c0").b("f0460fb10c9b").j("0f84", "upd_s2") // xor eax, eax; lock cmpxchg [rbx+r11*4], r9d
        .b("41ffc3").b("4183fb08").j("0f82", "upd_s1").b("31db").j("e9", "upd_s3") // no free slot: rbx = 0
        .l("upd_s2").b("4a8d1c9b") // lea rbx, [rbx+r11*4]
        .l("upd_s3").j("e8", "upd_orig").b("4885db").j("0f84", "upd_s4").b("c70300000000") // free the slot
        .l("upd_s4").b("4883c4205bc3");
    let mut p: Vec<Patch> = vec![];
    // Each load: (flags kept) the scaled copy while the switch is 0 (or 2 on a hud/minimap update thread), else the real one.
    for (idx, (site, bytes)) in HUD_SITES.into_iter().enumerate() {
        let ins = hex(bytes);
        let n = ins.len();
        let d = if n == 10 { 5 } else { n - 4 }; // vpinsrd carries an imm8 after the displacement
        let target = (site + n).wrapping_add_signed(i32::from_le_bytes(ins[d..d + 4].try_into().unwrap()) as isize);
        assert!(target == UI_SIZE || target == UI_SIZE + 4, "{site:#x}");
        let stub = at + a.c.len();
        // per-site labels: the three forward jumps are patched by hand below
        a.b("9c"); // pushfq
        // debug builds only (--features sitex): a set byte at +0x30 + index keeps this read native (notes/tools/sitex.py)
        let j3 = cfg!(feature = "sitex").then(|| { a.cmp0(at + 0x30 + idx).b("0f85").d(0); a.c.len() });
        a.cmp0(off).b("0f84").d(0); // cmp byte [off], 0; je scaled
        let j0 = a.c.len();
        a.b("803d").to_imm(off).b("02").b("0f85").d(0); // cmp byte [off], 2; jne native
        let j1 = a.c.len();
        let chk = a.rva("chk");
        a.b("e8").to(chk).b("0f85").d(0); // call chk; jne native
        let j2 = a.c.len();
        for (i, src) in [gs + target - UI_SIZE, target].into_iter().enumerate() {
            let here = a.c.len();
            let set = |a: &mut Asm, j: usize| a.c[j - 4..j].copy_from_slice(&((here - j) as u32).to_le_bytes());
            if i == 0 { set(&mut a, j0); } else { set(&mut a, j1); set(&mut a, j2); if let Some(j3) = j3 { set(&mut a, j3); } }
            a.b("9d"); // popfq
            let s = a.c.len();
            a.c.extend(&ins);
            let next = at + a.c.len();
            a.c[s + d..s + d + 4].copy_from_slice(&rel(src, next));
            a.b("e9").to(site + n);
        }
        let mut j = vec![0xe9];
        j.extend(rel(stub, site + 5));
        j.resize(n, 0x90);
        p.push((site, ins, j));
    }
    pause_map(&mut a, &mut p, (w, h), (r(w as f64 * k), r(h as f64 * k)));
    p.extend(HUD_DEPTH.map(|(at, old)| (at, hex(old), vec![0x90; 6])));
    a.resolve();
    assert!(a.c.len() <= HUD_MEM);
    let mut j = vec![0xe9];
    j.extend(rel(a.rva("upd"), HUD_UPDATE + 5));
    j.resize(upd.len() / 2, 0x90);
    p.push((HUD_UPDATE, hex(upd), j));
    (a.c.clone(), p)
}

// ---- pause map under the scaled UI ----
// The map is a 3D view plus two overlay movies (blips, player, route), all sized from the UI size, while its cursor
// ring lives in a 16:9 stage centred in the UI. With the scaled UI the camera drew a UI-sized window into the screen
// (map zoomed about the top-left, player at K x the centre). Fix: the camera window and the overlay movies get the
// native size when they were handed the scaled UI size, and the cursor keeps its UI position in 16:9-stage px (+0x140
// of the cursor, which the ring's UI binding reads) while every game reader of it gets camera (native) px.
/// Set on Series S, where the UI (pause map included) is drawn into its own plane: UI-sized, scaled to the screen.
const SERIES_S_UI: usize = 0xA9438F4;
/// `frame_settings_mgr_apply` (stock prologue `41 57`: push r15). Forks like CNF detour it to force `uiResolution` to
/// 3840x2160 on Series S, in which case the pause map overlays project in 3840x2160 instead of the scaled UI size.
const SETTINGS_APPLY: usize = 0x1D70C40;
const MAP_CAM: (usize, &str) = (0xACA563, "c4e36921c310"); // vinsertps xmm0, xmm2, xmm3, 0x10: SetWindow (w, h)
const MAP_OVERLAYS: (usize, &str) = (0x2A60E7D, "c4e34121f610"); // vinsertps xmm6, xmm7, xmm6, 0x10: overlay size
const MAP_WINDOW: (usize, &str) = (0x1833EA0, "5657534883ec50"); // map window from the UI size (pause map) or constants
const CURSOR_X: (usize, &str) = (0x2324701, "c5fa100b488db740010000"); // vmovss xmm1, [rbx]; lea rsi, [rdi+0x140]
const CURSOR_Y: (usize, &str) = (0x2324714, "c5fa104b04"); // vmovss xmm1, [rbx+4]
const CURSOR_DRAW: (usize, &str) = (0x232474A, "c5fb1006488d542440c5f82902"); // px for the map renderer 0x2a7ebe0
/// Loads of the cursor's +0x140 (site, bytes, xmm, camera px; false = UI px for the normaliser that divides by it).
const CURSOR_READS: [(usize, &str, u8, bool); 5] = [
    (0x2324F1D, "c5fb108740010000", 0, true),  // pick 0x2a7eb60
    (0x2322FEC, "c5fb108640010000", 0, true),  // hover / blip hit 0x2324d50
    (0x23240FA, "c5fb108740010000", 0, true),  // getter 0x23240d0 (marker placement)
    (0x232415D, "c5fb10b140010000", 6, true),  // query 0x22da890
    (0x2324356, "c5fb108740010000", 0, false), // normaliser 0x2324330 (px / UI size)
];
// With the render size equal to the output size (disable_upscaling) the game gives the HUD the render-sized 3D depth buffer,
// which cut prompts and the rest of the scaled HUD off outside it. NOP the two `jne`s that choose it, so the game always
// allocates its own HUD depth (at the UI size) and hands that out, as it already does with FSR on.
const HUD_DEPTH: [(usize, &str); 2] = [
    (0x31A7DC, "0f858e08b504"),  // getter: native size -> scene depth
    (0x1EDBA18, "0f85d7130000"), // allocation: native size -> no HUD depth
];

/// The renderer converts camera px to and from window units with the map window (renderer +0x19a44), which stays
/// UI-sized, while its camera (+0x1a4e0, size at +0x1ac00) has the native size: locking stored the anchor at 1/K of the
/// screen and every 2D/3D toggle while locked threw the view toward the top-left. These read the camera's size instead
/// (the same as the window on Series S, where the camera keeps the UI size).
const MAP_CAM_SIZE: [(usize, &str, &str); 5] = [
    (0x2A7D60B, "c5fb10b1449a0100", "c5fb10b100ac0100"), // project 0x2a7d600: px / size
    (0x2A7D664, "c5fb1081449a0100", "c5fb108100ac0100"), // unproject 0x2a7d660: units * size
    (0x2A7D822, "c5f25e89449a0100", "c5f25e8900ac0100"), // pick 0x2a7d690, 2D branch: x / w
    (0x2A7D82E, "c5ea5e91489a0100", "c5ea5e9104ac0100"), // ... y / h
    (0x22C76D2, "488b80449a0100", "488b8000ac0100"),     // visible area 0x22c76a0: unprojects (0, 0) and (w, h)
];

fn pause_map(a: &mut Asm, p: &mut Vec<Patch>, (w, h): (u32, u32), (sw, sh): (u32, u32)) {
    let pair = |x: u32, y: u32| (x as f32).to_bits() as u64 | ((y as f32).to_bits() as u64) << 32;
    let mut hook = |a: &mut Asm, (site, bytes): (usize, &str)| {
        let mut j = vec![0xe9];
        j.extend(rel(a.at + a.c.len(), site + 5));
        j.resize(bytes.len() / 2, 0x90);
        p.push((site, hex(bytes), j));
    };
    // The original vinsertps, then xmm0 / xmm6 low pair (sw, sh) -> (w, h) on Series X; on Series S keep (sw, sh)
    // unless the fork detoured SETTINGS_APPLY to force 3840x2160 (CNF), in which case map to (3840, 2160).
    for (site, x, sx, set, done) in [
        (MAP_CAM, 0, "cam_s", "cam_set", "cam_done"),
        (MAP_OVERLAYS, 6, "ovl_s", "ovl_set", "ovl_done"),
    ] {
        hook(a, site);
        a.b(site.1).b("9c5051").b(if x == 0 { "c4e1f97ec0" } else { "c4e1f97ef0" }) // pushfq; push rax; push rcx; vmovq rax, xmm
            .b("48b9").c.extend(pair(sw, sh).to_le_bytes());
        a.b("4839c8").j("0f85", done) // cmp rax, rcx; jne done
            .cmp0(SERIES_S_UI).j("0f85", sx)
            .b("48b8").c.extend(pair(w, h).to_le_bytes());
        a.j("e9", set).l(sx).cmp_b(SETTINGS_APPLY, 0x41).j("0f84", done)
            .b("48b8").c.extend(pair(3840, 2160).to_le_bytes());
        a.l(set).b(if x == 0 { "c4e3f922c000" } else { "c4e3c922f000" }).l(done).b("59589d").b("e9").to(site.0 + site.1.len() / 2);
    }
    // Store: UI px -> 16:9-stage px (3840x2160, shown at scale s and offset o). Map renderer and readers: stage px -> camera px.
    hook(a, CURSOR_X);
    a.b("c5fa100b").j("c5f25c0d", "map_ox").j("c5f2590d", "map_is").b("488db740010000").b("e9").to(CURSOR_X.0 + 11);
    hook(a, CURSOR_Y);
    a.b("c5fa104b04").j("c5f25c0d", "map_oy").j("c5f2590d", "map_is").b("e9").to(CURSOR_Y.0 + 5);
    hook(a, CURSOR_DRAW);
    // Camera px = stage px + offset, times (w/sw, h/sh) on Series X; on Series S keep UI px unless CNF forced 3840x2160.
    a.b("c5fb1006").j("c5f85905", "map_s").j("c5f85805", "map_o").b("9c").cmp0(SERIES_S_UI).j("0f85", "draw_s")
        .j("c5f85905", "map_f").j("e9", "draw_done")
        .l("draw_s").cmp_b(SETTINGS_APPLY, 0x41).j("0f84", "draw_done").j("c5f85905", "map_fs")
        .l("draw_done").b("9d").b("488d542440c5f82902").b("e9").to(CURSOR_DRAW.0 + 13);
    const READ_S: [(&str, &str); 5] = [
        ("rd_s0", "rd_d0"), ("rd_s1", "rd_d1"), ("rd_s2", "rd_d2"), ("rd_s3", "rd_d3"), ("rd_s4", "rd_d4"),
    ];
    for (i, (site, bytes, x, cam)) in CURSOR_READS.into_iter().enumerate() {
        hook(a, (site, bytes));
        a.b(bytes).j(if x == 0 { "c5f85905" } else { "c5c85935" }, "map_s").j(if x == 0 { "c5f85805" } else { "c5c85835" }, "map_o");
        if cam {
            let mul = if x == 0 { "c5f85905" } else { "c5c85935" };
            a.b("9c").cmp0(SERIES_S_UI).j("0f85", READ_S[i].0)
                .j(mul, "map_f").j("e9", READ_S[i].1)
                .l(READ_S[i].0).cmp_b(SETTINGS_APPLY, 0x41).j("0f84", READ_S[i].1).j(mul, "map_fs")
                .l(READ_S[i].1).b("9d");
        }
        a.b("e9").to(site + 8);
    }
    // The overlay movies are created UI-sized before the map gets its window and the size setter above runs only on a
    // later resize: when MAP_WINDOW (rcx = map) leaves the map with the scaled UI size, its two overlay wrappers
    // (map+0x198f0 +0x38 / +0x90) still at that size get the target map size and their viewport re-applied (+0xcc |= 0x40).
    hook(a, MAP_WINDOW);
    a.b("53").b("4889cb").b("4883ec20").j("e8", "mw_orig") // push rbx; mov rbx, rcx; sub rsp, 0x20; call original
        .b("4c8b93349a0100").b("49bb").c.extend(pair(sw, sh).to_le_bytes()); // mov r10, [rbx+0x19a34]; mov r11, (sw, sh)
    a.b("4d39da").j("0f85", "mw_done") // cmp r10, r11; jne done
        .b("48ba").c.extend(pair(w, h).to_le_bytes());
    a.cmp0(SERIES_S_UI).j("0f84", "mw_set")
        .cmp_b(SETTINGS_APPLY, 0x41).j("0f84", "mw_done")
        .b("48ba").c.extend(pair(3840, 2160).to_le_bytes());
    a.l("mw_set");
    for (off, next) in [("28990100", "mw_n1"), ("80990100", "mw_done")] {
        a.b("488b8b").b(off).b("4885c9").j("0f84", next) // mov rcx, [rbx+0x198f0+0x38 / 0x90]; test rcx, rcx; jz
            .b("4c3999a0000000").j("0f85", next) // cmp [rcx+0xa0], r11; jne
            .b("488991a0000000").b("488991a8000000").b("8089cc00000040"); // mov [rcx+0xa0], rdx; mov [rcx+0xa8], rdx; or byte [rcx+0xcc], 0x40
        if next == "mw_n1" { a.l("mw_n1"); }
    }
    a.l("mw_done").b("4883c4205bc3") // add rsp, 0x20; pop rbx; ret
        .l("mw_orig").b(MAP_WINDOW.1).b("e9").to(MAP_WINDOW.0 + MAP_WINDOW.1.len() / 2);
    p.extend(MAP_CAM_SIZE.iter().map(|&(at, old, new)| (at, hex(old), hex(new))));
    let (ox, oy) = (((sw as f64 - sh as f64 * 16.0 / 9.0) / 2.0).max(0.0), ((sh as f64 - sw as f64 * 9.0 / 16.0) / 2.0).max(0.0));
    a.c.resize((a.c.len() + 15) & !15, 0xcc);
    a.l("map_o").l("map_ox").c.extend(f32b(ox));
    a.l("map_oy").c.extend(f32b(oy));
    a.c.extend([0; 8]);
    a.l("map_f");
    for v in [w as f64 / sw as f64, h as f64 / sh as f64, 1.0, 1.0] { a.c.extend(f32b(v)); }
    a.l("map_fs");
    for v in [3840.0 / sw as f64, 2160.0 / sh as f64, 1.0, 1.0] { a.c.extend(f32b(v)); }
    // Below 16:9 (or a UI under 2160 high) the stage is shown smaller than 3840x2160: the cursor ring sat at s x its spot.
    let s = (sw as f64).min(sh as f64 * 16.0 / 9.0) / 3840.0;
    a.l("map_s");
    for v in [s, s, 1.0, 1.0] { a.c.extend(f32b(v)); }
    a.l("map_is").c.extend(f32b(1.0 / s));
}

/// Fresh executable memory within rel32 reach above the game image.
fn alloc_near(base: usize, read: Read, bytes: usize) -> Option<usize> {
    let pe = u32::from_le_bytes(read(0x3c, 4)?.try_into().ok()?) as usize;
    let size = u32::from_le_bytes(read(pe + 0x50, 4)?.try_into().ok()?) as usize;
    let start = (base + size + 0xffff) & !0xffff;
    (0..0x4000).map(|i| start + i * 0x10000).find_map(|a| {
        let p = unsafe { VirtualAlloc(a as *mut c_void, bytes, 0x3000, 0x40) }; // commit|reserve, rwx
        (!p.is_null()).then_some(p as usize)
    })
}

/// Camera field of view multiplier.
fn fov(scale: f64, read: Read) -> Option<Vec<Patch>> {
    let orig = read(FOV_HOOK, 8)?;
    let mut j = vec![0xe9];
    j.extend(rel(CAVE2, FOV_HOOK + 5));
    j.extend([0x90; 3]);
    let cave = fov_cave(scale, &orig);
    Some(vec![(CAVE2, vec![0xcc; cave.len()], cave), (FOV_HOOK, orig, j)])
}

/// The title's own upscaler renders at 2/3 of the output size (+0x28f1e70 `mov dword [rcx+90h], 2/3`); 1.0 renders
/// natively. Already 1.0 (a fork's VICTORY_RENDER_SCALE=1): nothing to do. Other bytes: not this game, None.
fn full_render_scale(read: Read) -> Option<Vec<Patch>> {
    const AT: usize = 0x28f1e78;
    let (prefix, one) = (hex("c78190000000"), hex("c781900000000000803f"));
    let cur = read(AT, 10)?;
    if cur == one { Some(vec![]) } else { (cur[..6] == prefix[..]).then(|| vec![(AT, cur, one)]) }
}

/// The edits the options ask for. Err: not yet (`read` cannot read there yet, or expected bytes differ), with the
/// offsets of the differing bytes.
enum Upscaler {
    Fsr,
    #[allow(dead_code)]
    Xess,
}

fn fsr_renderer_patched(read: Read) -> bool {
    read(0x007e_9421, 8) == Some(hex("b807000000909090"))
        || read(0x028e_f69a, 14).is_some_and(|c| c[0] == 0xb8 && c[5..14] == hex("41898690000000eb0a"))
}

/// Detect which upscaler (FSR, XeSS placeholder) is present/enabled in the mapped image.
/// `Game` only targets the game's own built-in upscaling (leaving fork-level DLSS/FSR_4K alone); `Full` targets all VIctory/game upscaling.
fn detect_upscalers(mode: DisableUpscaling, read: Read) -> Vec<Upscaler> {
    if mode == DisableUpscaling::Off {
        return Vec::new();
    }
    if mode == DisableUpscaling::Game && std::env::var("VICTORY_DLSS").as_deref() == Ok("1") {
        return Vec::new();
    }
    let mut found = Vec::new();
    let fsr_scale = full_render_scale(read).is_some_and(|p| !p.is_empty());
    if (mode == DisableUpscaling::Full && fsr_renderer_patched(read)) || fsr_scale {
        found.push(Upscaler::Fsr);
    }
    // Placeholder for future built-in XeSS detection.
    let _xess_present = false;
    if _xess_present {
        found.push(Upscaler::Xess);
    }
    found
}

/// If a fork (e.g. VICTORY_FSR_4K or an upscaler preset) forced renderer 7 (FSR4) in the mapped image, cut it off
/// back to renderer 6 (the title's own temporal pass) and restore the stock upscaler sizing branch.
fn disable_fsr_4k(read: Read, restore_cmov: bool) -> Vec<Patch> {
    let mut p = Vec::new();
    if read(0x007e_9421, 8) == Some(hex("b807000000909090")) {
        p.push((0x007e_9421, hex("b807000000"), hex("b806000000")));
        if restore_cmov {
            p.push((0x007e_9426, hex("909090"), hex("0f45c1")));
        }
    }
    if let Some(cur) = read(0x028e_f69a, 14) && cur[0] == 0xb8 && cur[5..14] == hex("41898690000000eb0a") {
        p.push((0x028e_f69a, cur, hex("0fb6c04189869000000084c0750a")));
        let stock_native = hex("c5fa100528786d03eb08");
        if let Some(cur2) = read(0x028e_f6a8, 10) && cur2 != stock_native {
            p.push((0x028e_f6a8, cur2, stock_native));
        }
        let stock_scaled = hex("c5fa1005a2e28603");
        if let Some(cur3) = read(0x028e_f6b2, 8) && cur3 != stock_scaled {
            p.push((0x028e_f6b2, cur3, stock_scaled));
        }
    }
    p
}

/// The UI size (the output times hud_k), or None without a resolution.
pub fn ui_size(o: &Options) -> Option<(u32, u32)> {
    let res = o.res?;
    Some(hud_k(o).map_or(res, |k| ((res.0 as f64 * k).round() as u32, (res.1 as f64 * k).round() as u32)))
}

pub fn patch_list(o: &Options, read: Read) -> Result<Vec<Patch>, Vec<usize>> {
    let mut p = Vec::new();
    if let Some(res) = o.res {
        let ui = ui_size(o).unwrap_or(res);
        p.extend(resolution(res, ui, pool_px(o), o.hosted, read).ok_or_else(Vec::new)?);
    }
    if let Some(scale) = o.fov {
        p.extend(fov(scale, read).ok_or_else(Vec::new)?);
    }
    if o.disable_upscaling != DisableUpscaling::Off {
        let scale_patches = full_render_scale(read).ok_or_else(|| vec![0x28f1e78])?;
        for u in detect_upscalers(o.disable_upscaling, read) {
            match u {
                Upscaler::Fsr => {
                    p.extend(scale_patches.clone());
                    if o.disable_upscaling == DisableUpscaling::Full {
                        p.extend(disable_fsr_4k(read, o.res.is_none() || o.res == Some((1920, 1080))));
                    }
                }
                Upscaler::Xess => {} // placeholder
            }
        }
    }
    let bad = differing(&p, read);
    if bad.is_empty() { Ok(p) } else { Err(bad) }
}

/// Offsets of the patches whose expected bytes are not there.
fn differing(p: &[Patch], read: Read) -> Vec<usize> {
    p.iter().filter(|(at, old, _)| read(*at, old.len()).as_ref() != Some(old)).map(|x| x.0).collect()
}

fn offsets(v: &[usize]) -> String {
    let mut s = v.iter().take(8).map(|a| format!("{a:#x}")).collect::<Vec<_>>().join(", ");
    if v.len() > 8 { s += &format!(" and {} more", v.len() - 8) }
    s
}

// ---- game version ----
/// Game builds the offsets here are for: (PE TimeDateStamp, SizeOfImage) of the mapped game image, version.
const BUILDS: [(u32, u32, &str); 1] = [(0x6AF783D4, 0xB06D000, "1.0.2.1")];
/// The game image is far larger than anything else VIctory maps (victory.exe itself is about 17 MB).
const GAME_MIN_SIZE: u32 = 0x4000000;

/// (TimeDateStamp, SizeOfImage) from a mapped image's PE header.
fn image_id(read: Read) -> Option<(u32, u32)> {
    let u32_at = |rva: usize| read(rva, 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    let pe = u32_at(0x3c)? as usize;
    (read(pe, 4)? == b"PE\0\0").then_some(())?;
    Some((u32_at(pe + 8)?, u32_at(pe + 0x50)?))
}

/// True if the mapped PE image is a game executable rather than a large host/driver DLL (e.g. nvgpucomp64.dll).
fn is_game_image(id: (u32, u32), read: Read) -> bool {
    if BUILDS.iter().any(|b| (b.0, b.1) == id) {
        return true;
    }
    let Some(pe) = read(0x3c, 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize) else { return false };
    let Some(fh) = read(pe + 4, 20) else { return false };
    let nsec = u16::from_le_bytes(fh[2..4].try_into().unwrap()) as usize;
    let opt_sz = u16::from_le_bytes(fh[16..18].try_into().unwrap()) as usize;
    let sec_off = pe + 24 + opt_sz;
    if (0..nsec.min(64)).any(|i| read(sec_off + i * 40, 8).is_some_and(|n| n.starts_with(b".xbld\0"))) {
        return true;
    }
    let Some(exp_dir) = read(pe + 24 + 112, 4) else { return false };
    let exp_rva = u32::from_le_bytes(exp_dir.try_into().unwrap()) as usize;
    if exp_rva != 0
        && let Some(name_rva_b) = read(exp_rva + 12, 4)
        && let name_rva = u32::from_le_bytes(name_rva_b.try_into().unwrap()) as usize
        && let Some(name) = read(name_rva, 64)
    {
        let end = name.iter().position(|&b| b == 0).unwrap_or(name.len());
        if name[..end].len() > 4 && name[end - 4..end].eq_ignore_ascii_case(b".exe") {
            return true;
        }
    }
    false
}

/// The version in the game folder's MicrosoftGame.Config (VICTORY_GAME_DIR, else victory.toml's game_dir).
fn config_version() -> Option<String> {
    let dir = std::env::var_os("VICTORY_GAME_DIR").map(PathBuf::from).or_else(|| Some(game_exe()?.parent()?.to_path_buf()))?;
    identity_version(&std::fs::read_to_string(dir.join("MicrosoftGame.Config")).ok()?)
}

fn identity_version(t: &str) -> Option<String> {
    let id = &t[t.find("<Identity")?..];
    let v = &id[id.find("Version=\"")? + 9..];
    Some(v[..v.find('"')?].to_string())
}

/// Logs the game version; false = leave the game alone (not a supported build and ignore_gamever off).
fn version_ok(o: &Options, id: (u32, u32)) -> bool {
    if let Some(b) = BUILDS.iter().find(|b| (b.0, b.1) == id) {
        eprintln!("uw: game version {}", b.2);
        return true;
    }
    let supported = BUILDS.iter().map(|b| b.2).collect::<Vec<_>>().join(", ");
    let v = format!("{} (build {:08x}-{:x})", config_version().as_deref().unwrap_or("unknown"), id.0, id.1);
    if o.ignore_gamever {
        eprintln!("uw: game version {v} is not supported (supported: {supported}); ignore_gamever = true, patching anyway");
    } else {
        eprintln!("uw: invalid game version {v}, supported versions are {supported}; no ultrawide patches (ignore_gamever = true patches anyway)");
    }
    o.ignore_gamever
}

/// True when the options ask for any patch at all.
pub fn wanted(o: &Options) -> bool {
    o.res.is_some() || o.fov.is_some() || o.disable_upscaling != DisableUpscaling::Off
}

/// game_dir from victory.toml (VICTORY_CONFIG, the working directory, or next to this dll).
fn game_exe() -> Option<PathBuf> {
    let cands = [std::env::var_os("VICTORY_CONFIG").map(PathBuf::from), Some(PathBuf::from("victory.toml")), Some(dll_dir().join("victory.toml"))];
    for c in cands.into_iter().flatten() {
        if let Ok(t) = std::fs::read_to_string(&c) {
            for l in t.lines() {
                if let Some((k, v)) = l.split_once('=') && k.trim() == "game_dir" {
                    let v = v.trim().trim_matches(|c| c == '\'' || c == '"');
                    return Some(PathBuf::from(v).join("game_scarlett_master.exe"));
                }
            }
        }
    }
    None
}

/// Older versions could patch the game exe on disk (patch_mode = exe, with a .bak-uw copy of the original). The game
/// is only patched in memory now, so an exe left patched is put back from that copy (which a patched exe would
/// otherwise make the memory patches refuse).
pub fn restore_exe() {
    let Some(exe) = game_exe() else { return };
    let bak = exe.with_extension("exe.bak-uw");
    let Ok(orig) = std::fs::read(&bak) else { return };
    // Nothing to do when the exe is already the original (or the copy doesn't look like an exe).
    if orig.len() < 0x100000 || !orig.starts_with(b"MZ") || std::fs::read(&exe).is_ok_and(|e| e == orig) { return }
    match std::fs::rename(&bak, &exe) {
        Ok(()) => eprintln!("uw: restored the original {} from its .bak-uw", exe.display()),
        Err(e) => eprintln!("uw: cannot restore {} from its .bak-uw ({e}); restore it by hand", exe.display()),
    }
}

// ---- patch the mapped image in memory as soon as VIctory has mapped it ----
#[repr(C)] struct Mbi { base: usize, alloc: usize, ap: u32, _p1: u32, size: usize, state: u32, protect: u32, ty: u32, _p2: u32 }
unsafe extern "system" {
    fn VirtualQuery(a: *const c_void, i: *mut Mbi, n: usize) -> usize;
    fn ReadProcessMemory(p: *mut c_void, a: *const c_void, b: *mut c_void, n: usize, read: *mut usize) -> i32;
}
/// Copies n bytes, or None if any page is unreadable. Unlike a plain read it cannot fault: the host
/// (Dar***) maps and reprotects memory on other threads, so a page checked readable can be gone a moment later.
fn peek(addr: usize, n: usize) -> Option<Vec<u8>> {
    let mut v = vec![0u8; n];
    let mut got = 0usize;
    let ok = unsafe { ReadProcessMemory(-1isize as *mut c_void, addr as *const c_void, v.as_mut_ptr().cast(), n, &mut got) };
    (ok != 0 && got == n).then_some(v)
}

/// VODKA: whether the patcher's writes may still land, for a host that has to size memory from the outcome
/// ([`settle`]). The patcher claims it before its first write; a host that settles first closes it.
pub(crate) struct Gate(std::sync::atomic::AtomicU8);

impl Gate {
    const OPEN: u8 = 0;
    const WRITING: u8 = 1;
    const IN: u8 = 2;
    const CLOSED: u8 = 3;

    pub(crate) const fn new() -> Self {
        Self(std::sync::atomic::AtomicU8::new(Self::OPEN))
    }

    /// The patcher, before its first write: false once the gate is closed (write nothing).
    pub(crate) fn begin(&self) -> bool {
        use std::sync::atomic::Ordering;
        self.0
            .compare_exchange(
                Self::OPEN,
                Self::WRITING,
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_ok()
    }

    /// The patcher, after its last write.
    pub(crate) fn finish(&self) {
        self.0.store(Self::IN, std::sync::atomic::Ordering::Release);
    }

    pub(crate) fn closed(&self) -> bool {
        self.0.load(std::sync::atomic::Ordering::Acquire) == Self::CLOSED
    }

    /// The host: true when every patch of the list is in (waiting while they are being written); false, and the
    /// gate closed for good, when none is.
    pub(crate) fn settle(&self) -> bool {
        use std::sync::atomic::Ordering;
        loop {
            match self.0.compare_exchange(
                Self::OPEN,
                Self::CLOSED,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return false,
                Err(Self::WRITING) => std::thread::yield_now(),
                Err(state) => return state == Self::IN,
            }
        }
    }
}

/// The gate of this process's patcher.
pub(crate) static GATE: Gate = Gate::new();

pub fn memory_patcher(o: Options) {
    let start = std::time::Instant::now();
    // VODKA: built into vodka.exe, whose own image is large enough to look like a candidate; skip it.
    let own = unsafe { crate::sys::GetModuleHandleW(std::ptr::null()) } as usize;
    let (mut hud_mem, mut hud_tried): (Option<(usize, usize)>, bool) = (None, false); // (image base, stub page)
    let (mut pages_mem, mut pages_tried): (Option<(usize, usize)>, bool) = (None, false); // (image base, page array)
    let mut seen: Vec<(usize, (u32, u32), bool)> = vec![]; // (base, id, patchable)
    let mut bad: Vec<usize> = vec![]; // differing offsets
    // 30 min: a fork may prepare thousands of pipelines before it maps the game (VIctory-xmem: 8 min)
    while start.elapsed() < std::time::Duration::from_secs(1800) {
        if GATE.closed() {
            eprintln!("uw: the host went on without the patches; none made");
            return;
        }
        let mut addr = 0x10000usize;
        let mut m = Mbi { base: 0, alloc: 0, ap: 0, _p1: 0, size: 0, state: 0, protect: 0, ty: 0, _p2: 0 };
        while addr < 0x7fff_ffff_0000 && unsafe { VirtualQuery(addr as *const c_void, &mut m, size_of::<Mbi>()) } != 0 {
            // peek(), not a raw read: a plain read here crashed (0xc0000005) on Dar***.
            if m.state == 0x1000 && m.base == m.alloc && m.base != own && m.size >= 0x1000 && peek(m.base, 2).is_some_and(|b| b == b"MZ") {
                let base = m.base;
                let read = |rva: usize, n: usize| -> Option<Vec<u8>> { peek(base + rva, n) };
                let Some(id) = image_id(&read).filter(|id| id.1 >= GAME_MIN_SIZE) else { addr = m.base + m.size.max(0x1000); continue };
                let ok = match seen.iter().find(|s| s.0 == base && s.1 == id) {
                    Some(&(_, _, ok)) => ok,
                    None => {
                        let ok = is_game_image(id, &read) && version_ok(&o, id);
                        seen.push((base, id, ok));
                        ok
                    }
                };
                if !ok { addr = m.base + m.size.max(0x1000); continue }
                if !hud_tried && hud_k(&o).is_some() && read(SETVP, 6) == Some(hex("56574883ec68")) {
                    hud_tried = true;
                    hud_mem = alloc_near(base, &read, HUD_MEM).map(|m| (base, m));
                    if hud_mem.is_none() { eprintln!("uw: no memory near the game for the HUD scale"); }
                }
                let hud_at = hud_mem.filter(|h| h.0 == base).map(|h| h.1 - base);
                // VODKA (`hosted`) grows the page pool itself.
                if !pages_tried && !o.hosted && pool_px(&o).is_some() && read(0x1d488b1, 5) == Some(hex("be602c0000")) {
                    pages_tried = true;
                    pages_mem = alloc_near(base, &read, PAGES_MEM).map(|m| (base, m));
                    if pages_mem.is_none() { eprintln!("uw: no memory near the game for the page pool"); }
                }
                let pages_at = pages_mem.filter(|h| h.0 == base).map(|h| h.1 - base);
                // native: disable_upscaling, or the game's render scale is 1.0 already (a fork's VICTORY_RENDER_SCALE=1)
                let native = o.disable_upscaling != DisableUpscaling::Off || full_render_scale(&read).is_some_and(|p| p.is_empty());
                let mut extra = memory_only(&o, hud_at, pages_at);
                extra.extend(lighting(&o, native, tiles::create_device as *const () as u64));
                let extra_bad = differing(&extra, &read);
                let list = patch_list(&o, &read).map(|mut l| {
                    if extra_bad.is_empty() { l.extend(extra) } else { eprintln!("uw: game code differs at {}; HUD scale, menu and page pool patches left out", offsets(&extra_bad)) }
                    l
                });
                if let Err(b) = &list && !b.is_empty() { bad = b.clone() }
                if let Ok(list) = list {
                    if o.disable_upscaling == DisableUpscaling::Full && list.iter().any(|(at, _, _)| *at == 0x007e_9421 || *at == 0x028e_f69a) {
                        eprintln!("uw: disable_upscaling = full: disabled active FSR_4K/upscaler patch in memory");
                    }
                    // VODKA: nothing between begin and finish but the writes (a host settling waits for finish).
                    if !GATE.begin() {
                        eprintln!("uw: the host went on without the patches; none made");
                        return;
                    }
                    tiles::GAME.store(base, std::sync::atomic::Ordering::Relaxed);
                    for (at, _, new) in &list {
                        let mut old = 0u32;
                        unsafe {
                            VirtualProtect((base + at) as *mut c_void, new.len(), 0x40, &mut old);
                            std::ptr::copy_nonoverlapping(new.as_ptr(), (base + at) as *mut u8, new.len());
                            VirtualProtect((base + at) as *mut c_void, new.len(), old, &mut old);
                        }
                    }
                    GATE.finish();
                    eprintln!("uw: patched the game in memory at {base:#x} ({} patches)", list.len());
                    return;
                }
            }
            addr = m.base + m.size.max(0x1000);
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    if bad.is_empty() {
        eprintln!("uw: game image not found in memory; no ultrawide patches");
    } else {
        eprintln!("uw: game code differs at {}; no ultrawide patches", offsets(&bad));
    }
}


#[cfg(test)]
mod tests {
    use super::Gate;

    #[test]
    fn the_gate_answers_what_went_in_and_stops_late_patches() {
        // Settled before the patcher wrote: no patches, and none later.
        let g = Gate::new();
        assert!(!g.settle());
        assert!(g.closed());
        assert!(!g.begin());
        assert!(!g.settle());
        // Settled after every write: in.
        let g = Gate::new();
        assert!(g.begin());
        g.finish();
        assert!(g.settle());
        assert!(!g.closed());
        // Settled mid-write: waits for the last write, then in.
        let g = std::sync::Arc::new(Gate::new());
        assert!(g.begin());
        let host = std::thread::spawn({
            let g = g.clone();
            move || g.settle()
        });
        std::thread::sleep(std::time::Duration::from_millis(20));
        assert!(!host.is_finished());
        g.finish();
        assert!(host.join().unwrap());
    }

    #[test]
    fn game_version_is_read_from_the_header_and_the_config() {
        let mut img = vec![0u8; 0x200];
        img[0x3c] = 0x80;
        img[0x80..0x84].copy_from_slice(b"PE\0\0");
        img[0x88..0x8c].copy_from_slice(&0x6AF783D4u32.to_le_bytes());
        img[0xd0..0xd4].copy_from_slice(&0xB06D000u32.to_le_bytes());
        let read = |rva: usize, n: usize| img.get(rva..rva + n).map(|b| b.to_vec());
        assert_eq!(super::image_id(&read), Some((super::BUILDS[0].0, super::BUILDS[0].1)));
        let cfg = r#"<Game><Identity Name="x" Publisher="CN=y" Version="1.0.2.1" /><ExecutableList Version="9"/>"#;
        assert_eq!(super::identity_version(cfg).as_deref(), Some("1.0.2.1"));
        assert_eq!(super::offsets(&(1..=10).collect::<Vec<_>>()), "0x1, 0x2, 0x3, 0x4, 0x5, 0x6, 0x7, 0x8 and 2 more");
    }

    #[test]
    fn pools_grow_only_past_what_was_verified() {
        let o = |res, hud_scale, disable| crate::options::Options { res: Some(res), hud_scale, disable_upscaling: if disable { crate::options::DisableUpscaling::Full } else { crate::options::DisableUpscaling::Off }, ..Default::default() };
        assert_eq!(super::pool_px(&o((3440, 1440), None, false)), None, "default 4K-proportion UI");
        assert_eq!(super::pool_px(&o((3440, 1440), Some(0.8), false)), None, "6450x2700 UI ran on the stock pools");
        assert!(super::pool_px(&o((3840, 1080), Some(0.8), false)).is_some(), "9600x2700 UI on 32:9");
        assert!(super::pool_px(&o((3440, 1440), None, true)).is_some(), "native render");
        assert!(super::pool_px(&o((7680, 4320), None, false)).is_some());
        assert_eq!(super::hud_k(&o((7680, 1080), Some(0.8), false)), Some(16384.0 / 7680.0), "UI target capped at 16384 wide");
        assert_eq!(super::hud_k(&o((3440, 1440), None, false)), Some(1.5));
        assert_eq!(super::hud_k(&o((5120, 2160), None, false)), Some(1.01));
        assert_eq!(super::hud_k(&o((5120, 2160), Some(0.8), false)), Some(1.25));
        assert_eq!(super::hud_k(&o((3840, 2160), None, false)), None);
        assert_eq!(super::hud_k(&o((1440, 1080), None, false)), Some(3840.0 / 1440.0), "4:3: 3840 wide, not 2160 high");
    }

    #[test]
    fn vodka_hosts_the_toggle_where_its_capacities_cover_it() {
        use crate::options::{DisableUpscaling, Options};
        let o = |res, disable| Options {
            res: Some(res),
            disable_upscaling: if disable { DisableUpscaling::Full } else { DisableUpscaling::Off },
            ..Default::default()
        };
        assert!(super::host_covers(&o((3440, 1440), false)), "21:9 1440p: stock pools");
        assert!(super::host_covers(&o((5120, 1440), false)), "32:9 1440p");
        assert!(super::host_covers(&o((5120, 2160), false)), "21:9 2160p: render-target heap ~2.9 GB, under 3840 MB");
        assert!(!super::host_covers(&o((7680, 2160), false)), "32:9 2160p: past VODKA's heap");
        assert!(super::host_covers(&o((2560, 1440), true)), "native 1440p fits the stock 4K-equivalent pool");
        assert!(!super::host_covers(&o((2562, 1440), true)));
        assert!(!super::host_covers(&Options { res: None, ..o((2560, 1440), true) }));
        assert!(!super::host_covers(&Options { hud_scale: Some(0.8), ..o((3840, 960), true) }));
        assert!(!super::host_covers(&o((3440, 1440), true)), "native render: the page pool stays with the mod");
        assert!(!super::host_covers(&Options { disable_upscaling: DisableUpscaling::Game, ..o((3440, 1440), false) }));
        assert!(super::host_covers(&Options::default()), "no resolution: nothing to grow");
    }

    #[test]
    fn native_scale_outside_16_9_uses_the_pause_map_hooks() {
        let mut o = crate::options::Options { res: Some((5120, 2160)), ..Default::default() };
        let has_map = |o: &crate::options::Options| super::memory_only(o, Some(0xB100000), None)
            .iter().any(|patch| patch.0 == super::MAP_CAM.0);
        assert_eq!(super::ui_size(&o), Some((5171, 2182)));
        assert!(has_map(&o));
        o.res = Some((3840, 2160));
        assert_eq!(super::ui_size(&o), Some((3840, 2160)));
        assert!(!has_map(&o));
    }

    #[test]
    fn full_render_scale_only_on_the_title_bytes() {
        let at = |b: &'static str| move |_: usize, _: usize| Some(super::hex(b));
        let p = super::full_render_scale(&at("c78190000000abaa2a3f")).unwrap();
        assert_eq!(p[0].2[6..], 1.0f32.to_le_bytes());
        assert!(super::full_render_scale(&at("c781900000000000803f")).unwrap().is_empty(), "a fork already did it");
        assert!(super::full_render_scale(&at("90909090909090909090")).is_none(), "another image");
    }

    #[test]
    fn menu_cave_dump() {
        let c = super::menu_cave(3440, 1440, 1.5, 0x1122334455667788);
        assert_eq!(&c[c.len() - 11..c.len() - 5], &super::hex("56574883ec68")[..]);
    }

    #[test]
    fn menu_cave_scale_follows_the_hud_factor() {
        let has = |c: &[u8], k: f32| c.windows(4).any(|w| w == k.to_le_bytes());
        let (a, b) = (super::menu_cave(3440, 1440, 1.5, 1), super::menu_cave(3440, 1440, 1.25, 1));
        assert!(has(&a, 1.5) && !has(&a, 1.25) && has(&b, 1.25) && !has(&b, 1.5));
    }

    #[test]
    fn lighting_is_only_hooked_past_4096_render_px() {
        let n = |w, native| super::lighting(&crate::options::Options { res: Some((w, 1440)), ..Default::default() }, native, 1).len();
        assert_eq!((n(4096, true), n(4097, true), n(5120, false), n(6144, false), n(7680, false)), (0, 2, 0, 0, 2));
        let p = super::lighting(&crate::options::Options { res: Some((5120, 1440)), ..Default::default() }, true, 1);
        assert_eq!(p[1].1, super::hex("ff25923e8500"), "the thunk as the game has it");
    }

    #[test]
    fn fit_cave_hooks_the_design_getter() {
        let c = super::fit_cave();
        // ends in jmp to the getter the replaced call went to, and the replaced bytes are the game's
        let end = super::FIT_CAVE + c.len();
        assert_eq!(i32::from_le_bytes(c[c.len() - 4..].try_into().unwrap()) as i64, super::DESIGN_GETTER as i64 - end as i64);
        let o = crate::options::Options { res: Some((3440, 1440)), ..Default::default() };
        let p = super::memory_only(&o, None, None);
        assert!(p.iter().any(|(at, old, new)| *at == super::FIT_HOOK && *old == super::hex("e8497d51ff") && new[0] == 0xe8));
    }

    #[test]
    fn loading_art_is_fitted_unless_fill() {
        let (c, _) = super::showall_cave();
        assert!(super::SHOWALL_CAVE + c.len() <= super::MENU_CAVE);
        assert!(super::FIT_CAVE + super::fit_cave().len() <= super::SHOWALL_CAVE);
        let o = |fill| crate::options::Options { res: Some((3440, 1440)), loading_fill: fill, ..Default::default() };
        let hooked = |p: Vec<super::Patch>| p.iter().any(|x| x.0 == super::SCALE_MODE_READ && x.1 == super::hex("8b86f0000000"));
        assert!(hooked(super::memory_only(&o(false), None, None)));
        assert!(!hooked(super::memory_only(&o(true), None, None)));
    }

    #[test]
    fn hud_stubs_dump() {
        let at = 0xB100000;
        let (c, p) = super::hud_stubs(3440, 1440, 1.5, at);
        assert_eq!(p.len(), 78 + super::MAP_CAM_SIZE.len() + super::HUD_DEPTH.len());
        assert_eq!(&c[0x20..0x28], &[0x28, 0x14, 0, 0, 0x70, 0x08, 0, 0]); // 5160 x 2160
        let cam = |a: &usize| super::MAP_CAM_SIZE.iter().any(|m| m.0 == *a) || super::HUD_DEPTH.iter().any(|d| d.0 == *a); // in-place edits, not hooks
        assert!(p.iter().all(|(a, old, new)| old.len() == new.len() && *a < at && (cam(a) || new[0] == 0xe9)));
    }

    #[test]
    fn non_game_large_dlls_are_skipped_by_is_game_image() {
        let mut img = vec![0u8; 0x400];
        img[0x3c] = 0x80;
        img[0x80..0x84].copy_from_slice(b"PE\0\0");
        img[0x86..0x88].copy_from_slice(&1u16.to_le_bytes()); // 1 section
        img[0x94..0x96].copy_from_slice(&240u16.to_le_bytes()); // optional header size
        // Export directory at RVA 0x200, Name RVA 0x240
        img[0x80 + 24 + 112..0x80 + 24 + 116].copy_from_slice(&0x200u32.to_le_bytes());
        img[0x200 + 12..0x200 + 16].copy_from_slice(&0x240u32.to_le_bytes());
        img[0x240..0x240 + 16].copy_from_slice(b"nvgpucomp64.dll\0");
        // Section 0 at 0x80 + 24 + 240 = 0x188: .text
        img[0x188..0x188 + 6].copy_from_slice(b".text\0");
        let read = |rva: usize, n: usize| img.get(rva..rva + n).map(|b| b.to_vec());
        // Unknown build with .dll export and no .xbld must be rejected (e.g. 6ae0fbe3-6e46000)
        assert!(!super::is_game_image((0x6ae0fbe3, 0x6e46000), &read));
        // Known build is accepted even without scanning sections
        assert!(super::is_game_image((0x6AF783D4, 0xB06D000), &read));
        // Unknown build with .exe export name is accepted
        img[0x240..0x240 + 25].copy_from_slice(b"game_scarlett_master.exe\0");
        assert!(super::is_game_image((0x11111111, 0xB06D000), &|rva, n| img.get(rva..rva + n).map(|b| b.to_vec())));
        // Unknown build with .xbld section is accepted even without export name
        img[0x240..0x240 + 16].copy_from_slice(b"nvgpucomp64.dll\0");
        img[0x188..0x188 + 6].copy_from_slice(b".xbld\0");
        assert!(super::is_game_image((0x11111111, 0xB06D000), &|rva, n| img.get(rva..rva + n).map(|b| b.to_vec())));
    }

    #[test]
    fn full_render_scale_accepts_a_fork_scale() {
        let at_perf = |_: usize, _: usize| Some(super::hex("c781900000000000003f"));
        let p = super::full_render_scale(&at_perf).unwrap();
        assert_eq!(p[0].2[6..], 1.0f32.to_le_bytes());
    }

    #[test]
    fn disable_fsr_4k_reverts_active_upscaler_patch() {
        let read = |rva: usize, _n: usize| match rva {
            0x007e_9421 => Some(super::hex("b807000000909090")),
            0x028e_f69a => Some(super::hex("b80300000041898690000000eb0a")),
            0x028e_f6a8 => Some(super::hex("c5fa10050000003feb08")),
            0x028e_f6b2 => Some(super::hex("c5fa1005f0ffffff")),
            _ => None,
        };
        let patches = super::disable_fsr_4k(&read, true);
        assert_eq!(patches.len(), 5);
        assert_eq!(patches[0], (0x007e_9421, super::hex("b807000000"), super::hex("b806000000")));
        assert_eq!(patches[1], (0x007e_9426, super::hex("909090"), super::hex("0f45c1")));
        assert_eq!(patches[2].0, 0x028e_f69a);
        assert_eq!(super::disable_fsr_4k(&read, false).len(), 4);
    }
}

#[cfg(test)]
mod output_tests {
    #[test]
    fn output_dump() {
        let (at, old, new) = super::output(7680, 4320);
        assert_eq!((at, old.len(), new.len()), (0x224352b, 61, 61));
        assert_eq!(&new[1..5], &7680u32.to_le_bytes());
        assert_eq!(&new[12..16], &4320u32.to_le_bytes());
    }

    #[test]
    fn output_accepts_fork_prepatched_bytes() {
        let xmem_2560 = super::output_code(2560, 1440);
        let p = super::resolve_output(3440, 1440, xmem_2560.clone()).unwrap();
        assert_eq!(p.1, xmem_2560);
        assert_eq!(p.2, super::output_code(3440, 1440));
        assert!(super::resolve_output(2560, 1440, xmem_2560).is_none());
        let junk = vec![0x90; 61];
        let fail = super::resolve_output(3440, 1440, junk.clone()).unwrap();
        assert_ne!(fail.1, junk, "unknown bytes must still fail differing()");
    }
}

#[cfg(test)]
mod pool_tests {
    fn pool_after(cur: &str) -> Option<Vec<u8>> {
        let cur = super::hex(cur);
        let read = |at: usize, n: usize| Some(if at == 0x247ad45 { cur.clone() } else { vec![0; n] });
        let p = super::resolution((2560, 1080), (5120, 2160), None, false, &read)?;
        p.into_iter().find(|x| x.0 == 0x247ad45).map(|x| x.2)
    }

    #[test]
    fn a_fork_sized_pool_is_kept_not_shrunk() {
        // Dar***'s Series X 1440 image: ecx = 94 MB, which also holds the UI plane. Both grow to fit 2560x1080
        // with its 5120x2160 UI (two buffers each, 12 bytes/px: about 168 MB), never below what was there.
        let new = pool_after("b800002005b90000e005").unwrap();
        let (s, x) = (u32::from_le_bytes(new[1..5].try_into().unwrap()), u32::from_le_bytes(new[6..10].try_into().unwrap()));
        assert!(s > 0x5e00000 && x == s, "{s:#x} {x:#x}");
        // Stock Series X (64 MB, UI plane elsewhere) stays as it was.
        assert_eq!(pool_after("b800002005b900000004").unwrap()[6..], 0x4000000u32.to_le_bytes());
    }

    #[test]
    fn series_x_pool_covers_padded_ultrawide_output_when_the_mod_owns_it() {
        let o = super::Options { res: Some((5440, 1440)), ..Default::default() };
        assert!(!super::host_covers(&o));
        let ui = super::ui_size(&o).unwrap();
        assert_eq!(ui, (8160, 2160));
        let read = |at: usize, n: usize| {
            Some(if at == 0x247ad45 { super::hex("b800002005b900000004") } else { vec![0; n] })
        };
        let patches = super::resolution(o.res.unwrap(), ui, super::pool_px(&o), false, &read).unwrap();
        let pool = &patches.iter().find(|p| p.0 == 0x247ad45).unwrap().2;
        let x = u32::from_le_bytes(pool[6..10].try_into().unwrap());
        // Two 5440x1440 surfaces occupy 43 by 12 tiles apiece (#940).
        // A grown block can also hold both 8160x2160 UI buffers (64 by 17).
        assert_eq!(x, 202 * 1024 * 1024);
        assert!(x >= 2 * (43 * 12 + 64 * 17) * 65536);
    }

    #[test]
    fn hosted_leaves_the_capacities_to_vodka() {
        // Stock bytes at every capacity site, so an unhosted run would patch them all.
        let read = |at: usize, n: usize| {
            Some(match at {
                0x247ad45 => super::hex("b800002005b900000004"),
                0x1d488ac => super::hex("b890120000"),
                _ => vec![0; n],
            })
        };
        let heaps = [0x6186250 + 8 + 16, 0x6186250 + 0x50 + 8 + 16];
        let capacity = |at: usize| at == 0x247ad45 || at == 0x1d488ac || at == 0x193e1e3 || at == 0x193e202 || heaps.contains(&at);
        // 3840x2400 at 2/3 is past 4K's pixels: pool_px is Some, as for the heaviest 16:10 choice.
        let px = Some(3840 * 2400);
        let unhosted = super::resolution((3840, 2400), (3840, 2400), px, false, &read).unwrap();
        assert!(unhosted.iter().any(|p| capacity(p.0)));
        let hosted = super::resolution((3840, 2400), (3840, 2400), px, true, &read).unwrap();
        assert!(!hosted.iter().any(|p| capacity(p.0)), "{:x?}", hosted.iter().map(|p| p.0).collect::<Vec<_>>());
        // The resolution and aspect patches are still made.
        assert!(hosted.iter().any(|p| p.0 == 0x224352b) && hosted.iter().any(|p| p.0 == super::FALLBACK));
    }
}

