//! The title's first-person view (`larp_game::hooks::FirstPerson`).
//!
//! [`install_view_state`] hooks `view_state::Update` (`title+0x42240E0`) right
//! before the native 1P toggle check to drive one-shot transitions through the
//! title's own `SetViewMode` and distance-preset helpers, unlocks and registers
//! the title's native 1P/3P prompt (`0x5596a781`), and suppresses redundant 1P
//! transition blinks queued by camera sub-states while already in first-person
//! view.
//!
//! The title's own 1P/3P prompt is what makes the view reachable from a
//! controller, alongside the settings' `first_person`, its row of the menu,
//! and F7.
//!
//! Ported from LarpCity (larpcity/larp, GPL-3.0-or-later,
//! `crates/larp-hle/src/firstperson.rs`, 729379e). Vodka's own addition: every
//! change of the view, the prompt's included, is passed on to
//! `larp_gpu::framewarp` ([`store`]).

use std::cell::RefCell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use larp_game::hooks::{FirstPerson as FirstPersonHooks, ViewStateLayout};
use larp_loader::callhook::{self, Regs};

const THIRD_PERSON: u32 = 0;
const FIRST_PERSON: u32 = 2;
const DEFAULT_TP_DIST: u32 = 2;
const NATIVE_FP_PROMPT_HASH: u32 = 0x5596_A781;
const FP_BLINK_LAYER: u32 = 0x11;
// Build 1.0.2.1 prompt-manager fired list offsets (`title+0x42242BA`).
const PROMPT_FIRED_COUNT_AT: usize = 0xE94;
const PROMPT_FIRED_LIST_AT: usize = 0xE98;
// Build 1.0.2.1 `camGameplayDirector` and metadata offsets (`title+0x420F3E0`).
const GP_META_AT: usize = 0x270;
const GP_META_FP_BLINK_AT: usize = 0x190;
const GP_FP_ACTIVE_AT: usize = 0xBEC;
const GP_SWITCHED_TO_TP_AT: usize = 0xBF1;
const GP_SWITCHED_TO_FP_AT: usize = 0xBF2;

const SYNC_NONE: u8 = 0;
const SYNC_OFF: u8 = 1;
const SYNC_ON: u8 = 2;

struct ViewStateRuntime {
    layout: ViewStateLayout,
    after_stub: usize,
    set_view_mode: usize,
    get_pref_dist: usize,
    apply_dist_mode: usize,
    update_presets: usize,
    register_prompt: usize,
    prompt_fired: usize,
    prompt_mgr: usize,
    dominant_director: usize,
    gameplay_director: usize,
}

static ON: AtomicBool = AtomicBool::new(false);
static APPLIED: AtomicBool = AtomicBool::new(false);
/// Pending native-prompt toggle for `settings::menu` (`SYNC_NONE`, `SYNC_OFF`, `SYNC_ON`).
static NATIVE_SYNC: AtomicU8 = AtomicU8::new(SYNC_NONE);
static VS_RT: OnceLock<ViewStateRuntime> = OnceLock::new();

thread_local! {
    static VS_CALLS: RefCell<Vec<(u64, u64)>> = const { RefCell::new(Vec::new()) };
}

/// Sets the first-person view switch (`crate::settings`).
pub fn set(on: bool) {
    NATIVE_SYNC.store(SYNC_NONE, Ordering::Release);
    store(on);
}

/// The switch's value, also given to frame warping.
fn store(on: bool) {
    ON.store(on, Ordering::Release);
    larp_gpu::framewarp::set_first_person(on);
}

pub fn on() -> bool {
    ON.load(Ordering::Acquire)
}

/// Consumes a pending toggle triggered by the title's native 1P/3P prompt so
/// `settings::menu` can keep its displayed row and F7 toggle aligned without
/// rewriting `settings.ini`.
pub(crate) fn take_native_sync() -> Option<bool> {
    match NATIVE_SYNC.swap(SYNC_NONE, Ordering::AcqRel) {
        SYNC_OFF => Some(false),
        SYNC_ON => Some(true),
        _ => None,
    }
}

fn ptr_ok(addr: u64) -> bool {
    addr >= 0x10000 && addr < 0x0000_7FFF_FFFF_0000
}

