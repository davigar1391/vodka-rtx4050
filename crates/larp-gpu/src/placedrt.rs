//! Render targets placed in a heap of their own instead of committed
//! (ported from larpcity/larp#4573, for larpcity/larp#3285 and #989). On
//! unless `LARP_COMMITTED_RT_PLACED_TEST` is `0`.
//!
//! On the NVIDIA driver measured in larpcity/larp#3285, a render target [`eligible`]
//! describes takes three times its `GetResourceAllocationInfo` size of the
//! card's memory when committed, and its heap's size when placed at offset 0
//! of a heap of that size; why is not known. With the switch on,
//! `crate::resource`'s `host_texture` makes such a texture with [`make`]
//! where it would make it committed: the same description, layout, clear
//! value and castable list, in a heap of its own that the texture holds.
//! D3D12 asks that a placed render target be initialised before any other
//! use: it is discarded and cleared to 0 (the bytes a committed one starts
//! with) on a queue of this module's own, waited for. A step refused: warned
//! once, counted, made committed as before.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG, HANDLE};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM,
    DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, DXGI_FORMAT_R10G10B10A2_UNORM,
};
use windows::Win32::Graphics::Dxgi::DXGI_ERROR_DEVICE_REMOVED;
use windows::core::Interface;

/// Whether `LARP_COMMITTED_RT_PLACED_TEST` is on (read once, logged).
pub(crate) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        // On unless turned off (larpcity/larp#4573 has it off unless turned on).
        let on = !std::env::var("LARP_COMMITTED_RT_PLACED_TEST")
            .is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"));
        tracing::info!(
            on,
            "committed render targets (2D, one sample, R8G8B8A8_UNORM, _SRGB, B8G8R8A8_UNORM, \
             R10G10B10A2_UNORM) placed in a heap of their own instead \
             (LARP_COMMITTED_RT_PLACED_TEST, larpcity/larp#3285)"
        );
        on
    })
}

/// The formats measured in larpcity/larp#3285.
const FORMATS: [DXGI_FORMAT; 4] = [
    DXGI_FORMAT_R8G8B8A8_UNORM,
    DXGI_FORMAT_R8G8B8A8_UNORM_SRGB,
    DXGI_FORMAT_B8G8R8A8_UNORM,
    DXGI_FORMAT_R10G10B10A2_UNORM,
];

/// Whether a texture of host description `d` is placed ([`make`]) instead
/// of committed: 2D, one sample, a render target, in one of [`FORMATS`].
pub(crate) fn eligible(d: &D3D12_RESOURCE_DESC) -> bool {
    d.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D
        && d.SampleDesc.Count == 1
        && d.Flags.0 & D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET.0 != 0
        && FORMATS.contains(&d.Format)
}

/// The size and alignment of the heap of a texture of allocation size and
/// alignment `plain` and, where known, those made castable: the larger of
/// each, the alignment at least a heap's 64 KiB, the size a multiple of it.
fn heap_size(plain: (u64, u64), castable: Option<(u64, u64)>) -> (u64, u64) {
    let (size, alignment) = castable.map_or(plain, |c| (plain.0.max(c.0), plain.1.max(c.1)));
    let alignment = alignment.max(64 << 10);
    (size.next_multiple_of(alignment), alignment)
}

/// Whether a direct queue may take a texture to `layout`: the common and
/// generic layouts (0 to 11) and the direct queue's own (18 to 23).
fn direct_layout(layout: u32) -> bool {
    matches!(layout, 0..=11 | 18..=23)
}

/// The mip levels of a texture of `d` (0 in the description: all).
fn mips(d: &D3D12_RESOURCE_DESC) -> u32 {
    match d.MipLevels {
        0 => 64 - d.Width.max(u64::from(d.Height)).max(1).leading_zeros(),
        n => u32::from(n),
    }
}

