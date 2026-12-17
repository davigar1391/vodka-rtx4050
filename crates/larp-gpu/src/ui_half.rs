//! Half-size host copies of the title's 4K interface targets, on a card
//! short of memory whose output is no larger than 1080p.
//!
//! Whatever the output, the title draws its interface (start screen,
//! menus, HUD) into two 3840x2160 RGBA8 targets (render target and
//! unordered access) and hands one to the display with each present
//! (`crate::planes`), which stretches it over the window. On a 1080p
//! output every second row and column of it is thrown away there: the
//! host copies hold 33 MB each for what shows as 8.
//!
//! Here, where the card shares the alias pool to save memory and its
//! budget is under 10 GiB (`small_card`; `LARP_UI_HALF=0` turns it off)
//! and every attached display fits in 1920x1080 (`output_fits`), those
//! two copies are made at 1920x1080 ([`wanted`]), and every draw into one
//! of them has its viewports and scissors, in the 4K target's
//! coordinates, halved for the draw ([`viewport`], [`scissor`]).
//!
//! Limits: only draws are scaled. Clears with rectangles, copies, resolves
//! and compute writes into a halved copy at 4K coordinates are not, nor
//! a pixel shader's `SV_Position` against a constant holding the 4K size;
//! the pause menu, HUD and start screen looked as at full size where it
//! was played (RTX 3060 Laptop 6 GB, 1080p). The planes sample the
//! interface by
//! normalised coordinates, so it reaches the window as before: a pause
//! menu so drawn matched the full-size one in layout, and its text
//! differed only in being drawn at the output's size instead of shrunk
//! to it. The title asking for its own interface size in its settings
//! (legacy UI size = output) does not do this: it lays the interface out
//! in the target's pixels, and the menu came out twice as large.
//!
//! Not halved: a display taller than 1080 lines ([`output_fits`]), where
//! the window may show more of the interface's rows than the half copy
//! has. An ultrawide interface (`larp-ultrawide`) is not 3840x2160 and is
//! left as it is.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D12::D3D12_VIEWPORT;

/// The title's interface target, and the size of its half copy.
pub(crate) const FULL: (u64, u32) = (3840, 2160);
pub(crate) const HALF: (u64, u32) = (1920, 1080);
/// RGBA8 UNORM, render target and unordered access.
const FORMAT: u32 = 28;
const TARGET_UNORDERED: u32 = 5;
/// R32G8X24 typeless, depth target only.
const DEPTH_FORMAT: u32 = 19;
const DEPTH: u32 = 2;

/// Whether any copy was halved: draws look no further while none is.
static ANY: AtomicBool = AtomicBool::new(false);
/// The live halved host copies (`ID3D12Resource` pointers); a copy let go
/// leaves it ([`released`]) before its address can be taken again.
static HALVED: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// Whether a host copy of `width` x `height` in `format` with `flags`
/// and `mips` levels, of a title texture not at an address of its own
/// (`at` 0), is made half size, on a card that `shares` its alias pool
/// with an output that `fits` 1080p, `layout` the experimental HUD
/// layout or native ultrawide output.
#[allow(clippy::too_many_arguments)]
pub(crate) fn wanted(
    width: u64,
    height: u32,
    format: u32,
    flags: u32,
    mips: u16,
    at: usize,
    shares: bool,
    fits: bool,
    layout: bool,
) -> bool {
    at == 0
        && (width, height) == FULL
        && format == FORMAT
        && flags & 7 == TARGET_UNORDERED
        && mips == 1
        && shares
        && fits
        && !layout
}

/// As [`wanted`], asking the card, the output and the HUD layout.
pub(crate) fn wanted_now(
    width: u64,
    height: u32,
    format: u32,
    flags: u32,
    mips: u16,
    at: usize,
) -> bool {
    // The cheap tests first: most textures leave at the size.
    (width, height) == FULL
        && wanted(
            width,
            height,
            format,
            flags,
            mips,
            at,
            small_card(),
            output_fits(),
            false,
        )
}

/// Whether the card is short of memory: it shares its alias pool and its
/// budget is under 10 GiB (`LARP_ALIAS_SHARE=1` alone on a large card
/// does not count), and `LARP_UI_HALF` is not `0`/`off`/`false`.
fn small_card() -> bool {
    static OFF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let off = *OFF.get_or_init(|| {
        std::env::var("LARP_UI_HALF").is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false"))
    });
    !off
        && crate::cardmem::share_pool()
        && crate::cardmem::figures().is_some_and(|f| f.budget != 0 && f.budget < 10 << 30)
}