struct ViewStateOps {
    set_view_mode: unsafe fn(*mut u8, u32),
    get_pref_dist: unsafe fn(*mut u8) -> u32,
    apply_dist_mode: unsafe fn(*mut u8, u32, u32),
    update_presets: unsafe fn(*mut u8),
    is_gameplay_dominant: fn() -> bool,
    native_fp_pressed: fn() -> bool,
}

fn title_native_fp_pressed() -> bool {
    let Some(rt) = VS_RT.get() else {
        return false;
    };
    // SAFETY: mapped prompt manager global (`+0xE94` count, `+0xE98` array) and `title+0x14C9A0`.
    unsafe {
        let mgr = (rt.prompt_mgr as *const u64).read_unaligned();
        if !ptr_ok(mgr) {
            return false;
        }
        let count = (mgr as *const u8).add(PROMPT_FIRED_COUNT_AT).cast::<u32>().read_unaligned();
        let list = (mgr as *const u8).add(PROMPT_FIRED_LIST_AT).cast::<u64>().read_unaligned();
        if count == 0 || !ptr_ok(list) {
            return false;
        }
        let f = std::mem::transmute::<usize, extern "C" fn(u32, u64, u32) -> u8>(rt.prompt_fired);
        f(count, list, NATIVE_FP_PROMPT_HASH) != 0
    }
}

fn title_is_gameplay_dominant() -> bool {
    let Some(rt) = VS_RT.get() else {
        return false;
    };
    // SAFETY: mapped title globals (`ms_DominantRenderedDirector`, `ms_GameplayDirector`).
    unsafe {
        let dom = (rt.dominant_director as *const u64).read_unaligned();
        let gp = (rt.gameplay_director as *const u64).read_unaligned();
        gp != 0 && dom == gp
    }
}

/// Returns whether a camera-behavior AnimPostFX start is a redundant 1P transition
/// blink fired while the gameplay camera is already settled in first-person view.
fn should_suppress_cam_blink(
    layer: u32,
    fx_hash: u32,
    fp_blink_hash: u32,
    gameplay_dominant: bool,
    gp_fp_active: bool,
    gp_switched_to_tp: bool,
    gp_switched_to_fp: bool,
) -> bool {
    layer == FP_BLINK_LAYER
        && fp_blink_hash != 0
        && fx_hash == fp_blink_hash
        && gameplay_dominant
        && gp_fp_active
        && !gp_switched_to_tp
        && !gp_switched_to_fp
}

unsafe extern "C" fn cam_postfx_start_entered(regs: *mut Regs) {
    // SAFETY: `callhook` saved volatile registers; `rcx` is effect hash, `rdx` is layer.
    let regs = unsafe { &mut *regs };
    let layer = regs.rdx as u32;
    if layer != FP_BLINK_LAYER {
        return;
    }
    let Some(rt) = VS_RT.get() else {
        return;
    };
    // SAFETY: mapped gameplay director global and its metadata pointer (`title+0x420F3E0`).
    let suppress = unsafe {
        let gp = (rt.gameplay_director as *const u64).read_unaligned();
        if !ptr_ok(gp) {
            return;
        }
        let p = gp as *const u8;
        let meta = p.add(GP_META_AT).cast::<u64>().read_unaligned();
        if !ptr_ok(meta) {
            return;
        }
        let fp_blink_hash = (meta as *const u8).add(GP_META_FP_BLINK_AT).cast::<u32>().read_unaligned();
        should_suppress_cam_blink(
            layer,
            regs.rcx as u32,
            fp_blink_hash,
            title_is_gameplay_dominant(),
            p.add(GP_FP_ACTIVE_AT).read() != 0,
            p.add(GP_SWITCHED_TO_TP_AT).read() != 0,
            p.add(GP_SWITCHED_TO_FP_AT).read() != 0,
        )
    };
    if suppress {
        // `title+0xB2CB00` returns immediately without locking when `hash == 0`.
        regs.rcx = 0;
    }
}

