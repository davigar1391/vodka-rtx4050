//! The title's life cycle. A console title is never told it is closing:
//! quitting it or launching a new game first suspends it (its suspend
//! routines run, and it has a second to save) and then ends the process.
//! Closing the title's window does the same here; a new launch then starts
//! `larp` again, which waits for this process to be gone.
#![allow(non_snake_case)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]
#![allow(clippy::too_many_arguments)]

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use windows_sys::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
use windows_sys::Win32::UI::WindowsAndMessaging::{self as wm, HMENU};
use windows_sys::core::{PCSTR, PCWSTR, w};

use crate::{HleModule, hle_export};

type Routine = extern "system" fn(quiesced: u8, context: *mut c_void);

/// Registration id, routine and context of each suspend routine.
static ROUTINES: Mutex<Vec<(usize, Routine, usize)>> = Mutex::new(Vec::new());

fn routines() -> MutexGuard<'static, Vec<(usize, Routine, usize)>> {
    ROUTINES.lock().unwrap_or_else(|e| e.into_inner())
}

/// How long the console lets suspend routines run before it ends the title.
const SUSPEND_DEADLINE: Duration = Duration::from_secs(1);

const ERROR_INVALID_PARAMETER: u32 = 87;

pub extern "system" fn RegisterAppStateChangeNotification(
    routine: Option<Routine>,
    context: *mut c_void,
    registration: *mut usize,
) -> u32 {
    let Some(routine) = routine else {
        return ERROR_INVALID_PARAMETER;
    };
    if registration.is_null() {
        return ERROR_INVALID_PARAMETER;
    }
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    routines().push((id, routine, context as usize));
    // SAFETY: checked non-null; the title passes room for its registration.
    unsafe { registration.write(id) };
    0
}

pub extern "system" fn UnregisterAppStateChangeNotification(registration: usize) {
    routines().retain(|&(id, ..)| id != registration);
}

/// The window procedure a title window had before ours.
const TITLE_PROC: PCWSTR = w!("larp.wndproc");

pub extern "system" fn CreateWindowExW(
    ex_style: u32,
    class: PCWSTR,
    name: PCWSTR,
    style: u32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    parent: HWND,
    menu: HMENU,
    instance: HINSTANCE,
    param: *const c_void,
) -> HWND {
    let (x, y, width, height) = fit(parent, x, y, width, height);
    // SAFETY: the title's own arguments, forwarded (the size fitted).
    let hwnd = unsafe {
        wm::CreateWindowExW(
            ex_style, class, name, style, x, y, width, height, parent, menu, instance, param,
        )
    };
    hook(hwnd);
    hwnd
}

/// See [`CreateWindowExW`].
pub extern "system" fn CreateWindowExA(
    ex_style: u32,
    class: PCSTR,
    name: PCSTR,
    style: u32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    parent: HWND,
    menu: HMENU,
    instance: HINSTANCE,
    param: *const c_void,
) -> HWND {
    let (x, y, width, height) = fit(parent, x, y, width, height);
    // SAFETY: the title's own arguments, forwarded (the size fitted).
    let hwnd = unsafe {
        wm::CreateWindowExA(
            ex_style, class, name, style, x, y, width, height, parent, menu, instance, param,
        )
    };
    hook(hwnd);
    hwnd
}

/// A console title sizes its window to its render target (
/// the title: 3840x2160 on a Series X), which can exceed the host's screen.
/// A top-level window larger than the work area is shrunk to fit, keeping
/// its proportions, and centred; what it shows is scaled to it (the swap
/// chain stretches).
fn fit(parent: HWND, x: i32, y: i32, width: i32, height: i32) -> (i32, i32, i32, i32) {
    let mut area = RECT::default();
    // SAFETY: `area` receives the primary monitor's work area.
    let known =
        unsafe { wm::SystemParametersInfoW(wm::SPI_GETWORKAREA, 0, (&raw mut area).cast(), 0) };
    let fitted = fit_into(&area, width, height);
    if !parent.is_null() || known == 0 || fitted == (width, height) {
        return (x, y, width, height);
    }
    tracing::debug!(width, height, to = ?fitted, "title window: fitted to the screen");
    let (w, h) = fitted;
    let left = area.left + (area.right - area.left - w) / 2;
    let top = area.top + (area.bottom - area.top - h) / 2;
    (left, top, w, h)
}