/// Whether a host copy of `width` x `height` in `format` with `flags`
/// and `mips` levels is a 4K depth and stencil target (32-bit depth,
/// 8-bit stencil; depth only) made half size with the interface targets,
/// under the same conditions ([`wanted`]). The caller asks only for one
/// outside the alias pool: the interface draws with the pool's, and the
/// other one was never bound in the runs measured (cutscenes, menus).
#[allow(clippy::too_many_arguments)]
pub(crate) fn depth_wanted(
    width: u64,
    height: u32,
    format: u32,
    flags: u32,
    mips: u16,
    shares: bool,
    fits: bool,
    layout: bool,
) -> bool {
    (width, height) == FULL
        && format == DEPTH_FORMAT
        && flags & 7 == DEPTH
        && mips == 1
        && shares
        && fits
        && !layout
}

/// As [`depth_wanted`], asking the card, the output and the HUD layout.
pub(crate) fn depth_wanted_now(
    width: u64,
    height: u32,
    format: u32,
    flags: u32,
    mips: u16,
) -> bool {
    (width, height) == FULL
        && depth_wanted(
            width,
            height,
            format,
            flags,
            mips,
            small_card(),
            output_fits(),
            false,
        )
}

/// Whether every display attached to the desktop shows no more than 1080
/// lines: the presented picture has the scene plane's size
/// (`Host::present`) and the window lies within a display, so the
/// interface reaches it at 1080 rows or fewer, which the half copy has,
/// whichever display the window is on or is moved to. Read once, before
/// the targets are made (they are not made again), from each display's
/// current mode (in pixels, whatever the scaling): a later mode change is
/// not seen.
pub(crate) fn output_fits() -> bool {
    static FITS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *FITS.get_or_init(|| all_fit(&display_lines()))
}

/// The rows of each display attached to the desktop, by its current mode;
/// empty where none could be read.
fn display_lines() -> Vec<u32> {
    use windows::Win32::Graphics::Gdi::{
        DEVMODEW, DISPLAY_DEVICE_ATTACHED_TO_DESKTOP, DISPLAY_DEVICEW, ENUM_CURRENT_SETTINGS, EnumDisplayDevicesW,
        EnumDisplaySettingsW,
    };
    use windows::core::PCWSTR;
    let mut lines = Vec::new();
    for index in 0..64 {
        let mut device = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        // SAFETY: a whole device structure with its size set.
        if !unsafe { EnumDisplayDevicesW(PCWSTR::null(), index, &mut device, 0) }.as_bool() {
            break;
        }
        if (device.StateFlags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP).0 == 0 {
            continue;
        }
        let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
        // SAFETY: the device's own null-terminated name, and a whole mode
        // structure with its size set.
        let ok = unsafe { EnumDisplaySettingsW(PCWSTR(device.DeviceName.as_ptr()), ENUM_CURRENT_SETTINGS, &mut mode) }
            .as_bool();
        // A display whose mode cannot be read counts as one that does not fit.
        lines.push(if ok { mode.dmPelsHeight } else { 0 });
    }
    lines
}

/// Whether displays of `lines` rows each all show the interface at no more
/// than the half copy's (none read: no).
fn all_fit(lines: &[u32]) -> bool {
    !lines.is_empty() && lines.iter().all(|&l| fits_lines(l))
}

/// Whether a display of `lines` rows shows the interface at no more than
/// the half copy's.
fn fits_lines(lines: u32) -> bool {
    lines != 0 && lines <= HALF.1
}

/// `texture` was made half size.
pub(crate) fn halved(texture: &windows::Win32::Graphics::Direct3D12::ID3D12Resource) {
    use windows::core::Interface;
    let mut halved = HALVED.lock().unwrap_or_else(|e| e.into_inner());
    let at = texture.as_raw() as usize;
    if !halved.contains(&at) {
        halved.push(at);
    }
    ANY.store(true, Ordering::Release);
    static SAID: std::sync::Once = std::sync::Once::new();
    SAID.call_once(|| {
        tracing::info!("interface targets: host copies made 1920x1080 for a card short of memory and a 1080p output (4K on the console)")
    });
}

/// Whether `texture`, a bound render target, is a halved copy.
pub(crate) fn is_halved(texture: &windows::Win32::Graphics::Direct3D12::ID3D12Resource) -> bool {
    use windows::core::Interface;
    ANY.load(Ordering::Acquire)
        && HALVED
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(&(texture.as_raw() as usize))
}

/// `texture`, a host copy being let go, is no longer a halved one.
pub(crate) fn released(texture: &windows::Win32::Graphics::Direct3D12::ID3D12Resource) {
    use windows::core::Interface;
    if !ANY.load(Ordering::Acquire) {
        return;
    }
    let at = texture.as_raw() as usize;
    let mut halved = HALVED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(index) = halved.iter().position(|&entry| entry == at) {
        halved.swap_remove(index);
        ANY.store(!halved.is_empty(), Ordering::Release);
    }
}

