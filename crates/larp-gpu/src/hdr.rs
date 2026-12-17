//! HDR10 presentation (`LARP_HDR=1` or `hdr = on` in `settings.ini`): queries
//! the host display's HDR luminance via `IDXGIOutput6::GetDesc1` for
//! `XDisplayTryEnableHdrMode` and configures the swap chain color space
//! (`DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020`).
//!
//! Ported from Darner / bandaid (`hdr.rs`, GPL-3.0-or-later).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};

use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020, DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
    DXGI_FORMAT, DXGI_FORMAT_R10G10B10A2_UNORM,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_HDR_METADATA_HDR10, DXGI_HDR_METADATA_TYPE_HDR10, DXGI_OUTPUT_DESC1,
    IDXGIFactory1, IDXGIOutput6, IDXGISwapChain3, IDXGISwapChain4,
};
use windows::core::Interface;

static HDR_ACTIVE: AtomicBool = AtomicBool::new(false);
/// Setting override from `settings.ini` (`0` = unset, `1` = off, `2` = on).
static HDR_ASKED: AtomicU8 = AtomicU8::new(0);

/// Sets the HDR10 preference from `settings.ini` (before the first HDR query).
pub fn ask_hdr(on: bool) {
    HDR_ASKED.store(if on { 2 } else { 1 }, Ordering::Release);
}

/// Whether HDR10 output was opted in via `LARP_HDR=1` or `settings.ini` (`hdr = on`).
pub fn hdr_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        if let Ok(v) = std::env::var("LARP_HDR") {
            return asked_on(&v);
        }
        if let Ok(v) = std::env::var("DARNER_HDR") {
            return asked_on(&v);
        }
        HDR_ASKED.load(Ordering::Acquire) == 2
    })
}

fn asked_on(value: &str) -> bool {
    matches!(value.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes")
}

/// Whether the swap chain is currently presenting in HDR10 (PQ / BT.2020).
pub fn hdr_active() -> bool {
    HDR_ACTIVE.load(Ordering::Relaxed)
}

/// Status string for the in-game F10 settings menu.
pub fn status() -> String {
    if hdr_active() {
        format!("Active: HDR10 (paper white {:.0} nits).", paper_white())
    } else if hdr_enabled() {
        "Requested, but Windows HDR is off on this display (running SDR).".into()
    } else {
        String::new()
    }
}

/// SDR UI paper white brightness in nits on an HDR10 output, 80..=500:
/// `LARP_HDR_PAPER_WHITE`, else the `hdr_paper_white` setting, else
/// `DARNER_HDR_PAPER_WHITE`, else 150. Read at every use, so a change from
/// the F10 menu shows from the next frame.
pub fn paper_white() -> f32 {
    let (larp, darner) = paper_white_env();
    let asked = match PAPER_WHITE_ASKED.load(Ordering::Relaxed) {
        0 => None,
        bits => Some(f32::from_bits(bits)),
    };
    larp.or(asked).or(darner).unwrap_or(150.0)
}

fn paper_white_env() -> (Option<f32>, Option<f32>) {
    static ENV: OnceLock<(Option<f32>, Option<f32>)> = OnceLock::new();
    *ENV.get_or_init(|| {
        let var = |name| std::env::var(name).ok().as_deref().and_then(parse_paper_white);
        (var("LARP_HDR_PAPER_WHITE"), var("DARNER_HDR_PAPER_WHITE"))
    })
}

/// Preserve the model's pre-slider exposure for the whole run. A live HUD
/// adjustment must not change the neural renderer's input or its history.
pub(crate) fn scene_paper_white() -> f32 {
    let (larp, darner) = paper_white_env();
    larp.or(darner).unwrap_or(150.0)
}

/// The paper white asked for by `settings.ini` or the F10 menu, as `f32`
/// bits (`0`: none).
static PAPER_WHITE_ASKED: AtomicU32 = AtomicU32::new(0);

/// Sets the paper white from `settings.ini` or the F10 menu (`None`: the
/// default). `LARP_HDR_PAPER_WHITE` wins over it.
pub fn ask_paper_white(nits: Option<f32>) {
    let bits = nits.and_then(held_paper_white).map_or(0, f32::to_bits);
    PAPER_WHITE_ASKED.store(bits, Ordering::Relaxed);
}

/// A paper white given as text: a finite number of nits, held to 80..=500.
pub fn parse_paper_white(text: &str) -> Option<f32> {
    text.trim().parse::<f32>().ok().and_then(held_paper_white)
}

fn held_paper_white(nits: f32) -> Option<f32> {
    nits.is_finite().then(|| nits.clamp(80.0, 500.0))
}

/// SMPTE ST 2084 constants.
const PQ_M1: f64 = 2610.0 / 16384.0;
const PQ_M2: f64 = 2523.0 / 4096.0 * 128.0;
const PQ_C1: f64 = 3424.0 / 4096.0;
const PQ_C2: f64 = 2413.0 / 4096.0 * 32.0;
const PQ_C3: f64 = 2392.0 / 4096.0 * 32.0;

/// Linear BT.709 to linear BT.2020 (rows applied to a column r, g, b).
const P709_TO_P2020: [[f64; 3]; 3] = [
    [0.6274039, 0.3292830, 0.0433131],
    [0.0690973, 0.9195404, 0.0113623],
    [0.0163914, 0.0880133, 0.8955953],
];

/// SMPTE ST 2084 inverse EOTF: nits (0 to 10000) to the 0 to 1 PQ signal.
pub(crate) fn pq_encode(nits: f64) -> f64 {
    let y = if nits.is_finite() { nits.clamp(0.0, 10000.0) / 10000.0 } else { 0.0 };
    let p = y.powf(PQ_M1);
    ((PQ_C1 + PQ_C2 * p) / (1.0 + PQ_C3 * p)).powf(PQ_M2)
}

/// An SDR colour (8-bit, gamma 2.2, BT.709) as an R10G10B10A2 word on an
/// HDR10 output: BT.2020 in PQ, its white at `white` nits.
pub(crate) fn pq_word([r, g, b]: [u8; 3], white: f32) -> u32 {
    let lin = [r, g, b].map(|c| (f64::from(c) / 255.0).powf(2.2));
    let code = |row: &[f64; 3]| {
        let l = row[0] * lin[0] + row[1] * lin[1] + row[2] * lin[2];
        (pq_encode(l * f64::from(white)) * 1023.0).round() as u32
    };
    let [cr, cg, cb] = P709_TO_P2020.each_ref().map(code);
    cr | cg << 10 | cb << 20 | 3 << 30
}

/// The display to go by: the first output (of any card) in HDR, else the first.
fn output_desc() -> Option<DXGI_OUTPUT_DESC1> {
    let mut all = Vec::new();
    // SAFETY: DXGI calls on interfaces we own.
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        for a in 0.. {
            let Ok(adapter) = factory.EnumAdapters1(a) else { break };
            for o in 0.. {
                let Ok(output) = adapter.EnumOutputs(o) else { break };
                all.extend(output.cast::<IDXGIOutput6>().ok().and_then(|o6| o6.GetDesc1().ok()));
            }
        }
    }
    let picked = pick_output(&all, |d| d.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020)?;
    Some(all[picked])
}

