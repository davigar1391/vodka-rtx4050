//! Physical-core detection, so thread pools sized from the logical
//! processor count do not treat an SMT-off (8 cores / 8 threads) CPU like a
//! 4-core SMT chip. `LARP_SMT_OFF_TUNING=0` keeps VODKA's sizes.

use std::sync::OnceLock;

/// `(physical cores, logical processors)` of the host.
pub fn cores() -> (usize, usize) {
    static CORES: OnceLock<(usize, usize)> = OnceLock::new();
    *CORES.get_or_init(|| {
        let logical = std::thread::available_parallelism().map_or(4, |n| n.get());
        let physical = physical_cores().filter(|&p| p >= 1 && p <= logical).unwrap_or(logical);
        (physical, logical)
    })
}

/// Physical cores when SMT / Hyper-Threading is off on a CPU with at least
/// six cores (every core runs one logical processor); `None` otherwise.
pub fn smt_off_cores() -> Option<usize> {
    static OFF: OnceLock<Option<usize>> = OnceLock::new();
    *OFF.get_or_init(|| {
        let off = std::env::var("LARP_SMT_OFF_TUNING")
            .is_ok_and(|v| matches!(v.trim(), "0" | "off" | "OFF"));
        let (physical, logical) = cores();
        let result = (!off && physical == logical && physical >= 6).then_some(physical);
        tracing::info!(physical, logical, smt_off_tuning = result.is_some(), "cpu cores");
        result
    })
}

fn physical_cores() -> Option<usize> {
    use windows_sys::Win32::System::SystemInformation::{
        GetLogicalProcessorInformationEx, RelationProcessorCore, SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
    };
    let mut len = 0u32;
    // SAFETY: size query with a null buffer.
    unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, std::ptr::null_mut(), &mut len) };
    if len == 0 {
        return None;
    }
    let mut buf = vec![0u64; (len as usize).div_ceil(8)];
    // SAFETY: `buf` holds at least `len` bytes, 8-byte aligned.
    let ok = unsafe {
        GetLogicalProcessorInformationEx(
            RelationProcessorCore,
            buf.as_mut_ptr().cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>(),
            &mut len,
        )
    };
    if ok == 0 {
        return None;
    }
    // SAFETY: the call filled `len` bytes of `buf`, which outlives `bytes`.
    let bytes = unsafe { std::slice::from_raw_parts(buf.as_ptr().cast::<u8>(), len as usize) };
    let (mut at, mut count) = (0usize, 0usize);
    while at + 8 <= bytes.len() {
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().ok()?) as usize;
        if size < 8 {
            return None;
        }
        count += 1;
        at += size;
    }
    (count > 0).then_some(count)
}

/// Translator threads for `logical` processors with SMT off on `physical`
/// cores: all but two cores, which stay free for the title's own threads.
pub fn smt_off_translators(physical: usize) -> usize {
    physical.saturating_sub(2).clamp(2, 8)
}

/// In-world shader worker cap with SMT off: sized as VODKA would size it for
/// the same core count with SMT on.
pub fn smt_off_in_world_cap(physical: usize) -> usize {
    (physical * 2 / 6).clamp(1, 3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eight_core_smt_off_sizes() {
        assert_eq!(smt_off_translators(8), 6);
        assert_eq!(smt_off_in_world_cap(8), 2);
        assert_eq!(smt_off_translators(6), 4);
        assert_eq!(smt_off_in_world_cap(6), 2);
        assert_eq!(smt_off_translators(16), 8);
    }
}
