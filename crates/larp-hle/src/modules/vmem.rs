//! The title's `VirtualFree` (`api-ms-win-core-memory-l1-1-0.dll`, and
//! `kernel32` / `kernelbase` for title DLLs): the host's, unless the range it
//! would take holds pages of the layer's own heap (`larp_gpu::hostheap`).
//!
//! The title's memory and the layer's heap share one address space. A
//! release of an address the title no longer owns (released before, its
//! range since reused by the layer's allocator) would free live objects of
//! ours and fault far from here, later (#crash of v0.7.0 at
//! `shadow::lookup`, `MEM_FREE` under a live `Arc`). Such a release is
//! refused with `ERROR_INVALID_ADDRESS`, as the system answers a release
//! of memory that is not the caller's, and said with the title's caller
//! (`larp_gpu::hostheap::refused`). Every other call is the host's, as
//! before: the check reads the address space's bookkeeping and the
//! allocator's page map, and releases are rare (texture and pool releases).
#![allow(non_snake_case)]

use std::ffi::c_void;

use crate::modules::files::host;
use crate::{HleModule, hle_export};

/// `ERROR_INVALID_ADDRESS`.
const ERROR_INVALID_ADDRESS: u32 = 487;

/// Where the title called from (the return address of this call), as
/// `module+offset`.
fn caller() -> String {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Diagnostics::Debug::RtlCaptureStackBackTrace;
        let mut frames = [std::ptr::null_mut(); 4];
        // SAFETY: fills at most `frames.len()` return addresses.
        let n = unsafe { RtlCaptureStackBackTrace(1, frames.len() as u32, frames.as_mut_ptr(), std::ptr::null_mut()) };
        frames[..usize::from(n)]
            .iter()
            .map(|&f| larp_loader::locate(f as usize))
            .collect::<Vec<_>>()
            .join(" <- ")
    }
    #[cfg(not(windows))]
    {
        String::from("?")
    }
}

pub extern "system" fn VirtualFree(address: *mut c_void, size: usize, kind: u32) -> i32 {
    if larp_gpu::hostheap::touches(address as usize, size, kind) {
        larp_gpu::hostheap::refused(address as usize, size, kind, &caller());
        #[cfg(windows)]
        // SAFETY: sets this thread's last error, as the host's call would.
        unsafe {
            windows_sys::Win32::Foundation::SetLastError(ERROR_INVALID_ADDRESS)
        };
        return 0;
    }
    host!("kernel32.dll", "VirtualFree": extern "system" fn(*mut c_void, usize, u32) -> i32)(address, size, kind)
}

pub(crate) fn module() -> HleModule {
    HleModule {
        name: "vmem",
        dlls: &["api-ms-win-core-memory-*", "kernel32.dll", "kernelbase.dll"],
        exports: vec![hle_export!(VirtualFree)],
    }
}