/// Textures placed, their heaps' bytes and those made committed after a
/// refusal, since the start; the initialisations' microseconds, in all and
/// the longest.
static COUNTS: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];
const PLACED: usize = 0;
const BYTES: usize = 1;
const REFUSED: usize = 2;
const INIT_US: usize = 3;
const INIT_US_MAX: usize = 4;

/// A texture [`make`] placed, and its heap, which the texture holds: the
/// caller counts the heap and sets its residency priority.
pub(crate) struct Placed {
    pub(crate) texture: ID3D12Resource,
    pub(crate) heap: ID3D12Heap,
}

/// The texture of host description `plain` ([`eligible`]; `desc1`: the
/// same) in host layout `layout`, with clear value `clear` and castable to
/// `casts`, as `host_texture` would make it committed, placed at offset 0 of a heap of
/// its own and initialised. `None`: a step was refused (warned once,
/// counted) and nothing is left made.
pub(crate) fn make(
    host: &crate::host::Host,
    device: &ID3D12Device10,
    plain: &D3D12_RESOURCE_DESC,
    desc1: &D3D12_RESOURCE_DESC1,
    layout: u32,
    clear: Option<*const D3D12_CLEAR_VALUE>,
    casts: &[u32],
) -> Option<Placed> {
    let made = if ready(&host.device) {
        let castable = crate::poolheap::castable_info(host, plain, casts);
        place(device, plain, desc1, layout, clear, casts, castable)
            .and_then(|p| init(&host.device, &p.texture, layout).map(|()| p))
    } else {
        Err(("Init", E_FAIL.into()))
    };
    match made {
        Ok(p) => {
            COUNTS[PLACED].fetch_add(1, Relaxed);
            // SAFETY: a plain query of a live heap.
            COUNTS[BYTES].fetch_add(unsafe { p.heap.GetDesc() }.SizeInBytes, Relaxed);
            crate::host::name(&p.heap, || {
                let (w, h, f) = (plain.Width, plain.Height, plain.Format.0);
                format!("heap of texture {w}x{h} f{f} flags {:#x}", plain.Flags.0)
            });
            Some(p)
        }
        Err((step, error)) => {
            COUNTS[REFUSED].fetch_add(1, Relaxed);
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| {
                tracing::warn!(
                    step, %error, desc = ?plain, layout,
                    "a render target could not be placed in a heap of its own: committed \
                     instead (LARP_COMMITTED_RT_PLACED_TEST; said once, counted)"
                );
            });
            None
        }
    }
}

type Refused = (&'static str, windows::core::Error);

/// [`make`]'s texture and heap, not initialised; `castable`: the size and
/// alignment of the texture made castable, where known.
fn place(
    device: &ID3D12Device10,
    plain: &D3D12_RESOURCE_DESC,
    desc1: &D3D12_RESOURCE_DESC1,
    layout: u32,
    clear: Option<*const D3D12_CLEAR_VALUE>,
    casts: &[u32],
    castable: Option<(u64, u64)>,
) -> Result<Placed, Refused> {
    let refused = |step| move |e| (step, e);
    if !direct_layout(layout) {
        return Err(("layout", E_INVALIDARG.into()));
    }
    // SAFETY: a plain query on a live device.
    let info = unsafe { device.GetResourceAllocationInfo(0, &[*plain]) };
    if info.SizeInBytes == u64::MAX || info.Alignment == 0 {
        return Err(("GetResourceAllocationInfo", E_INVALIDARG.into()));
    }
    let (size, alignment) = heap_size((info.SizeInBytes, info.Alignment), castable);
    // DEFAULT, not CREATE_NOT_ZEROED: as a committed resource's heap.
    let heap_desc = D3D12_HEAP_DESC {
        SizeInBytes: size,
        Properties: D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            ..Default::default()
        },
        Alignment: alignment,
        Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_RT_DS_TEXTURES,
    };
    let mut heap: Option<ID3D12Heap> = None;
    // SAFETY: plain creation.
    unsafe { device.CreateHeap(&heap_desc, &mut heap) }.map_err(refused("CreateHeap"))?;
    let heap = heap.ok_or(("CreateHeap", E_FAIL.into()))?;
    let formats: Vec<DXGI_FORMAT> = casts.iter().map(|&f| DXGI_FORMAT(f as i32)).collect();
    let mut texture: Option<ID3D12Resource> = None;
    // SAFETY: a live heap of the size the device gives the description (and
    // its castable list) at offset 0; the description, clear value and
    // formats as the committed creation is given them.
    unsafe {
        device.CreatePlacedResource2(
            &heap,
            0,
            desc1,
            D3D12_BARRIER_LAYOUT(layout as i32),
            clear,
            (!formats.is_empty()).then_some(formats.as_slice()),
            &mut texture,
        )
    }
    .map_err(refused("CreatePlacedResource2"))?;
    let texture = texture.ok_or(("CreatePlacedResource2", E_FAIL.into()))?;
    // {81569552-310B-41D2-8548-0CD5B6218052}
    const HOLD: windows::core::GUID =
        windows::core::GUID::from_u128(0x8156_9552_310b_41d2_8548_0cd5_b621_8052);
    // SAFETY: a plain call on a live object; the host takes a reference of
    // its own to the heap and releases it when it destroys the texture.
    unsafe { texture.SetPrivateDataInterface(&HOLD, &heap) }
        .map_err(refused("SetPrivateDataInterface"))?;
    Ok(Placed { texture, heap })
}