/// `width` x `height` scaled down to fit `area`, or unchanged if it fits
/// (or is `CW_USEDEFAULT`).
fn fit_into(area: &RECT, width: i32, height: i32) -> (i32, i32) {
    let (aw, ah) = (area.right - area.left, area.bottom - area.top);
    if width <= 0 || height <= 0 || aw <= 0 || ah <= 0 || (width <= aw && height <= ah) {
        return (width, height);
    }
    let scale = f64::min(
        f64::from(aw) / f64::from(width),
        f64::from(ah) / f64::from(height),
    );
    (
        (f64::from(width) * scale) as i32,
        (f64::from(height) * scale) as i32,
    )
}

/// Puts our procedure in front of the title's.
fn hook(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    // SAFETY: a window this thread just created. The title's procedure is
    // stored before ours can run.
    unsafe {
        let title = wm::GetWindowLongPtrW(hwnd, wm::GWLP_WNDPROC);
        wm::SetPropW(hwnd, TITLE_PROC, title as *mut c_void);
        wm::SetWindowLongPtrW(hwnd, wm::GWLP_WNDPROC, window_proc as *const () as isize);
    }
}

extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // A close: the user's (close button, Alt+F4, window or taskbar menu),
    // or a WM_CLOSE sent to the window from outside (Task Manager's End
    // task, taskkill without /F, a tool). A console title never sees
    // either; passed on, a WM_CLOSE reaches the title's procedure, which
    // destroys the window under the swap chain and frame generation.
    if larp_gpu::closes_game_window(hwnd, message, wparam) {
        end_title("window closed", Box::new(|| {}));
        return 0;
    }
    // System commands the game window should swallow rather than passing to
    // DefWindowProcW:
    // - SC_KEYMENU: Alt or F10 puts the window into a modal menu loop on the
    //   title's thread with no menu bar, stalling the title until it aborts.
    // - SC_SCREENSAVE / SC_MONITORPOWER (power-off or low-power, lparam != -1):
    //   Windows can still trigger the screensaver / lockscreen during
    //   gamepad-only play even while SetThreadExecutionState is active, because
    //   gamepad input does not reset the Win32 user idle timer (#3712).
    if suppresses_syscommand(message, wparam, lparam) {
        return 0;
    }
    // Alt+Enter is the layer's (a console title has no such key): the
    // window the picture is shown in becomes a borderless one over its
    // monitor, or goes back.
    if larp_gpu::alt_enter(hwnd, message, wparam, lparam) {
        return 0;
    }
    // Mouse and keyboard (`gameinput::mnk`): buttons, the wheel, the cursor.
    if let Some(handled) = larp_gpu::window_input(hwnd, message, wparam, lparam) {
        return handled;
    }
    // SAFETY: the procedure `hook` stored, called the way the system would.
    unsafe {
        let title = wm::GetPropW(hwnd, TITLE_PROC);
        if message == wm::WM_NCDESTROY {
            wm::RemovePropW(hwnd, TITLE_PROC);
        }
        let title = std::mem::transmute::<*mut c_void, wm::WNDPROC>(title);
        wm::CallWindowProcW(title, hwnd, message, wparam, lparam)
    }
}

/// Win32 `SC_SCREENSAVE` (`WM_SYSCOMMAND` wParam), omitted from `windows-sys`
/// `Win32::UI::WindowsAndMessaging` in 0.61.
const SC_SCREENSAVE: u32 = 0xF140;

/// Returns `true` when `window_proc` should swallow a `WM_SYSCOMMAND`
/// message instead of forwarding it to `DefWindowProcW`.
///
/// The low 4 bits of `wparam` are reserved for internal Windows use and must
/// be masked off with `0xFFF0` per Win32 `WM_SYSCOMMAND` documentation.
fn suppresses_syscommand(message: u32, wparam: WPARAM, lparam: LPARAM) -> bool {
    if message != wm::WM_SYSCOMMAND {
        return false;
    }
    match (wparam & 0xFFF0) as u32 {
        wm::SC_KEYMENU | SC_SCREENSAVE => true,
        // lparam == -1 means the display is powering on (wake); only block
        // low-power (1) and power-off (2) requests.
        wm::SC_MONITORPOWER => lparam != -1,
        _ => false,
    }
}

/// The window the picture is shown in is gone (`larp_gpu::on_window_gone`:
/// destroyed under the swap chain): the title ends as on a close, with no
/// `std::process::exit`, whose DLL teardown would run under the frame
/// generation threads.
pub(crate) fn window_gone() {
    end_title("window gone", Box::new(|| {}));
}

/// Stop accepting async saves and drain pending commits while the save
/// workers are still running. Call only when the title is ending.
pub fn drain_saves() {
    super::xgamesave::shutdown();
}