/// A viewport of the 4K target on the half copy.
pub(crate) fn viewport(v: &D3D12_VIEWPORT) -> D3D12_VIEWPORT {
    D3D12_VIEWPORT {
        TopLeftX: v.TopLeftX * 0.5,
        TopLeftY: v.TopLeftY * 0.5,
        Width: v.Width * 0.5,
        Height: v.Height * 0.5,
        ..*v
    }
}

/// A scissor of the 4K target on the half copy: every pixel it touched
/// is still touched (rounded out).
pub(crate) fn scissor(r: &RECT) -> RECT {
    RECT {
        left: r.left.div_euclid(2),
        top: r.top.div_euclid(2),
        right: (r.right + 1).div_euclid(2),
        bottom: (r.bottom + 1).div_euclid(2),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ui(at: usize, shares: bool, fits: bool, layout: bool) -> bool {
        wanted(3840, 2160, 28, 5, 1, at, shares, fits, layout)
    }

    #[test]
    fn only_the_interface_targets_on_a_small_card_with_a_1080p_output_are_halved() {
        assert!(ui(0, true, true, false));
        // A big card, a larger output, the HUD layout: kept at 4K.
        assert!(!ui(0, false, true, false));
        assert!(!ui(0, true, false, false));
        assert!(!ui(0, true, true, true));
        // An object at an address (the alias pool's, a video plane's).
        assert!(!ui(0x1518000000, true, true, false));
        // Other 4K textures: depth, sRGB targets, no unordered access, mips.
        assert!(!wanted(3840, 2160, 19, 2, 1, 0, true, true, false));
        assert!(!wanted(3840, 2160, 29, 1, 1, 0, true, true, false));
        assert!(!wanted(3840, 2160, 28, 1, 1, 0, true, true, false));
        assert!(!wanted(3840, 2160, 28, 5, 2, 0, true, true, false));
        assert!(!wanted(1920, 1080, 28, 5, 1, 0, true, true, false));
    }

    #[test]
    fn every_attached_display_must_fit() {
        assert!(all_fit(&[1080]));
        assert!(all_fit(&[1080, 768]));
        // A 1080p primary with a 1440p or 4K second display: kept at 4K.
        assert!(!all_fit(&[1080, 1440]));
        assert!(!all_fit(&[2160, 1080]));
        // An unreadable display, or none read.
        assert!(!all_fit(&[1080, 0]));
        assert!(!all_fit(&[]));
    }

    #[test]
    fn displays_of_up_to_1080_lines_fit_the_half_copy() {
        assert!(fits_lines(1080));
        assert!(fits_lines(768));
        assert!(!fits_lines(1440));
        assert!(!fits_lines(2160));
        assert!(!fits_lines(0));
    }

    #[test]
    fn the_interface_depth_target_is_halved_with_the_targets() {
        assert!(depth_wanted(3840, 2160, 19, 2, 1, true, true, false));
        assert!(!depth_wanted(3840, 2160, 19, 2, 1, false, true, false));
        assert!(!depth_wanted(3840, 2160, 19, 2, 1, true, false, false));
        assert!(!depth_wanted(3840, 2160, 19, 2, 1, true, true, true));
        // Unordered access, another format, another size.
        assert!(!depth_wanted(3840, 2160, 19, 6, 1, true, true, false));
        assert!(!depth_wanted(3840, 2160, 53, 2, 1, true, true, false));
        assert!(!depth_wanted(1920, 1080, 19, 2, 1, true, true, false));
    }

    #[test]
    fn the_4k_viewport_and_scissors_land_on_the_half_copy() {
        let full = D3D12_VIEWPORT {
            TopLeftX: 0.0,
            TopLeftY: 0.0,
            Width: 3840.0,
            Height: 2160.0,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        };
        let half = viewport(&full);
        assert_eq!(
            (
                half.TopLeftX,
                half.TopLeftY,
                half.Width,
                half.Height,
                half.MaxDepth
            ),
            (0.0, 0.0, 1920.0, 1080.0, 1.0)
        );
        // Subviews of the same 4K target scale alike wherever they lie:
        // the target's coordinate space, not the viewport's extent, decides.
        for x in [0.0, 2880.0] {
            let sub = viewport(&D3D12_VIEWPORT { TopLeftX: x, Width: 960.0, Height: 540.0, ..full });
            assert_eq!((sub.TopLeftX, sub.Width, sub.Height), (x * 0.5, 480.0, 270.0));
            let r = scissor(&RECT { left: x as i32, top: 0, right: x as i32 + 960, bottom: 540 });
            assert_eq!((r.left, r.right - r.left, r.bottom), (x as i32 / 2, 480, 270));
        }
        // A HUD element's scissor, rounded out.
        let r = scissor(&RECT {
            left: 101,
            top: 7,
            right: 3001,
            bottom: 2160,
        });
        assert_eq!((r.left, r.top, r.right, r.bottom), (50, 3, 1501, 1080));
    }
}