/// The RTV slots of [`Init`]: one per mip level (15 at most).
const RTV_SLOTS: u32 = 16;

/// What initialises placed textures: a direct queue, list and fence of its
/// own, and a CPU heap of render target views. Used under [`INIT`]'s lock.
struct Init {
    queue: ID3D12CommandQueue,
    allocator: ID3D12CommandAllocator,
    list: ID3D12GraphicsCommandList7,
    fence: ID3D12Fence,
    value: u64,
    rtv: ID3D12DescriptorHeap,
    step: usize,
    /// Something failed (recording, closing, sending or waiting): nothing is
    /// recorded again, and every later texture is made committed (fail
    /// closed).
    broken: bool,
    /// A list was sent and not seen finished (a failed signal or wait, or a
    /// fence short of its value): its allocator, and what it names, may
    /// still be read by the card, so they are never reset or freed.
    in_flight: bool,
}

// SAFETY: D3D12 objects are free-threaded; the list and its allocator are
// used by one thread at a time ([`INIT`]'s lock).
unsafe impl Send for Init {}

impl Init {
    fn new(device: &ID3D12Device) -> windows::core::Result<Init> {
        let direct = D3D12_COMMAND_LIST_TYPE_DIRECT;
        let rtv = D3D12_DESCRIPTOR_HEAP_TYPE_RTV;
        // SAFETY: plain creations on a live device.
        let mut init = unsafe {
            let queue_desc = D3D12_COMMAND_QUEUE_DESC {
                Type: direct,
                ..Default::default()
            };
            let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(direct)?;
            let list: ID3D12GraphicsCommandList7 =
                device.CreateCommandList(0, direct, &allocator, None::<&ID3D12PipelineState>)?;
            list.Close()?;
            let rtv_desc = D3D12_DESCRIPTOR_HEAP_DESC {
                Type: rtv,
                NumDescriptors: RTV_SLOTS,
                ..Default::default()
            };
            Init {
                queue: device.CreateCommandQueue(&queue_desc)?,
                allocator,
                list,
                fence: device.CreateFence(0, D3D12_FENCE_FLAG_NONE)?,
                value: 0,
                rtv: device.CreateDescriptorHeap(&rtv_desc)?,
                step: device.GetDescriptorHandleIncrementSize(rtv) as usize,
                broken: false,
                in_flight: false,
            }
        };
        // An empty submission first: the first texture's does not also pay
        // for the list's first memory.
        if let Err(e) = init.submit(|_| ()) {
            if init.in_flight {
                // Possibly still running: kept, never freed.
                std::mem::forget(init);
            }
            return Err(e);
        }
        Ok(init)
    }