fn pick_output<T>(all: &[T], hdr: impl Fn(&T) -> bool) -> Option<usize> {
    all.iter().position(hdr).or((!all.is_empty()).then_some(0))
}

fn metadata([min, max, max_full]: [f32; 3]) -> DXGI_HDR_METADATA_HDR10 {
    let xy = |x: f64, y: f64| [(x * 50000.0).round() as u16, (y * 50000.0).round() as u16];
    let nits = |n: f32| n.clamp(0.0, 10000.0).round() as u16;
    DXGI_HDR_METADATA_HDR10 {
        RedPrimary: xy(0.708, 0.292),
        GreenPrimary: xy(0.170, 0.797),
        BluePrimary: xy(0.131, 0.046),
        WhitePoint: xy(0.3127, 0.3290),
        MaxMasteringLuminance: max.clamp(0.0, 10000.0).round() as u32,
        MinMasteringLuminance: (min.clamp(0.0, 1.0) * 10000.0).round() as u32,
        MaxContentLightLevel: nits(max),
        MaxFrameAverageLightLevel: nits(max_full),
    }
}

/// Host display HDR luminance `[min, max, max_full_frame]` in nits when
/// HDR10 is opted in and the Windows display is in HDR mode.
pub fn display_info() -> Option<[f32; 3]> {
    static INFO: OnceLock<Option<[f32; 3]>> = OnceLock::new();
    *INFO.get_or_init(|| {
        if !hdr_enabled() {
            return None;
        }
        let Some(d) = output_desc() else {
            tracing::warn!("HDR: could not query DXGI output; falling back to SDR");
            return None;
        };
        tracing::info!(
            color_space = d.ColorSpace.0,
            min_nits = d.MinLuminance,
            max_nits = d.MaxLuminance,
            max_full_nits = d.MaxFullFrameLuminance,
            "HDR display output queried via DXGI"
        );
        if d.ColorSpace != DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020 {
            tracing::warn!(
                color_space = d.ColorSpace.0,
                "HDR: Windows display is not in HDR mode; falling back to SDR"
            );
            return None;
        }
        let override_max = std::env::var("LARP_HDR_MAX_NITS")
            .or_else(|_| std::env::var("DARNER_HDR_MAX_NITS"))
            .ok()
            .and_then(|v| v.trim().parse::<f32>().ok())
            .map(|n| n.clamp(200.0, 10_000.0));
        let min = if d.MinLuminance > 0.0 && d.MinLuminance.is_finite() {
            d.MinLuminance
        } else {
            0.001
        };
        let mut max = if d.MaxLuminance > 100.0 && d.MaxLuminance.is_finite() {
            d.MaxLuminance
        } else {
            1000.0
        };
        let mut max_full = if d.MaxFullFrameLuminance > 100.0 && d.MaxFullFrameLuminance.is_finite() {
            d.MaxFullFrameLuminance
        } else {
            max
        };
        if let Some(m) = override_max {
            max = m;
            max_full = max_full.min(m);
        }
        Some([min, max, max_full])
    })
}