unsafe fn title_set_view_mode(vs: *mut u8, mode: u32) {
    if let Some(rt) = VS_RT.get() {
        // SAFETY: `rt.set_view_mode` is `SetViewMode(view_state *, u32)` on the update thread.
        unsafe { std::mem::transmute::<usize, extern "C" fn(*mut u8, u32)>(rt.set_view_mode)(vs, mode) };
    }
}

unsafe fn title_get_pref_dist(vs: *mut u8) -> u32 {
    if let Some(rt) = VS_RT.get() {
        // SAFETY: `rt.get_pref_dist` is `GetPreferredDistance(view_state *) -> u32` on the update thread.
        unsafe { std::mem::transmute::<usize, extern "C" fn(*mut u8) -> u32>(rt.get_pref_dist)(vs) }
    } else {
        DEFAULT_TP_DIST
    }
}

unsafe fn title_apply_dist_mode(vs: *mut u8, dist: u32, fallback_ac: u32) {
    if let Some(rt) = VS_RT.get() {
        // SAFETY: `rt.apply_dist_mode` is `ApplyDistanceMode(view_state *, u32, u32)` on the update thread.
        unsafe { std::mem::transmute::<usize, extern "C" fn(*mut u8, u32, u32)>(rt.apply_dist_mode)(vs, dist, fallback_ac) };
    }
}

unsafe fn title_update_presets(vs: *mut u8) {
    if let Some(rt) = VS_RT.get() {
        // SAFETY: `rt.update_presets` is `UpdatePresets(view_state *)` on the update thread.
        unsafe { std::mem::transmute::<usize, extern "C" fn(*mut u8)>(rt.update_presets)(vs) };
    }
}

/// Applies one-shot native first-person transitions inside `view_state::Update`
/// right where the title's own 1P toggle input runs (after preset restore and
/// `title+0x20B9640`, before override apply and suppression handling).
///
/// # Safety
/// `vs` is the live view-state object matching `layout` on the update thread.
unsafe fn step_view_state(vs: *mut u8, layout: &ViewStateLayout, ops: &ViewStateOps) {
    // SAFETY: caller guarantees `vs` is a valid live view-state matching `layout`.
    unsafe {
        let mode_ptr = vs.add(layout.mode_at).cast::<u32>();
        let override_target = vs.add(layout.override_target_at).cast::<i32>().read_unaligned();
        let suppress_frame = vs.add(layout.suppress_frame_at).read();
        let suspended_fp_ptr = vs.add(layout.suspended_fp_at);
        let override_active = vs.add(layout.override_active_at).read();
        let pref_tp_ptr = vs.add(layout.pref_tp_at);
        let ped_forbids_fp = vs.add(layout.ped_forbids_fp_at).read();
        let user_toggled_ptr = vs.add(layout.user_toggled_at);
        let use_pref_dist = vs.add(layout.use_pref_dist_at).read();
        let director_override = vs.add(layout.director_override_at).read();

        let ext_suppress = {
            let owner = vs.add(layout.suppress_owner_at).cast::<u64>().read_unaligned();
            let flag_ptr = vs.add(layout.suppress_flag_ptr_at).cast::<u64>().read_unaligned();
            owner != 0 && ptr_ok(flag_ptr) && (flag_ptr as *const u8).read_unaligned() != 0
        };

        let mode = mode_ptr.read_unaligned();
        let suspended_fp = suspended_fp_ptr.read();
        let gameplay_dominant = (ops.is_gameplay_dominant)();

        let blocked_for_entry = suppress_frame != 0
            || ped_forbids_fp != 0
            || (override_active != 0 && override_target == THIRD_PERSON as i32);
        let suppressed = blocked_for_entry || suspended_fp != 0 || director_override != 0 || ext_suppress;

        // Mirror `view_state::Update`'s native prompt guards before syncing option state,
        // then let the title's own prompt handler apply the toggle right below.
        if (ops.native_fp_pressed)() {
            if director_override == 0 {
                if mode == THIRD_PERSON {
                    if !blocked_for_entry {
                        store(true);
                        APPLIED.store(true, Ordering::Relaxed);
                        NATIVE_SYNC.store(SYNC_ON, Ordering::Release);
                    }
                } else {
                    store(false);
                    APPLIED.store(false, Ordering::Relaxed);
                    NATIVE_SYNC.store(SYNC_OFF, Ordering::Release);
                }
            }
            return;
        }

        if on() {
            let applied = APPLIED.load(Ordering::Relaxed);
            // Wait until gameplay camera is dominant (skipping boot/AFK cinematics,
            // cutscenes, wardrobe/barber scripted cameras), then enter or restore 1P.
            // The title disables 3P distance cycling (`+0x84 = 0`) while `mode == 2`,
            // so only `NATIVE_FP_PROMPT_HASH` (handled above) exits 1P from in-game.
            if gameplay_dominant && !suppressed && (!applied || mode == THIRD_PERSON) {
                (ops.set_view_mode)(vs, FIRST_PERSON);
                user_toggled_ptr.write(1);
                pref_tp_ptr.write(0);
                (ops.update_presets)(vs);
                APPLIED.store(true, Ordering::Relaxed);
            }
            return;
        }

        if !APPLIED.load(Ordering::Relaxed) {
            return;
        }

        suspended_fp_ptr.write(0);
        if !gameplay_dominant || director_override != 0 {
            return;
        }

        APPLIED.store(false, Ordering::Relaxed);
        (ops.set_view_mode)(vs, THIRD_PERSON);
        if use_pref_dist != 0 {
            let dist = (ops.get_pref_dist)(vs);
            (ops.apply_dist_mode)(vs, if dist == 0 { DEFAULT_TP_DIST } else { dist }, 1);
        }
        user_toggled_ptr.write(1);
        pref_tp_ptr.write(1);
        (ops.update_presets)(vs);
    }
}