    /// Records with `record`, sends, and waits for the card to finish it.
    fn submit(
        &mut self,
        record: impl FnOnce(&ID3D12GraphicsCommandList7),
    ) -> windows::core::Result<()> {
        if self.broken {
            return Err(E_FAIL.into());
        }
        // The allocator is reset only once the fence shows the last list
        // sent on it finished.
        if let Err(e) = self.finished() {
            self.broken = true;
            self.in_flight = true;
            return Err(e);
        }
        // SAFETY: the allocator's last list finished (checked just above);
        // our list, queue and fence.
        unsafe {
            // Recorded and closed, not sent: on a failure nothing is in
            // flight, but the list's state is unknown, so it is not used
            // again.
            let recorded = (|| -> windows::core::Result<ID3D12CommandList> {
                self.allocator.Reset()?;
                self.list
                    .Reset(&self.allocator, None::<&ID3D12PipelineState>)?;
                record(&self.list);
                self.list.Close()?;
                self.list.cast()
            })();
            let list = match recorded {
                Ok(list) => list,
                Err(e) => {
                    self.broken = true;
                    return Err(e);
                }
            };
            self.queue.ExecuteCommandLists(&[Some(list)]);
            self.value += 1;
            // A null event: returns once the fence has the value. (A removed
            // device reports u64::MAX.)
            let waited = self
                .queue
                .Signal(&self.fence, self.value)
                .and_then(|()| {
                    self.fence
                        .SetEventOnCompletion(self.value, HANDLE::default())
                })
                .and_then(|()| self.finished());
            // Sent and not seen finished: never reset or freed, and what the
            // list names is kept by the caller ([`Init::run`]).
            if waited.is_err() {
                self.broken = true;
                self.in_flight = true;
            }
            waited
        }
    }

    /// `Ok` when the fence has reached the value of the last list sent (so
    /// that list finished): an error for a removed device (`u64::MAX`) or a
    /// value short of it.
    fn finished(&self) -> windows::core::Result<()> {
        // SAFETY: a plain query of our fence.
        match unsafe { self.fence.GetCompletedValue() } {
            u64::MAX => Err(DXGI_ERROR_DEVICE_REMOVED.into()),
            v if v < self.value => Err(E_FAIL.into()),
            _ => Ok(()),
        }
    }