/// Suspends the title as the console does when it ends it, runs `then`
/// (once), then ends the process. Returns at once; later calls do nothing.
pub(crate) fn end_title(why: &'static str, then: Box<dyn FnOnce() + Send>) {
    static ENDING: AtomicBool = AtomicBool::new(false);
    if ENDING.swap(true, Ordering::SeqCst) {
        return;
    }
    let suspend = routines().clone();
    tracing::info!(routines = suspend.len(), "title: suspending ({why})");
    // Whoever comes first (the routines or the deadline) runs `then`; the
    // other waits for it, so the process never ends halfway through.
    let then = std::sync::Arc::new(Mutex::new(Some(then)));
    let finish = move |how: &str| {
        let mut then = then.lock().unwrap_or_else(|e| e.into_inner());
        tracing::info!("title: ending ({how})");
        if let Some(then) = then.take() {
            // Suspend routines can submit saves. Drain before relaunch or
            // termination even when the suspend deadline won the race.
            drain_saves();
            then();
        }
        end();
    };
    let late = finish.clone();
    // Not on the calling thread: titles hand the suspend to their window
    // thread and wait for it inside the routine.
    std::thread::spawn(move || {
        larp_tracy::thread_name("larp: title suspend routines");
        super::placement::title_thread();
        for (_, routine, context) in suspend {
            routine(1, context as *mut c_void);
        }
        finish("suspended");
    });
    std::thread::spawn(move || {
        std::thread::sleep(SUSPEND_DEADLINE);
        late("did not finish suspending in time");
    });
}

/// Set in the environment of a relaunched `larp`: an inherited handle
/// of the process it replaces.
const RELAUNCHED_FROM: &str = "LARP_RELAUNCHED_FROM";

/// Starts `larp` again with `args` (after the title has suspended); the
/// new process waits until this one has ended.
pub(crate) fn relaunch(args: Vec<std::ffi::OsString>) {
    use windows_sys::Win32::Foundation::{DUPLICATE_SAME_ACCESS, DuplicateHandle, HANDLE};
    let mut me: HANDLE = std::ptr::null_mut();
    // SAFETY: an inheritable duplicate of our own process handle.
    let duplicated = unsafe {
        DuplicateHandle(
            GetCurrentProcess(),
            GetCurrentProcess(),
            GetCurrentProcess(),
            &mut me,
            0,
            1,
            DUPLICATE_SAME_ACCESS,
        )
    } != 0;
    let spawned = std::env::current_exe().and_then(|exe| {
        let mut command = std::process::Command::new(exe);
        command.args(&args);
        if duplicated {
            command.env(RELAUNCHED_FROM, (me as usize).to_string());
        }
        command.spawn()
    });
    match spawned {
        Ok(child) => tracing::info!(pid = child.id(), ?args, "relaunch: started"),
        Err(e) => tracing::warn!(%e, "relaunch: failed, the title just ends"),
    }
}

/// In a relaunched `larp`: waits (30 s at most) for the process it
/// replaces to be gone, so the two never share the title's files.
pub fn wait_for_previous() {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::Threading::WaitForSingleObject;
    let Some(handle) = std::env::var(RELAUNCHED_FROM)
        .ok()
        .and_then(|h| h.parse::<usize>().ok())
    else {
        return;
    };
    // SAFETY: removing our own variable before any other thread reads it.
    unsafe { std::env::remove_var(RELAUNCHED_FROM) };
    let handle = handle as HANDLE;
    // SAFETY: the inherited process handle the previous process gave us.
    unsafe {
        WaitForSingleObject(handle, 30_000);
        CloseHandle(handle);
    }
}

fn end() {
    // Release stiff DualSense triggers and stop pad rumble before ending.
    super::gameinput::shutdown();
    // Compiled host pipelines kept for the next run.
    larp_gpu::pipeline::save_pipeline_cache();
    larp_gpu::dlss::nr::clean_exit(0);
    larp_core::logging::shutdown();
    // SAFETY: ends this process, as the console ends a suspended title.
    unsafe { TerminateProcess(GetCurrentProcess(), 0) };
}

pub(crate) fn module() -> HleModule {
    HleModule {
        name: "lifecycle",
        dlls: &[
            "api-ms-win-core-psm-appnotify-*",
            "ext-ms-win-rtcore-ntuser-window-*",
        ],
        exports: vec![
            hle_export!(RegisterAppStateChangeNotification),
            hle_export!(UnregisterAppStateChangeNotification),
            hle_export!(CreateWindowExW),
            hle_export!(CreateWindowExA),
        ],
    }
}