unsafe extern "C" fn view_state_pre_toggle_entered(regs: *mut Regs) {
    // SAFETY: `callhook` saved volatile registers; `rcx` is `view_state *this`.
    let regs = unsafe { &mut *regs };
    let Some(rt) = VS_RT.get() else {
        return;
    };
    if !ptr_ok(regs.rcx) {
        return;
    }
    VS_CALLS.with(|c| c.borrow_mut().push((regs.ret, regs.rcx)));
    regs.ret = rt.after_stub as u64;
}

unsafe extern "C" fn view_state_pre_toggle_returned(_rax: u64, slot: *mut u64) {
    let Some((ret, vs)) = VS_CALLS.with(|c| c.borrow_mut().pop()) else {
        std::process::abort();
    };
    // SAFETY: `after_stub` stack return slot.
    unsafe { *slot = ret };
    let Some(rt) = VS_RT.get() else {
        return;
    };
    const OPS: ViewStateOps = ViewStateOps {
        set_view_mode: title_set_view_mode,
        get_pref_dist: title_get_pref_dist,
        apply_dist_mode: title_apply_dist_mode,
        update_presets: title_update_presets,
        is_gameplay_dominant: title_is_gameplay_dominant,
        native_fp_pressed: title_native_fp_pressed,
    };
    // SAFETY: `vs` is the live view-state object on the update thread.
    unsafe { step_view_state(vs as *mut u8, &rt.layout, &OPS) };
}

fn should_inject_native_fp_prompt(mgr: u64, existing_hash: u32, ctx: u64) -> bool {
    ptr_ok(mgr) && ptr_ok(ctx) && existing_hash != NATIVE_FP_PROMPT_HASH
}

/// Injects `NATIVE_FP_PROMPT_HASH` (`0x5596a781`) before `redirect_call` lets the
/// hooked `0xb36375c2` camera-cycle `RegisterPrompt` call proceed unmodified.
unsafe extern "C" fn register_prompt_entered(regs: *mut Regs) {
    let Some(rt) = VS_RT.get() else {
        return;
    };
    // SAFETY: `callhook` saved volatile registers; `rcx` is prompt manager, `rdx` is hash, `r8` is context.
    let r = unsafe { &*regs };
    if !should_inject_native_fp_prompt(r.rcx, r.rdx as u32, r.r8) {
        return;
    }
    // SAFETY: same `RegisterPrompt(mgr, hash, ctx)` signature as the hooked call site (`title+0x417E80`).
    unsafe {
        std::mem::transmute::<usize, extern "C" fn(u64, u32, u64) -> u64>(rt.register_prompt)(
            r.rcx,
            NATIVE_FP_PROMPT_HASH,
            r.r8,
        );
    }
}