    /// Initialises `texture`, just placed and not yet used, as D3D12 asks of
    /// a placed render target before any other operation: a barrier from
    /// UNDEFINED to RENDER_TARGET with the discard flag, a clear of every
    /// subresource to 0, and a barrier to `layout`, the one it was made in.
    /// Waited for: ready ahead of anything any queue is sent afterwards.
    fn run(
        &mut self,
        device: &ID3D12Device,
        texture: &ID3D12Resource,
        layout: u32,
    ) -> windows::core::Result<()> {
        if self.broken {
            return Err(E_FAIL.into());
        }
        // SAFETY: a live texture.
        let d = unsafe { texture.GetDesc() };
        let mips = mips(&d);
        if mips > RTV_SLOTS {
            return Err(E_INVALIDARG.into());
        }
        // SAFETY: a plain query of our heap.
        let start = unsafe { self.rtv.GetCPUDescriptorHandleForHeapStart() }.ptr;
        let step = self.step;
        let slot = |m: u32| D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: start + m as usize * step,
        };
        for m in 0..mips {
            let view = D3D12_RENDER_TARGET_VIEW_DESC {
                Format: d.Format,
                ViewDimension: D3D12_RTV_DIMENSION_TEXTURE2DARRAY,
                Anonymous: D3D12_RENDER_TARGET_VIEW_DESC_0 {
                    Texture2DArray: D3D12_TEX2D_ARRAY_RTV {
                        MipSlice: m,
                        ArraySize: u32::from(d.DepthOrArraySize),
                        ..Default::default()
                    },
                },
            };
            // SAFETY: a view of one mip level (all slices) of a live texture
            // in its own format, in a slot of our heap.
            unsafe { device.CreateRenderTargetView(texture, Some(&view), slot(m)) };
        }
        let target = D3D12_BARRIER_LAYOUT_RENDER_TARGET;
        let (none, rt) = (
            (D3D12_BARRIER_SYNC_NONE, D3D12_BARRIER_ACCESS_NO_ACCESS),
            (
                D3D12_BARRIER_SYNC_RENDER_TARGET,
                D3D12_BARRIER_ACCESS_RENDER_TARGET,
            ),
        );
        let barrier = |before: (_, _, _), after: (_, _, _), flags| D3D12_TEXTURE_BARRIER {
            SyncBefore: before.0,
            SyncAfter: after.0,
            AccessBefore: before.1,
            AccessAfter: after.1,
            LayoutBefore: before.2,
            LayoutAfter: after.2,
            // SAFETY: borrowed, no reference taken: `texture` outlives the
            // recording and the wait for it.
            pResource: unsafe { std::mem::transmute_copy(texture) },
            // Every subresource.
            Subresources: D3D12_BARRIER_SUBRESOURCE_RANGE {
                IndexOrFirstMipLevel: u32::MAX,
                ..Default::default()
            },
            Flags: flags,
        };
        let barriers = [
            barrier(
                (none.0, none.1, D3D12_BARRIER_LAYOUT_UNDEFINED),
                (rt.0, rt.1, target),
                D3D12_TEXTURE_BARRIER_FLAG_DISCARD,
            ),
            barrier(
                (rt.0, rt.1, target),
                (none.0, none.1, D3D12_BARRIER_LAYOUT(layout as i32)),
                Default::default(),
            ),
        ];
        let group = |b: &D3D12_TEXTURE_BARRIER| D3D12_BARRIER_GROUP {
            Type: D3D12_BARRIER_TYPE_TEXTURE,
            NumBarriers: 1,
            Anonymous: D3D12_BARRIER_GROUP_0 {
                pTextureBarriers: b,
            },
        };
        let done = self.submit(|list| {
            // SAFETY: barriers of a live texture, views in our heap.
            unsafe {
                list.Barrier(&[group(&barriers[0])]);
                for m in 0..mips {
                    list.ClearRenderTargetView(slot(m), &[0.0; 4], None);
                }
                if layout != target.0 as u32 {
                    list.Barrier(&[group(&barriers[1])]);
                }
            }
        });
        if done.is_err() && self.in_flight {
            // The list may still write the texture: it (and the heap it
            // holds) is kept for good, never freed under the card.
            std::mem::forget(texture.clone());
        }
        done
    }
}

/// The [`Init`] of the host's device, made at the first placed texture;
/// `Err` when it could not be.
static INIT: Mutex<Option<Result<Init, ()>>> = Mutex::new(None);

/// Whether the host's [`Init`] is there (made at the first call) and
/// usable: nothing is placed otherwise.
fn ready(device: &ID3D12Device) -> bool {
    let mut g = INIT.lock().unwrap_or_else(|e| e.into_inner());
    let init = g.get_or_insert_with(|| {
        Init::new(device)
            .map_err(|e| tracing::warn!(error = %e, "no queue to initialise placed render targets"))
    });
    init.as_ref().is_ok_and(|i| !i.broken)
}

/// [`Init::run`] on the host's [`Init`] ([`ready`]), timed from asking for
/// it.
fn init(device: &ID3D12Device, texture: &ID3D12Resource, layout: u32) -> Result<(), Refused> {
    let began = Instant::now();
    let mut g = INIT.lock().unwrap_or_else(|e| e.into_inner());
    let Some(Ok(init)) = g.as_mut() else {
        return Err(("Init", E_FAIL.into()));
    };
    let done = init
        .run(device, texture, layout)
        .map_err(|e| ("initialisation", e));
    drop(g);
    let us = began.elapsed().as_micros() as u64;
    COUNTS[INIT_US].fetch_add(us, Relaxed);
    COUNTS[INIT_US_MAX].fetch_max(us, Relaxed);
    done
}

