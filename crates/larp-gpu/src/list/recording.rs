//! The priority of the title's threads that record its lists
//! (`LARP_RECORD_PRIORITY`).
//!
//! The title runs its job threads at `THREAD_PRIORITY_HIGHEST` and the
//! threads that record its lists at `THREAD_PRIORITY_NORMAL`. On the console
//! each has a core of its own. On a PC with fewer cores than the title keeps
//! busy, the job threads (capped at `ABOVE_NORMAL` on 12 or fewer logical
//! processors, `larp_hle` placement), the list translators and the storage
//! workers all run above the recording threads, so the long recording tasks
//! at the end of a frame wait behind them and the frame is submitted late.
//!
//! By default a thread that resets one of the title's lists is raised to
//! the job threads' level: `HIGHEST`, or the title's priority cap where
//! there is one ([`title_priority_cap`]). A thread already there or above is
//! left alone, and nothing is ever lowered below where it was. `off` keeps
//! the title's own priorities. `ab` switches at every frame-rate line of the
//! log, which then says how the frames above it ran, for an A/B in one run
//! (a thread follows at its next list reset, so the windows are not quite
//! clean at their edges).
//!
//! The same idea as larpcity/larp#6004, measured there on a Ryzen 7 3700X:
//! -3.6 ms a frame on 8 cores and -6.1 ms limited to 6. On a Ryzen 5 5600X
//! (6C/12T, cap `ABOVE_NORMAL`), 28 raised against 28 plain five-second
//! windows of city driving, fitted on draws: -3.7 ms a frame (se 1.5) and
//! 4.2 fewer frames of 65 ms or more a window (se 1.1; 9.3 plain).

use std::cell::Cell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

const NORMAL: i32 = 0;
const HIGHEST: i32 = 2;
/// No cap on the title's priorities (more than 12 logical processors, or
/// `LARP_TITLE_PRIORITY_MAX=off`).
const UNCAPPED: i32 = i32::MAX;

/// Where `larp_hle` placement says how it caps the title's priorities.
static CAP: OnceLock<fn() -> Option<i32>> = OnceLock::new();

/// `ab`: whether the recording threads run raised until the next
/// frame-rate line.
static PHASE: AtomicBool = AtomicBool::new(true);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Off,
    On,
    Ab,
}

fn parse(value: Option<&str>) -> Mode {
    match value.map(str::trim) {
        Some(v) if v.eq_ignore_ascii_case("ab") => Mode::Ab,
        Some(v)
            if ["0", "off", "normal", "false"]
                .iter()
                .any(|w| v.eq_ignore_ascii_case(w)) =>
        {
            Mode::Off
        }
        _ => Mode::On,
    }
}

fn mode() -> Mode {
    static MODE: OnceLock<Mode> = OnceLock::new();
    *MODE.get_or_init(|| {
        let mode = parse(std::env::var("LARP_RECORD_PRIORITY").ok().as_deref());
        if mode != Mode::Off {
            tracing::info!(
                mode = ?mode,
                level = target(cap()),
                "recording threads: the title's threads that record lists run at its job threads' level (LARP_RECORD_PRIORITY=off keeps the title's)"
            );
        }
        mode
    })
}

/// How `larp_hle` placement caps the title's priorities (`None`: uncapped).
pub fn title_priority_cap(cap: fn() -> Option<i32>) {
    let _ = CAP.set(cap);
}

/// The title's priority cap; `ABOVE_NORMAL`, the cap on the CPUs this is
/// for, if placement never said.
fn cap() -> i32 {
    CAP.get().map_or(Some(1), |cap| cap()).unwrap_or(UNCAPPED)
}

/// The level a recording thread is raised to under the cap `cap`.
fn target(cap: i32) -> i32 {
    HIGHEST.min(cap).max(NORMAL)
}

fn wanted(mode: Mode, phase: bool) -> bool {
    match mode {
        Mode::Off => false,
        Mode::On => true,
        Mode::Ab => phase,
    }
}