/// Installs the native `view_state::Update` hooks, unlocks the title's native 1P/3P
/// prompt, and suppresses redundant 1P transition blinks from camera sub-states.
/// Returns whether the primary `view_state::Update` hook is in place, without
/// which the first-person option does nothing.
///
/// # Safety
/// `base` is the mapped title image and no title thread runs yet.
pub unsafe fn install_view_state(base: usize, p: &FirstPersonHooks) -> bool {
    let after_stub = match callhook::after_stub(view_state_pre_toggle_returned) {
        Ok(stub) => stub,
        Err(e) => {
            tracing::warn!(
                error = %e,
                "first-person: failed to allocate view_state return stub; the first-person option does nothing"
            );
            return false;
        }
    };
    let _ = VS_RT.set(ViewStateRuntime {
        layout: p.view_state_layout,
        after_stub,
        set_view_mode: base + p.set_view_mode,
        get_pref_dist: base + p.get_pref_dist,
        apply_dist_mode: base + p.apply_dist_mode,
        update_presets: base + p.update_presets,
        register_prompt: base + p.register_prompt_target,
        prompt_fired: base + p.prompt_fired,
        prompt_mgr: base + p.prompt_mgr,
        dominant_director: base + p.dominant_director,
        gameplay_director: base + p.gameplay_director,
    });

    let site = base + p.view_state_pre_toggle_call;
    let target = base + p.view_state_pre_toggle_target;
    // Install the primary `view_state::Update` hook first; leave the rest untouched if it fails.
    // SAFETY: caller guarantees mapped image before title threads start; `redirect_call` verifies call target.
    match unsafe { callhook::redirect_call(site, target, view_state_pre_toggle_entered) } {
        Ok(()) => tracing::debug!(
            rva = format_args!("{:#x}", p.view_state_pre_toggle_call),
            "hook: first-person view_state pre-toggle installed"
        ),
        Err(e) => {
            tracing::warn!(
                error = %e,
                rva = format_args!("{:#x}", p.view_state_pre_toggle_call),
                "first-person: view_state pre-toggle hook failed; the first-person option does nothing"
            );
            return false;
        }
    }

    // Patch `CanActivate()` of the native 1P prompt (`NATIVE_FP_PROMPT_HASH`) from refusal `0x198` to `1`.
    // SAFETY: mapped image before title threads start; `patch_bytes` verifies expected instruction bytes.
    match unsafe {
        callhook::patch_bytes(
            base + p.native_prompt_allow_patch,
            &[0xB8, 0x98, 0x01, 0x00, 0x00],
            &[0xB8, 0x01, 0x00, 0x00, 0x00],
        )
    } {
        Ok(()) => tracing::debug!(
            rva = format_args!("{:#x}", p.native_prompt_allow_patch),
            "hook: native 1P prompt unlocked"
        ),
        Err(e) => tracing::warn!(
            error = %e,
            rva = format_args!("{:#x}", p.native_prompt_allow_patch),
            "first-person: native 1P prompt unlock failed"
        ),
    }

    // SAFETY: mapped image before title threads start; `redirect_call` verifies call target.
    match unsafe {
        callhook::redirect_call(
            base + p.register_prompt_call,
            base + p.register_prompt_target,
            register_prompt_entered,
        )
    } {
        Ok(()) => tracing::debug!(
            rva = format_args!("{:#x}", p.register_prompt_call),
            "hook: native 1P prompt registration installed"
        ),
        Err(e) => tracing::warn!(
            error = %e,
            rva = format_args!("{:#x}", p.register_prompt_call),
            "first-person: native 1P prompt registration hook failed"
        ),
    }

    // SAFETY: mapped image before title threads start; `redirect_call` verifies call target.
    match unsafe {
        callhook::redirect_call(
            base + p.cam_postfx_start_call,
            base + p.cam_postfx_start_target,
            cam_postfx_start_entered,
        )
    } {
        Ok(()) => tracing::debug!(
            rva = format_args!("{:#x}", p.cam_postfx_start_call),
            "hook: first-person camera blink suppression installed"
        ),
        Err(e) => tracing::warn!(
            error = %e,
            rva = format_args!("{:#x}", p.cam_postfx_start_call),
            "first-person: camera blink suppression hook failed"
        ),
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_LAYOUT: ViewStateLayout = ViewStateLayout {
        suppress_owner_at: 0x30,
        suppress_flag_ptr_at: 0x38,
        mode_at: 0x98,
        override_target_at: 0xA8,
        suppress_frame_at: 0xD3,
        suspended_fp_at: 0xD4,
        override_active_at: 0xD6,
        pref_tp_at: 0xD8,
        ped_forbids_fp_at: 0xDE,
        user_toggled_at: 0xDF,
        use_pref_dist_at: 0xE8,
        director_override_at: 0xE9,
    };

    unsafe fn mock_set_view_mode(vs: *mut u8, mode: u32) {
        // SAFETY: test-owned 0x100-byte buffer.
        unsafe { vs.add(0x98).cast::<u32>().write_unaligned(mode) };
    }

    unsafe fn mock_get_pref_dist(vs: *mut u8) -> u32 {
        // SAFETY: test-owned 0x100-byte buffer.
        unsafe { vs.add(0xBC).cast::<u32>().read_unaligned() }
    }

    unsafe fn mock_apply_dist_mode(vs: *mut u8, dist: u32, _fallback: u32) {
        // SAFETY: test-owned 0x100-byte buffer; records applied 3P distance at +0xAC.
        unsafe { vs.add(0xAC).cast::<u32>().write_unaligned(dist) };
    }

    static MOCK_GAMEPLAY_DOM: AtomicBool = AtomicBool::new(true);
    static MOCK_NATIVE_FP_PRESSED: AtomicBool = AtomicBool::new(false);

    unsafe fn mock_update_presets(_vs: *mut u8) {}

    fn mock_is_gameplay_dominant() -> bool {
        MOCK_GAMEPLAY_DOM.load(Ordering::Relaxed)
    }

    fn mock_native_fp_pressed() -> bool {
        MOCK_NATIVE_FP_PRESSED.load(Ordering::Relaxed)
    }

    const MOCK_OPS: ViewStateOps = ViewStateOps {
        set_view_mode: mock_set_view_mode,
        get_pref_dist: mock_get_pref_dist,
        apply_dist_mode: mock_apply_dist_mode,
        update_presets: mock_update_presets,
        is_gameplay_dominant: mock_is_gameplay_dominant,
        native_fp_pressed: mock_native_fp_pressed,
    };

    fn make_vs() -> Vec<u8> {
        let mut buf = vec![0u8; 0x100];
        buf[0xA8..0xAC].copy_from_slice(&(-1i32).to_le_bytes());
        buf[0xBC..0xC0].copy_from_slice(&DEFAULT_TP_DIST.to_le_bytes());
        buf[0xD8] = 1;
        buf[0xE8] = 1;
        buf
    }

    fn rd32(buf: &[u8], off: usize) -> u32 {
        u32::from_le_bytes(buf[off..off + 4].try_into().unwrap())
    }

    fn wr32(buf: &mut [u8], off: usize, v: u32) {
        buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
    }

    fn wr64(buf: &mut [u8], off: usize, v: u64) {
        buf[off..off + 8].copy_from_slice(&v.to_le_bytes());
    }

    #[test]
    fn native_view_state_toggle_handles_suppressions_prompt_sync_and_exit() {
        let mut vs = make_vs();
        let ext_flag = AtomicU8::new(1);
        set(false);
        APPLIED.store(false, Ordering::Relaxed);
        MOCK_NATIVE_FP_PRESSED.store(false, Ordering::Relaxed);
        MOCK_GAMEPLAY_DOM.store(true, Ordering::Relaxed);

        // Off at boot: view_state untouched.
        unsafe { step_view_state(vs.as_mut_ptr(), &TEST_LAYOUT, &MOCK_OPS) };
        assert_eq!(rd32(&vs, 0x98), THIRD_PERSON);
        assert_eq!(vs[0xD8], 1);
        assert_eq!(take_native_sync(), None);

        // Refused native 1P prompt (ped_forbids_fp, suppress_frame, override_to_3p, director_override)
        // does not flip option state or emit a menu sync.
        MOCK_NATIVE_FP_PRESSED.store(true, Ordering::Relaxed);
        for (off, val) in [(0xDE, 1u8), (0xD3, 1u8), (0xE9, 1u8)] {
            vs[off] = val;
            unsafe { step_view_state(vs.as_mut_ptr(), &TEST_LAYOUT, &MOCK_OPS) };
            assert!(!on());
            assert_eq!(take_native_sync(), None);
            vs[off] = 0;
        }
        vs[0xD6] = 1;
        wr32(&mut vs, 0xA8, THIRD_PERSON);
        unsafe { step_view_state(vs.as_mut_ptr(), &TEST_LAYOUT, &MOCK_OPS) };
        assert!(!on());
        assert_eq!(take_native_sync(), None);
        vs[0xD6] = 0;
        wr32(&mut vs, 0xA8, (-1i32) as u32);

        // Allowed native 1P prompt syncs ON/APPLIED and queues menu sync for both enter and exit.
        unsafe { step_view_state(vs.as_mut_ptr(), &TEST_LAYOUT, &MOCK_OPS) };
        assert!(on());
        assert!(APPLIED.load(Ordering::Relaxed));
        assert_eq!(take_native_sync(), Some(true));
        wr32(&mut vs, 0x98, FIRST_PERSON);
        unsafe { step_view_state(vs.as_mut_ptr(), &TEST_LAYOUT, &MOCK_OPS) };
        assert!(!on());
        assert!(!APPLIED.load(Ordering::Relaxed));
        assert_eq!(take_native_sync(), Some(false));
        wr32(&mut vs, 0x98, THIRD_PERSON);
        MOCK_NATIVE_FP_PRESSED.store(false, Ordering::Relaxed);

        // Boot cinematic (non-gameplay director) and ext_suppress defer 1P entry.
        MOCK_GAMEPLAY_DOM.store(false, Ordering::Relaxed);
        set(true);
        unsafe { step_view_state(vs.as_mut_ptr(), &TEST_LAYOUT, &MOCK_OPS) };
        assert_eq!(rd32(&vs, 0x98), THIRD_PERSON);
        MOCK_GAMEPLAY_DOM.store(true, Ordering::Relaxed);
        wr64(&mut vs, 0x30, 0x1_0000);
        wr64(&mut vs, 0x38, ext_flag.as_ptr() as u64);
        unsafe { step_view_state(vs.as_mut_ptr(), &TEST_LAYOUT, &MOCK_OPS) };
        assert_eq!(rd32(&vs, 0x98), THIRD_PERSON);
        ext_flag.store(0, Ordering::Relaxed);

        // Gameplay camera takes over with no suppressions: enters 1P.
        unsafe { step_view_state(vs.as_mut_ptr(), &TEST_LAYOUT, &MOCK_OPS) };
        assert_eq!(rd32(&vs, 0x98), FIRST_PERSON);
        assert_eq!(vs[0xD8], 0);
        assert_eq!(vs[0xDF], 1);

        // Character swap sets suspended_fp and drops to 3P: we do not fight it.
        vs[0xDF] = 0;
        wr32(&mut vs, 0x98, THIRD_PERSON);
        vs[0xD4] = 1;
        unsafe { step_view_state(vs.as_mut_ptr(), &TEST_LAYOUT, &MOCK_OPS) };
        assert_eq!(rd32(&vs, 0x98), THIRD_PERSON);
        assert_eq!(vs[0xDF], 0);

        // Wardrobe / save load resets to 3P with suspended_fp cleared: re-enters 1P.
        vs[0xD4] = 0;
        vs[0xD8] = 1;
        unsafe { step_view_state(vs.as_mut_ptr(), &TEST_LAYOUT, &MOCK_OPS) };
        assert_eq!(rd32(&vs, 0x98), FIRST_PERSON);
        assert_eq!(vs[0xD8], 0);

        // Turning off while non-gameplay director or director_override is active defers exit.
        set(false);
        MOCK_GAMEPLAY_DOM.store(false, Ordering::Relaxed);
        unsafe { step_view_state(vs.as_mut_ptr(), &TEST_LAYOUT, &MOCK_OPS) };
        assert_eq!(rd32(&vs, 0x98), FIRST_PERSON);
        assert!(APPLIED.load(Ordering::Relaxed));
        MOCK_GAMEPLAY_DOM.store(true, Ordering::Relaxed);
        vs[0xE9] = 1;
        unsafe { step_view_state(vs.as_mut_ptr(), &TEST_LAYOUT, &MOCK_OPS) };
        assert_eq!(rd32(&vs, 0x98), FIRST_PERSON);
        vs[0xE9] = 0;

        // With `pref_dist == 0`, exiting falls back to `DEFAULT_TP_DIST`.
        wr32(&mut vs, 0xBC, 0);
        unsafe { step_view_state(vs.as_mut_ptr(), &TEST_LAYOUT, &MOCK_OPS) };
        assert_eq!(rd32(&vs, 0x98), THIRD_PERSON);
        assert_eq!(rd32(&vs, 0xAC), DEFAULT_TP_DIST);
        assert_eq!(vs[0xD8], 1);
        assert!(!APPLIED.load(Ordering::Relaxed));

        // With `use_pref_dist == 0`, exiting skips `apply_dist_mode`.
        set(true);
        unsafe { step_view_state(vs.as_mut_ptr(), &TEST_LAYOUT, &MOCK_OPS) };
        assert_eq!(rd32(&vs, 0x98), FIRST_PERSON);
        wr32(&mut vs, 0xAC, 99);
        vs[0xE8] = 0;
        set(false);
        unsafe { step_view_state(vs.as_mut_ptr(), &TEST_LAYOUT, &MOCK_OPS) };
        assert_eq!(rd32(&vs, 0x98), THIRD_PERSON);
        assert_eq!(rd32(&vs, 0xAC), 99);
    }

    #[test]
    fn suppresses_1p_camera_blink_only_when_already_in_first_person() {
        const BLINK: u32 = 0xB3BB_5C45;
        // Settled in 1P on gameplay director: redundant phone / handheld transition blink is suppressed.
        assert!(should_suppress_cam_blink(FP_BLINK_LAYER, BLINK, BLINK, true, true, false, false));
        // Third-person phone open/close keeps its blink.
        assert!(!should_suppress_cam_blink(FP_BLINK_LAYER, BLINK, BLINK, true, false, false, false));
        // Active 3P <-> 1P switch frame keeps its blink.
        assert!(!should_suppress_cam_blink(FP_BLINK_LAYER, BLINK, BLINK, true, true, true, false));
        assert!(!should_suppress_cam_blink(FP_BLINK_LAYER, BLINK, BLINK, true, true, false, true));
        // Non-gameplay camera director (cutscene/wardrobe) is left alone.
        assert!(!should_suppress_cam_blink(FP_BLINK_LAYER, BLINK, BLINK, false, true, false, false));
        // Unrelated PostFX hash or layer is left alone.
        assert!(!should_suppress_cam_blink(FP_BLINK_LAYER, 0x1234_5678, BLINK, true, true, false, false));
        assert!(!should_suppress_cam_blink(0x0C, BLINK, BLINK, true, true, false, false));
        assert!(!should_suppress_cam_blink(FP_BLINK_LAYER, 0, 0, true, true, false, false));
    }

    #[test]
    fn native_fp_prompt_injection_guards_pointers_and_avoids_duplicate_hash() {
        const VALID_PTR: u64 = 0x1000_0000;
        const CAM_CYCLE_HASH: u32 = 0xB363_75C2;

        // Hooked 3P camera-cycle call injects the native 1P prompt once before proceeding with 0xb36375c2.
        assert!(should_inject_native_fp_prompt(VALID_PTR, CAM_CYCLE_HASH, VALID_PTR));
        // Already registering the native 1P prompt hash skips injection to prevent duplication.
        assert!(!should_inject_native_fp_prompt(VALID_PTR, NATIVE_FP_PROMPT_HASH, VALID_PTR));
        // Invalid manager or context pointers skip injection.
        assert!(!should_inject_native_fp_prompt(0, CAM_CYCLE_HASH, VALID_PTR));
        assert!(!should_inject_native_fp_prompt(VALID_PTR, CAM_CYCLE_HASH, 0));
    }
}