/// Configures the swap chain color space for HDR10 when HDR10 is active
/// and the back buffer is 10-bit (`DXGI_FORMAT_R10G10B10A2_UNORM`).
pub(crate) fn apply_swap_chain(swap_chain: &IDXGISwapChain3, format: DXGI_FORMAT) {
    let want_hdr = display_info().is_some() && format == DXGI_FORMAT_R10G10B10A2_UNORM;
    let cs = if want_hdr {
        DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020
    } else {
        DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709
    };
    let ok = unsafe { swap_chain.SetColorSpace1(cs) }.is_ok();
    HDR_ACTIVE.store(want_hdr && ok, Ordering::Relaxed);
    if want_hdr {
        if ok {
            // Some monitors lock to 100% backlight when a window presents HDR10 static metadata;
            // opt in with LARP_HDR_METADATA=1.
            let send_metadata = std::env::var("LARP_HDR_METADATA").is_ok_and(|v| v == "1");
            if let (true, Some(info), Ok(sc4)) = (send_metadata, display_info(), swap_chain.cast::<IDXGISwapChain4>()) {
                let m = metadata(info);
                // SAFETY: our live swap chain; the struct's own bytes (plain integers).
                let set = unsafe {
                    let bytes = std::slice::from_raw_parts(
                        std::ptr::from_ref(&m).cast::<u8>(),
                        std::mem::size_of_val(&m),
                    );
                    sc4.SetHDRMetaData(DXGI_HDR_METADATA_TYPE_HDR10, Some(bytes))
                };
                if let Err(e) = set {
                    tracing::debug!(error = %e, "swap chain: HDR10 metadata not set");
                }
            }
            tracing::info!(
                paper_white = paper_white(),
                "swap chain: HDR10 (DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020) active"
            );
        } else {
            tracing::warn!("swap chain: SetColorSpace1(HDR10) failed; presenting SDR");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pq_ends_and_order() {
        assert!(pq_encode(0.0) < 1e-5);
        assert!((pq_encode(10000.0) - 1.0).abs() < 1e-9);
        let mut last = -1.0;
        for n in [0.0, 0.1, 1.0, 80.0, 203.0, 1000.0, 4000.0, 10000.0] {
            let v = pq_encode(n);
            assert!(v > last);
            last = v;
        }
        assert_eq!(pq_encode(f64::NAN), pq_encode(0.0));
        assert_eq!(pq_encode(20000.0), pq_encode(10000.0));
    }

    #[test]
    fn pq_matches_st_2084() {
        for (nits, code) in [(80.0, 497), (100.0, 520), (203.0, 594), (400.0, 668), (1000.0, 769), (10000.0, 1023)] {
            assert_eq!((pq_encode(nits) * 1023.0).round() as u32, code, "{nits} nits");
        }
    }

    #[test]
    fn panel_white_is_paper_white_and_black_is_black() {
        let white = pq_word([255, 255, 255], 203.0);
        assert_eq!(white >> 30, 3);
        for channel in [white & 1023, (white >> 10) & 1023, (white >> 20) & 1023] {
            assert_eq!(channel, 594);
        }
        assert_eq!(pq_word([0, 0, 0], 203.0), 3 << 30);
    }

    #[test]
    fn an_hdr_display_is_picked_before_the_first() {
        assert_eq!(pick_output(&[false, true, true], |&h| h), Some(1));
        assert_eq!(pick_output(&[false, false], |&h| h), Some(0));
        assert_eq!(pick_output::<bool>(&[], |&h| h), None);
    }

    #[test]
    fn hdr_is_asked_for_by_1_or_on() {
        for v in ["1", "1 ", " 1", "on", "ON", "true"] {
            assert!(asked_on(v), "{v:?} asks for HDR");
        }
        for v in ["", "0", " 0 ", "off", "false"] {
            assert!(!asked_on(v), "{v:?} does not");
        }
    }

    #[test]
    fn paper_white_follows_the_setting_and_is_held_in_range() {
        for (text, nits) in [("203", Some(203.0)), (" 40 ", Some(80.0)), ("1000", Some(500.0))] {
            assert_eq!(parse_paper_white(text), nits, "{text:?}");
        }
        for text in ["", "bright", "NaN", "inf"] {
            assert_eq!(parse_paper_white(text), None, "{text:?}");
        }
        if std::env::var_os("LARP_HDR_PAPER_WHITE").is_some() || std::env::var_os("DARNER_HDR_PAPER_WHITE").is_some() {
            return;
        }
        for (asked, nits) in [(Some(203.0), 203.0), (Some(1e9), 500.0), (Some(f32::NAN), 150.0), (None, 150.0)] {
            ask_paper_white(asked);
            assert_eq!(paper_white(), nits, "{asked:?}");
            assert_eq!(scene_paper_white(), 150.0);
        }
    }
}