/// At each reset of one of the title's lists, on the title's thread.
pub(crate) fn on_reset() {
    let mode = mode();
    if mode == Mode::Off {
        return;
    }
    let want = wanted(mode, PHASE.load(Relaxed));
    thread_local! {
        /// The priority the thread had when it was last raised here, while
        /// it is raised; `None` otherwise.
        static RAISED_FROM: Cell<Option<i32>> = const { Cell::new(None) };
        /// Whether the thread was named in the log yet (once: `ab` raises
        /// it again at every other frame-rate line).
        static NAMED: Cell<bool> = const { Cell::new(false) };
    }
    use windows::Win32::System::Threading::{
        GetCurrentThread, GetCurrentThreadId, GetThreadPriority, SetThreadPriority, THREAD_PRIORITY,
    };
    let level = target(cap());
    // Read at every reset: the title may set the thread's priority again
    // between two of them (placement passes it on, capped).
    // SAFETY: plain calls on this thread's pseudo-handle.
    let now = unsafe { GetThreadPriority(GetCurrentThread()) };
    RAISED_FROM.with(|from| match step(want, now, level, from.get()) {
        Step::Stay => {}
        Step::Forget => from.set(None),
        Step::Raise => {
            // SAFETY: as above.
            let raised =
                unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY(level)) }.is_ok();
            if raised {
                from.set(Some(now));
            }
            if !NAMED.with(|n| n.replace(true)) {
                tracing::info!(
                    // SAFETY: a plain query.
                    thread = unsafe { GetCurrentThreadId() },
                    priority = now,
                    level,
                    "recording threads: a thread that records the title's lists {}",
                    if raised { "raised" } else { "left as it is" },
                );
            }
        }
        Step::Restore(was) => {
            // SAFETY: as above.
            if unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY(was)) }.is_ok() {
                from.set(None);
            }
        }
    });
}

/// What a reset does to its thread's priority.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Stay,
    /// Raise it to the level.
    Raise,
    /// Put back the priority it had before it was raised.
    Restore(i32),
    /// Its priority is no longer the one set here: forget it was raised.
    Forget,
}

/// [`on_reset`]'s choice for a thread at `now` (`THREAD_PRIORITY_ERROR_RETURN`,
/// `i32::MAX`, when unreadable), raised from `raised_from` if it was raised
/// here and is still at `level`.
fn step(want: bool, now: i32, level: i32, raised_from: Option<i32>) -> Step {
    const UNREADABLE: i32 = i32::MAX;
    if now == UNREADABLE {
        return Step::Stay;
    }
    match raised_from {
        // The title set it again since: what it set is the title's now.
        Some(_) if now != level => {
            if want && now < level {
                Step::Raise
            } else {
                Step::Forget
            }
        }
        Some(was) if !want => Step::Restore(was),
        Some(_) => Step::Stay,
        None if want && now < level => Step::Raise,
        None => Step::Stay,
    }
}

/// At each frame-rate line of the log: with `ab`, says how the recording
/// threads ran over its frames and switches for the next ones (each thread
/// follows at its next list reset).
pub(crate) fn line() {
    if mode() != Mode::Ab {
        return;
    }
    let was = PHASE.fetch_xor(true, Relaxed);
    tracing::info!(
        "recording threads (LARP_RECORD_PRIORITY=ab): {} over the frames of the line above",
        if was {
            "raised"
        } else {
            "as the title made them"
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_unless_switched_off() {
        assert_eq!(parse(None), Mode::On);
        for off in ["0", "off", "OFF", " normal ", "false"] {
            assert_eq!(parse(Some(off)), Mode::Off, "{off}");
        }
        for on in ["", "1", "on", "ON", "2"] {
            assert_eq!(parse(Some(on)), Mode::On, "{on}");
        }
        assert_eq!(parse(Some("AB")), Mode::Ab);
    }

    #[test]
    fn ab_follows_the_frame_rate_lines_and_off_never_raises() {
        for phase in [false, true] {
            assert!(!wanted(Mode::Off, phase));
            assert!(wanted(Mode::On, phase));
            assert_eq!(wanted(Mode::Ab, phase), phase);
        }
    }

    #[test]
    fn a_reset_follows_what_the_title_set_since() {
        const ERROR: i32 = i32::MAX;
        // A thread under the level is raised, one at it or above left alone.
        assert_eq!(step(true, 0, 1, None), Step::Raise);
        assert_eq!(step(true, 1, 1, None), Step::Stay);
        assert_eq!(step(true, 2, 1, None), Step::Stay);
        assert_eq!(step(true, ERROR, 1, None), Step::Stay);
        // Raised here and still there: kept, or put back when not wanted.
        assert_eq!(step(true, 1, 1, Some(0)), Step::Stay);
        assert_eq!(step(false, 1, 1, Some(0)), Step::Restore(0));
        // The title set it again since: under the level it is raised again;
        // anything else is the title's, never put back to a stale value.
        assert_eq!(step(true, 0, 1, Some(0)), Step::Raise);
        assert_eq!(step(true, -1, 1, Some(0)), Step::Raise);
        assert_eq!(step(false, 0, 1, Some(0)), Step::Forget);
        assert_eq!(step(false, 2, 1, Some(0)), Step::Forget);
        assert_eq!(step(true, 2, 1, Some(0)), Step::Forget);
        // Not wanted and never raised: nothing.
        assert_eq!(step(false, 0, 1, None), Step::Stay);
    }

    #[test]
    fn the_level_is_the_job_threads_under_the_title_s_cap() {
        assert_eq!(target(UNCAPPED), HIGHEST);
        assert_eq!(target(1), 1);
        assert_eq!(target(2), HIGHEST);
        // A cap under normal never lowers a recording thread.
        assert_eq!(target(-2), NORMAL);
    }
}