/// Once a second: with the switch on, what was placed, when it changed, at
/// most once a minute.
pub(crate) fn second() {
    static SAID: Mutex<Option<(Instant, u64)>> = Mutex::new(None);
    if !enabled() {
        return;
    }
    let [placed, bytes, refused, us, us_max] = COUNTS.each_ref().map(|c| c.load(Relaxed));
    let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
    let seen = placed + refused;
    if seen == 0 || said.is_some_and(|(at, n)| n == seen || at.elapsed().as_secs() < 60) {
        return;
    }
    *said = Some((Instant::now(), seen));
    tracing::info!(
        "render targets placed in a heap of their own since the start \
         (LARP_COMMITTED_RT_PLACED_TEST): {placed}, {} MB; made committed after a refusal: \
         {refused}; their initialisation {} ms in all, the longest {} ms",
        bytes >> 20,
        us / 1000,
        us_max / 1000,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Dxgi::Common::{
        DXGI_FORMAT_D32_FLOAT, DXGI_FORMAT_R8G8B8A8_TYPELESS, DXGI_FORMAT_R16G16B16A16_FLOAT,
        DXGI_SAMPLE_DESC,
    };

    fn target(
        format: DXGI_FORMAT,
        flags: D3D12_RESOURCE_FLAGS,
        w: u64,
        h: u32,
    ) -> D3D12_RESOURCE_DESC {
        D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: w,
            Height: h,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Flags: flags,
            ..Default::default()
        }
    }

    #[test]
    fn only_single_sample_2d_targets_of_the_four_formats_are_eligible() {
        let rt = D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET;
        let uav = D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
        for format in FORMATS {
            assert!(eligible(&target(format, rt, 3840, 2160)), "{format:?}");
            assert!(
                eligible(&target(format, rt | uav, 3840, 2160)),
                "{format:?} with UAV"
            );
            assert!(
                !eligible(&target(format, uav, 3840, 2160)),
                "{format:?} not a target"
            );
            let mut d = target(format, rt, 3840, 2160);
            d.SampleDesc.Count = 4;
            assert!(!eligible(&d), "{format:?} with 4 samples");
            d = target(format, rt, 3840, 2160);
            d.Dimension = D3D12_RESOURCE_DIMENSION_TEXTURE3D;
            assert!(!eligible(&d), "{format:?} 3D");
        }
        for format in [
            DXGI_FORMAT_R16G16B16A16_FLOAT,
            DXGI_FORMAT_R8G8B8A8_TYPELESS,
        ] {
            assert!(!eligible(&target(format, rt, 3840, 2160)), "{format:?}");
        }
        let depth = D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL;
        assert!(!eligible(&target(DXGI_FORMAT_D32_FLOAT, depth, 3840, 2160)));
    }

    #[test]
    fn heap_size_is_the_larger_size_on_the_larger_alignment_at_least_64_kib() {
        let k64 = 64 << 10;
        assert_eq!(heap_size((33_423_360, k64), None), (33_423_360, k64));
        assert_eq!(
            heap_size((33_423_360, k64), Some((33_488_896, k64))),
            (33_488_896, k64)
        );
        assert_eq!(
            heap_size((33_423_360, k64), Some((k64, k64))),
            (33_423_360, k64)
        );
        assert_eq!(heap_size((100_000, 4096), None), (131_072, k64));
        assert_eq!(
            heap_size((131_072, k64), Some((131_072, 4 << 20))),
            (4 << 20, 4 << 20)
        );
    }

    #[test]
    fn direct_layouts_and_mip_counts() {
        assert!((0..=11).chain(18..=23).all(direct_layout));
        assert!(
            !(12..=17)
                .chain([24, 30, 31, D3D12_BARRIER_LAYOUT_UNDEFINED.0 as u32])
                .any(direct_layout)
        );
        let mut d = target(
            DXGI_FORMAT_R8G8B8A8_UNORM,
            D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
            3840,
            2160,
        );
        assert_eq!(mips(&d), 1);
        d.MipLevels = 0;
        assert_eq!(mips(&d), 12);
        (d.Width, d.Height) = (1, 1);
        assert_eq!(mips(&d), 1);
    }

    /// The card's own memory in use: a placed target adds its heap's size,
    /// exactly what `GetResourceAllocationInfo` gives (a committed one: three
    /// times that on the NVIDIA driver of larpcity/larp#3285), and gives it back with the
    /// texture, which holds the heap.
    #[test]
    #[ignore = "requires a hardware D3D12 adapter with enhanced barriers; run alone"]
    fn a_placed_target_takes_its_allocation_size_and_gives_it_back() {
        use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
        use windows::Win32::Graphics::Dxgi::*;
        let mut device: Option<ID3D12Device> = None;
        // SAFETY: plain creations and queries.
        let (device, adapter) = unsafe {
            D3D12CreateDevice(None, D3D_FEATURE_LEVEL_12_0, &mut device)
                .expect("D3D12CreateDevice");
            let device = device.expect("device");
            let factory: IDXGIFactory4 =
                CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).expect("factory");
            let adapter: IDXGIAdapter3 = factory
                .EnumAdapterByLuid(device.GetAdapterLuid())
                .expect("adapter");
            (device, adapter)
        };
        let used = || {
            let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
            // SAFETY: a plain query that fills our structure.
            unsafe { adapter.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut info) }
                .expect("memory");
            info.CurrentUsage
        };
        let device10: ID3D12Device10 = device.cast().expect("ID3D12Device10");
        let mut init = Init::new(&device).expect("Init");
        let rt = D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET;
        let layout = D3D12_BARRIER_LAYOUT_COMMON.0 as u32;
        let mut make = |d: &D3D12_RESOURCE_DESC| {
            let desc1 = D3D12_RESOURCE_DESC1 {
                Dimension: d.Dimension,
                Alignment: d.Alignment,
                Width: d.Width,
                Height: d.Height,
                DepthOrArraySize: d.DepthOrArraySize,
                MipLevels: d.MipLevels,
                Format: d.Format,
                SampleDesc: d.SampleDesc,
                Layout: d.Layout,
                Flags: d.Flags,
                SamplerFeedbackMipRegion: D3D12_MIP_REGION::default(),
            };
            let p = place(&device10, d, &desc1, layout, None, &[], None).expect("placed");
            init.run(&device, &p.texture, layout).expect("initialised");
            p
        };
        let _first = make(&target(DXGI_FORMAT_R8G8B8A8_UNORM, rt, 64, 64));
        let before = used();
        let (mut textures, mut expected) = (Vec::new(), 0);
        for (format, w, h) in [
            (DXGI_FORMAT_R8G8B8A8_UNORM, 3840, 2160),
            (DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, 2560, 1440),
            (DXGI_FORMAT_B8G8R8A8_UNORM, 1920, 1080),
            (DXGI_FORMAT_R10G10B10A2_UNORM, 1920, 1088),
        ] {
            let d = target(format, rt, w, h);
            // SAFETY: a plain query.
            let size = unsafe { device.GetResourceAllocationInfo(0, &[d]) }.SizeInBytes;
            let p = make(&d);
            // SAFETY: a plain query of a live heap.
            assert_eq!(unsafe { p.heap.GetDesc() }.SizeInBytes, size, "{format:?}");
            expected += size;
            textures.push(p.texture);
        }
        let taken = used() as i64 - before as i64;
        assert_eq!(
            taken, expected as i64,
            "the card's memory the placed targets take"
        );
        drop(textures);
        assert_eq!(used(), before, "the card's memory once they are gone");
    }

    /// Not in larpcity/larp#4573: prints what this card gives a
    /// render target made committed and one placed, by format, flags and size.
    #[test]
    #[ignore = "requires a hardware D3D12 adapter with enhanced barriers; run alone"]
    fn measure_committed_against_placed_on_this_card() {
        use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
        use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8_UNORM, DXGI_FORMAT_R11G11B10_FLOAT};
        use windows::Win32::Graphics::Dxgi::*;
        let mut device: Option<ID3D12Device> = None;
        // SAFETY: plain creations and queries.
        let (device, adapter) = unsafe {
            D3D12CreateDevice(None, D3D_FEATURE_LEVEL_12_0, &mut device).expect("D3D12CreateDevice");
            let device = device.expect("device");
            let factory: IDXGIFactory4 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).expect("factory");
            let adapter: IDXGIAdapter3 = factory.EnumAdapterByLuid(device.GetAdapterLuid()).expect("adapter");
            (device, adapter)
        };
        let used = || {
            let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
            // SAFETY: a plain query that fills our structure.
            unsafe { adapter.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut info) }.expect("memory");
            info.CurrentUsage
        };
        let device10: ID3D12Device10 = device.cast().expect("ID3D12Device10");
        let rt = D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET;
        let rt_uav = rt | D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
        let layout = D3D12_BARRIER_LAYOUT_COMMON;
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        println!("format flags size | asked KB | committed KB (ratio) | placed KB (ratio)");
        let others = [DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_R11G11B10_FLOAT, DXGI_FORMAT_R8_UNORM];
        for format in FORMATS.into_iter().chain(others) {
            for flags in [rt, rt_uav, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS] {
                if flags != rt && format == DXGI_FORMAT_R8G8B8A8_UNORM_SRGB {
                    continue;
                }
                for (w, h) in [(3440, 1440), (2656, 1104), (1024, 1024), (256, 256)] {
                    let d = target(format, flags, w, h);
                    let desc1 = D3D12_RESOURCE_DESC1 {
                        Dimension: d.Dimension,
                        Alignment: d.Alignment,
                        Width: d.Width,
                        Height: d.Height,
                        DepthOrArraySize: d.DepthOrArraySize,
                        MipLevels: d.MipLevels,
                        Format: d.Format,
                        SampleDesc: d.SampleDesc,
                        Layout: d.Layout,
                        Flags: d.Flags,
                        SamplerFeedbackMipRegion: D3D12_MIP_REGION::default(),
                    };
                    // SAFETY: a plain query.
                    let asked = unsafe { device.GetResourceAllocationInfo(0, &[d]) }.SizeInBytes;
                    let before = used();
                    let mut committed: Option<ID3D12Resource> = None;
                    // SAFETY: plain creation.
                    unsafe {
                        device10.CreateCommittedResource3(
                            &heap,
                            D3D12_HEAP_FLAG_NONE,
                            &desc1,
                            layout,
                            None,
                            None::<&ID3D12ProtectedResourceSession>,
                            None,
                            &mut committed,
                        )
                    }
                    .expect("committed");
                    let by_committed = used().saturating_sub(before);
                    drop(committed);
                    let before = used();
                    // (`place`'s heaps take render targets only.)
                    let placed = (flags.0 & rt.0 != 0)
                        .then(|| place(&device10, &d, &desc1, layout.0 as u32, None, &[], None).expect("placed"));
                    let by_placed = used().saturating_sub(before);
                    drop(placed);
                    let ratio = |n: u64| n as f64 / asked as f64;
                    println!(
                        "f{:<3} {:<6} {w}x{h} | {} | {} ({:.2}) | {} ({:.2})",
                        format.0,
                        if flags == rt {
                            "rt"
                        } else if flags == rt_uav {
                            "rt+uav"
                        } else {
                            "uav"
                        },
                        asked >> 10,
                        by_committed >> 10,
                        ratio(by_committed),
                        by_placed >> 10,
                        ratio(by_placed),
                    );
                }
            }
        }
    }
}
