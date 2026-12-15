//! The title's `VirtualFree`.
//!
//! The title imports it from `api-ms-win-core-memory-l1-1-0.dll` and it went
//! straight to the host. It comes through here so that a block of
//! `XMemVirtualAlloc`'s small-block arenas (`xmem`'s `slots`) can be given
//! back to its arena, and so that a release the host refuses is said in the
//! log: either would tell why the small blocks pile up.
#![allow(non_snake_case)]
// Title code calls this through its import table, passing pointers the real
// API would trust.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use windows_sys::Win32::Foundation::{GetLastError, SetLastError};
use windows_sys::Win32::System::Memory::VirtualFree as HostVirtualFree;
use windows_sys::core::BOOL;

use crate::{HleModule, hle_export};

/// Releases the host refused, for the first few to be said.
static REFUSED: AtomicU64 = AtomicU64::new(0);

pub extern "system" fn VirtualFree(address: *mut c_void, size: usize, free_type: u32) -> BOOL {
    if let Some(done) = super::xmem::title_free(address as usize, size, free_type) {
        return done;
    }
    // SAFETY: the title's own call, passed on unchanged.
    let done = unsafe { HostVirtualFree(address, size, free_type) };
    if done == 0 {
        // SAFETY: read this thread's error before any logging.
        let error = unsafe { GetLastError() };
        if REFUSED.fetch_add(1, Relaxed) < 16 {
            tracing::warn!(
                address = format_args!("{address:p}"),
                size,
                free_type = format_args!("{free_type:#x}"),
                error,
                "VirtualFree: the host refused a release of the title's"
            );
        }
        // SAFETY: restore the error for the title after logging.
        unsafe { SetLastError(error) };
    }
    super::xmem::title_freed(done != 0);
    done
}

pub(crate) fn module() -> HleModule {
    HleModule {
        name: "memory",
        dlls: &["api-ms-win-core-memory-*", "kernel32.dll", "kernelbase.dll"],
        exports: vec![hle_export!(VirtualFree)],
    }
}