// Adapted from rinsrevenge's #385. The real shutdown path terminates
// the process, so only exercise it in a separately filtered test binary.
#[cfg(test)]
mod close_tests {
    use super::*;
    use std::process::{Command, Stdio};
    use std::time::Instant;

    const CHILD: &str = "VODKA_TEST_WINDOW_LOST";

    #[test]
    fn lost_window_suspends_once_and_has_a_deadline() {
        let test = concat!(module_path!(), "::lost_window_suspends_once_and_has_a_deadline")
            .split_once("::")
            .unwrap()
            .1;
        if std::env::args().any(|arg| arg == test)
            && let Ok(mode) = std::env::var(CHILD)
        {
            extern "system" fn suspend(_: u8, _: *mut c_void) {
                eprintln!("entered suspend");
                if std::env::var(CHILD).as_deref() == Ok("stall") {
                    std::thread::sleep(SUSPEND_DEADLINE * 10);
                }
                eprintln!("returned from suspend");
            }
            assert!(matches!(mode.as_str(), "quick" | "stall"));
            let mut id = 0;
            assert_eq!(RegisterAppStateChangeNotification(Some(suspend), std::ptr::null_mut(), &mut id), 0);
            window_gone();
            window_gone();
            std::thread::sleep(SUSPEND_DEADLINE * 4);
            panic!("shutdown missed the deadline");
        }

        for mode in ["quick", "stall"] {
            let start = Instant::now();
            let mut child = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", test, "--nocapture"])
                .env(CHILD, mode)
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            while child.try_wait().unwrap().is_none() {
                if start.elapsed() > SUSPEND_DEADLINE * 6 {
                    let _ = child.kill();
                    let _ = child.wait();
                    panic!("window loss hung in {mode}");
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            let result = child.wait_with_output().unwrap();
            assert!(result.status.success(), "{mode}: {result:?}");
            if mode == "stall" {
                assert!(start.elapsed() >= SUSPEND_DEADLINE, "shutdown cut short the suspend period");
            }
            let log = String::from_utf8_lossy(&result.stderr);
            assert_eq!(log.matches("entered suspend").count(), 1, "{mode}: {log}");
            assert_eq!(log.contains("returned from suspend"), mode == "quick", "{mode}: {log}");
        }
    }

    #[test]
    fn suppresses_keymenu_screensave_and_monitor_power_off() {
        // SC_KEYMENU and SC_SCREENSAVE are always suppressed, including when
        // Windows sets internal flags in the low 4 bits of wparam.
        assert!(suppresses_syscommand(wm::WM_SYSCOMMAND, wm::SC_KEYMENU as usize, 0));
        assert!(suppresses_syscommand(wm::WM_SYSCOMMAND, wm::SC_KEYMENU as usize | 3, 0));
        assert!(suppresses_syscommand(wm::WM_SYSCOMMAND, SC_SCREENSAVE as usize, 0));
        assert!(suppresses_syscommand(wm::WM_SYSCOMMAND, SC_SCREENSAVE as usize | 2, 0));

        // SC_MONITORPOWER: suppress low-power (1) and power-off (2), allow wake (-1).
        assert!(suppresses_syscommand(wm::WM_SYSCOMMAND, wm::SC_MONITORPOWER as usize, 1));
        assert!(suppresses_syscommand(wm::WM_SYSCOMMAND, wm::SC_MONITORPOWER as usize, 2));
        assert!(suppresses_syscommand(wm::WM_SYSCOMMAND, wm::SC_MONITORPOWER as usize | 1, 2));
        assert!(!suppresses_syscommand(wm::WM_SYSCOMMAND, wm::SC_MONITORPOWER as usize, -1));

        // Normal window commands and unrelated messages pass through untouched.
        assert!(!suppresses_syscommand(wm::WM_SYSCOMMAND, wm::SC_MINIMIZE as usize, 0));
        assert!(!suppresses_syscommand(wm::WM_SYSCOMMAND, wm::SC_MAXIMIZE as usize, 0));
        assert!(!suppresses_syscommand(wm::WM_SYSCOMMAND, wm::SC_RESTORE as usize, 0));
        assert!(!suppresses_syscommand(wm::WM_SYSCOMMAND, wm::SC_CLOSE as usize, 0));
        assert!(!suppresses_syscommand(wm::WM_CLOSE, SC_SCREENSAVE as usize, 0));
    }
}
