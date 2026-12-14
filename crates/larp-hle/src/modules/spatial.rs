//! The title's spatial-audio output, turned into an ordinary shared-mode
//! WASAPI stream.
//!
//! The title reaches its audio device only through COM: `CoCreateInstance`
//! of `MMDeviceEnumerator`, `IMMDevice::Activate` of `ISpatialAudioClient`,
//! and `ActivateSpatialAudioStream` for an `ISpatialAudioObjectRenderStream`
//! with a static channel bed and no dynamic objects. It never initialises an
//! `IAudioClient` for output, so the endpoint's effects chain never sees it.
//!
//! On by default (`LARP_SPATIAL_AUDIO=0` turns it off): the title's `CoCreateInstance`
//! (the `api-ms-win-core-com` import, which nothing else overrides) wraps the
//! enumerator it returns. The wrapper hands every call to the host's own
//! objects except `IMMDevice::Activate(ISpatialAudioClient)`, which answers
//! with ours. Our stream takes the bed channels the title writes each pass,
//! mixes them to stereo, optionally applies a low shelf, and plays the result
//! through an event-driven shared-mode `IAudioClient` on the default render
//! endpoint, which the endpoint's effects (and so the Realtek EQ) process.
//!
//! Pacing: the title waits on the event it gave the stream, then runs
//! `BeginUpdatingAudioObjects` .. `EndUpdatingAudioObjects`. We set that event
//! whenever the ring between the two threads holds less than the latency
//! target, from the output thread and from `End` itself. When no output
//! device can be opened a timer thread drains the ring at real time instead,
//! so the title never stalls on its audio.
//!
//! Settings (environment, read once): `LARP_SPATIAL_AUDIO` 0/1,
//! `LARP_SPATIAL_BASS_DB` and `LARP_SPATIAL_BASS_HZ` (low shelf),
//! `LARP_SPATIAL_LFE_DB`, `LARP_SPATIAL_GAIN_DB`, `LARP_SPATIAL_LATENCY_MS`,
//! `LARP_SPATIAL_FRAMES`, `LARP_SPATIAL_LOG`.
#![allow(non_snake_case)]
#![allow(clippy::missing_safety_doc)]

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioClient,
    IAudioRenderClient, IMMDevice, IMMDeviceEnumerator, IMMNotificationClient, ISpatialAudioClient,
    ISpatialAudioObject, ISpatialAudioObjectBase, ISpatialAudioObjectRenderStream,
    ISpatialAudioObjectRenderStreamBase, MMDeviceEnumerator, WAVEFORMATEX, eConsole, eRender,
};
use windows::Win32::Media::Audio::{DEVICE_STATE, EDataFlow, ERole, IAudioFormatEnumerator};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::{GUID, HRESULT, IUnknown, Interface};
use windows_sys::Win32::System::Threading::{
    CreateEventW, SetEvent, WaitForMultipleObjects, WaitForSingleObject,
};

use super::spatial_core::{
    Biquad, Config, RATE, StereoRing, bed_gains, bed_types, is_object_format, mix_object,
    parse_activation, soft_clip, wants_pass, OBJ_BED_MASK, OBJ_FRONT_LEFT, OBJ_FRONT_RIGHT,
};
use crate::{HleModule, hle_export};

const S_OK: HRESULT = HRESULT(0);
const S_FALSE: HRESULT = HRESULT(1);
const E_NOTIMPL: HRESULT = HRESULT(0x8000_4001_u32 as i32);
const E_NOINTERFACE: HRESULT = HRESULT(0x8000_4002_u32 as i32);
const E_POINTER: HRESULT = HRESULT(0x8000_4003_u32 as i32);
const E_FAIL: HRESULT = HRESULT(0x8000_4005_u32 as i32);
const E_INVALIDARG: HRESULT = HRESULT(0x8007_0057_u32 as i32);
const AUDCLNT_E_UNSUPPORTED_FORMAT: HRESULT = HRESULT(0x8889_0008_u32 as i32);

static CONFIG: LazyLock<Config> = LazyLock::new(|| {
    let c = Config::from_lookup(|k| std::env::var(k).ok());
    if c.enabled {
        tracing::info!(
            frames = c.frames,
            target_ms = c.target_ms,
            bass_db = c.bass_db,
            bass_hz = c.bass_hz,
            lfe_gain = c.lfe_gain,
            master = c.master,
            "spatial audio: bridged to shared-mode WASAPI (LARP_SPATIAL_AUDIO=0 turns it off)"
        );
    }
    c
});

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// COM object plumbing.

#[repr(C)]
struct Unknown {
    query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
}

#[repr(C)]
struct Com<V: 'static, T> {
    vtbl: &'static V,
    refs: AtomicU32,
    data: T,
}

trait Object {
    fn answers(iid: &GUID) -> bool;
    fn forward(&self, _iid: &GUID, _out: *mut *mut c_void) -> Option<HRESULT> {
        None
    }
}

fn create<V: 'static, T>(vtbl: &'static V, data: T) -> *mut c_void {
    Box::into_raw(Box::new(Com {
        vtbl,
        refs: AtomicU32::new(1),
        data,
    }))
    .cast()
}

unsafe fn data<'a, V: 'static, T>(this: *mut c_void) -> &'a T {
    // SAFETY: `this` is one of our `Com<V, T>` objects, alive while the caller holds a reference.
    unsafe { &(*this.cast::<Com<V, T>>()).data }
}

unsafe extern "system" fn query_interface<V: 'static, T: Object>(
    this: *mut c_void,
    iid: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    // SAFETY: COM contract: `iid` and `out` are valid when not null.
    unsafe {
        *out = std::ptr::null_mut();
        if iid.is_null() {
            return E_POINTER;
        }
        let iid = &*iid;
        if *iid == IUnknown::IID || T::answers(iid) {
            add_ref::<V, T>(this);
            *out = this;
            return S_OK;
        }
        match data::<V, T>(this).forward(iid, out) {
            Some(hr) => hr,
            None => E_NOINTERFACE,
        }
    }
}

unsafe extern "system" fn add_ref<V: 'static, T>(this: *mut c_void) -> u32 {
    // SAFETY: as in `data`.
    unsafe { (*this.cast::<Com<V, T>>()).refs.fetch_add(1, Ordering::Relaxed) + 1 }
}

unsafe extern "system" fn release<V: 'static, T>(this: *mut c_void) -> u32 {
    // SAFETY: as in `data`; the last release frees the box we made in `create`.
    unsafe {
        let left = (*this.cast::<Com<V, T>>()).refs.fetch_sub(1, Ordering::AcqRel) - 1;
        if left == 0 {
            drop(Box::from_raw(this.cast::<Com<V, T>>()));
        }
        left
    }
}

const fn unknown<V: 'static, T: Object>() -> Unknown {
    Unknown {
        query_interface: query_interface::<V, T>,
        add_ref: add_ref::<V, T>,
        release: release::<V, T>,
    }
}

fn wave_format(p: *const WAVEFORMATEX) -> Option<(u16, u16, u32, u16)> {
    if p.is_null() {
        return None;
    }
    // SAFETY: the title passes a WAVEFORMATEX; the structure is packed, so read it unaligned.
    let f = unsafe { p.read_unaligned() };
    Some((f.wFormatTag, f.nChannels, f.nSamplesPerSec, f.wBitsPerSample))
}

static OBJECT_FORMAT: WAVEFORMATEX = WAVEFORMATEX {
    wFormatTag: 3,
    nChannels: 1,
    nSamplesPerSec: RATE,
    nAvgBytesPerSec: RATE * 4,
    nBlockAlign: 4,
    wBitsPerSample: 32,
    cbSize: 0,
};

// The enumerator and device wrappers.

#[repr(C)]
struct EnumeratorVtbl {
    base: Unknown,
    EnumAudioEndpoints: unsafe extern "system" fn(*mut c_void, i32, u32, *mut *mut c_void) -> HRESULT,
    GetDefaultAudioEndpoint: unsafe extern "system" fn(*mut c_void, i32, i32, *mut *mut c_void) -> HRESULT,
    GetDevice: unsafe extern "system" fn(*mut c_void, *const u16, *mut *mut c_void) -> HRESULT,
    RegisterEndpointNotificationCallback: unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT,
    UnregisterEndpointNotificationCallback: unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT,
}

struct Enumerator {
    inner: IMMDeviceEnumerator,
}

impl Object for Enumerator {
    fn answers(iid: &GUID) -> bool {
        *iid == IMMDeviceEnumerator::IID
    }
    fn forward(&self, iid: &GUID, out: *mut *mut c_void) -> Option<HRESULT> {
        // SAFETY: `out` was checked by the caller.
        Some(unsafe { (Interface::vtable(&self.inner).base__.QueryInterface)(self.inner.as_raw(), iid, out) })
    }
}

static ENUMERATOR_VTBL: EnumeratorVtbl = EnumeratorVtbl {
    base: unknown::<EnumeratorVtbl, Enumerator>(),
    EnumAudioEndpoints: enumerator_enum,
    GetDefaultAudioEndpoint: enumerator_default,
    GetDevice: enumerator_device,
    RegisterEndpointNotificationCallback: enumerator_register,
    UnregisterEndpointNotificationCallback: enumerator_unregister,
};

unsafe extern "system" fn enumerator_enum(this: *mut c_void, flow: i32, state: u32, out: *mut *mut c_void) -> HRESULT {
    // SAFETY: our object; the host's method gets the title's own arguments.
    unsafe {
        let e = data::<EnumeratorVtbl, Enumerator>(this);
        (Interface::vtable(&e.inner).EnumAudioEndpoints)(e.inner.as_raw(), EDataFlow(flow), DEVICE_STATE(state), out)
    }
}

unsafe extern "system" fn enumerator_default(this: *mut c_void, flow: i32, role: i32, out: *mut *mut c_void) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    // SAFETY: our object; `out` checked above.
    unsafe {
        let e = data::<EnumeratorVtbl, Enumerator>(this);
        let hr = (Interface::vtable(&e.inner).GetDefaultAudioEndpoint)(e.inner.as_raw(), EDataFlow(flow), ERole(role), out);
        wrap_device(hr, out)
    }
}

unsafe extern "system" fn enumerator_device(this: *mut c_void, id: *const u16, out: *mut *mut c_void) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    // SAFETY: our object; `out` checked above.
    unsafe {
        let e = data::<EnumeratorVtbl, Enumerator>(this);
        let hr = (Interface::vtable(&e.inner).GetDevice)(e.inner.as_raw(), windows::core::PCWSTR(id), out);
        wrap_device(hr, out)
    }
}

unsafe extern "system" fn enumerator_register(this: *mut c_void, client: *mut c_void) -> HRESULT {
    // SAFETY: our object; the title's callback object goes to the host unchanged.
    unsafe {
        let e = data::<EnumeratorVtbl, Enumerator>(this);
        match IMMNotificationClient::from_raw_borrowed(&client) {
            Some(c) => e.inner.RegisterEndpointNotificationCallback(c).into(),
            None => E_POINTER,
        }
    }
}

unsafe extern "system" fn enumerator_unregister(this: *mut c_void, client: *mut c_void) -> HRESULT {
    // SAFETY: as above.
    unsafe {
        let e = data::<EnumeratorVtbl, Enumerator>(this);
        match IMMNotificationClient::from_raw_borrowed(&client) {
            Some(c) => e.inner.UnregisterEndpointNotificationCallback(c).into(),
            None => E_POINTER,
        }
    }
}

#[repr(C)]
struct DeviceVtbl {
    base: Unknown,
    Activate: unsafe extern "system" fn(*mut c_void, *const GUID, u32, *const c_void, *mut *mut c_void) -> HRESULT,
    OpenPropertyStore: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> HRESULT,
    GetId: unsafe extern "system" fn(*mut c_void, *mut *mut u16) -> HRESULT,
    GetState: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT,
}

struct Device {
    inner: IMMDevice,
}

impl Object for Device {
    fn answers(iid: &GUID) -> bool {
        *iid == IMMDevice::IID
    }
    fn forward(&self, iid: &GUID, out: *mut *mut c_void) -> Option<HRESULT> {
        // SAFETY: `out` was checked by the caller.
        Some(unsafe { (Interface::vtable(&self.inner).base__.QueryInterface)(self.inner.as_raw(), iid, out) })
    }
}

static DEVICE_VTBL: DeviceVtbl = DeviceVtbl {
    base: unknown::<DeviceVtbl, Device>(),
    Activate: device_activate,
    OpenPropertyStore: device_properties,
    GetId: device_id,
    GetState: device_state,
};

unsafe fn wrap_device(hr: HRESULT, out: *mut *mut c_void) -> HRESULT {
    // SAFETY: on success `*out` is the host's new IMMDevice, which we take over.
    unsafe {
        if hr.is_ok() && !(*out).is_null() {
            let inner = IMMDevice::from_raw(*out);
            *out = create(&DEVICE_VTBL, Device { inner });
        }
    }
    hr
}

unsafe extern "system" fn device_activate(
    this: *mut c_void,
    iid: *const GUID,
    clsctx: u32,
    params: *const c_void,
    out: *mut *mut c_void,
) -> HRESULT {
    // SAFETY: our object; arguments are the title's own.
    unsafe {
        let d = data::<DeviceVtbl, Device>(this);
        if !iid.is_null() && !out.is_null() && *iid == ISpatialAudioClient::IID {
            *out = create(&SPATIAL_CLIENT_VTBL, SpatialClient::new());
            tracing::debug!("spatial audio: ISpatialAudioClient answered by the bridge");
            return S_OK;
        }
        (Interface::vtable(&d.inner).Activate)(d.inner.as_raw(), iid, windows::Win32::System::Com::CLSCTX(clsctx), params.cast(), out)
    }
}

unsafe extern "system" fn device_properties(this: *mut c_void, mode: u32, out: *mut *mut c_void) -> HRESULT {
    // SAFETY: our object; forwarded unchanged.
    unsafe {
        let d = data::<DeviceVtbl, Device>(this);
        (Interface::vtable(&d.inner).OpenPropertyStore)(d.inner.as_raw(), windows::Win32::System::Com::STGM(mode), out)
    }
}

unsafe extern "system" fn device_id(this: *mut c_void, out: *mut *mut u16) -> HRESULT {
    // SAFETY: our object; forwarded unchanged.
    unsafe {
        let d = data::<DeviceVtbl, Device>(this);
        (Interface::vtable(&d.inner).GetId)(d.inner.as_raw(), out.cast())
    }
}

unsafe extern "system" fn device_state(this: *mut c_void, out: *mut u32) -> HRESULT {
    // SAFETY: our object; forwarded unchanged.
    unsafe {
        let d = data::<DeviceVtbl, Device>(this);
        (Interface::vtable(&d.inner).GetState)(d.inner.as_raw(), out.cast())
    }
}

// The output side: one sink per client, shared by its streams.

struct StreamState {
    ring: StereoRing,
    event: usize,
    frames: u32,
    running: AtomicBool,
    objects: Mutex<Vec<Arc<ObjectState>>>,
    overflow: AtomicU64,
}

impl StreamState {
    fn signal(&self) {
        if self.event != 0 {
            // SAFETY: the title's own event handle; a stale one only fails.
            unsafe { SetEvent(self.event as *mut c_void) };
        }
    }

    fn wake_if_low(&self, target: usize) {
        if self.running.load(Ordering::Acquire) && wants_pass(self.ring.len(), target) {
            self.signal();
        }
    }
}

struct Shared {
    streams: Mutex<Vec<Arc<StreamState>>>,
    stop: AtomicBool,
    stop_event: usize,
    started: AtomicBool,
}

struct Sink {
    shared: Arc<Shared>,
}

impl Sink {
    fn new() -> Sink {
        // SAFETY: a manual-reset, unnamed event.
        let stop_event = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) } as usize;
        Sink {
            shared: Arc::new(Shared {
                streams: Mutex::new(Vec::new()),
                stop: AtomicBool::new(false),
                stop_event,
                started: AtomicBool::new(false),
            }),
        }
    }

    fn add(&self, stream: Arc<StreamState>) {
        lock(&self.shared.streams).push(stream);
        if !cfg!(test) && !self.shared.started.swap(true, Ordering::AcqRel) {
            let shared = self.shared.clone();
            if let Err(e) = std::thread::Builder::new()
                .name("larp spatial audio".into())
                .spawn(move || sink_main(shared))
            {
                tracing::warn!(error = %e, "spatial audio: output thread not started");
            }
        }
    }

    fn remove(&self, stream: &Arc<StreamState>) {
        lock(&self.shared.streams).retain(|s| !Arc::ptr_eq(s, stream));
    }
}

impl Drop for Sink {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        if self.shared.stop_event != 0 {
            // SAFETY: our event; the thread holds its own `Arc<Shared>` and closes it on exit.
            unsafe { SetEvent(self.shared.stop_event as *mut c_void) };
        }
    }
}

fn snapshot(shared: &Shared) -> Vec<Arc<StreamState>> {
    lock(&shared.streams).clone()
}

fn sink_main(shared: Arc<Shared>) {
    // SAFETY: COM on this thread of ours.
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    while !shared.stop.load(Ordering::Acquire) {
        // SAFETY: COM calls with parameters built here.
        match unsafe { play(&shared) } {
            Ok(()) => break,
            Err(e) => {
                tracing::warn!(error = %e, "spatial audio: no shared-mode output; draining silently, retrying in 2 s");
                drain_silently(&shared, Duration::from_secs(2));
            }
        }
    }
    if com {
        // SAFETY: balances the `CoInitializeEx` above.
        unsafe { windows::Win32::System::Com::CoUninitialize() };
    }
    // SAFETY: the sink's event, no longer waited on by anyone.
    unsafe { windows_sys::Win32::Foundation::CloseHandle(shared.stop_event as *mut c_void) };
}

fn drain_silently(shared: &Shared, how_long: Duration) {
    let cfg = &*CONFIG;
    let target = cfg.target_frames();
    let pass = Duration::from_micros(cfg.frames as u64 * 1_000_000 / RATE as u64);
    let end = Instant::now() + how_long;
    let mut scratch = vec![[0f32; 2]; cfg.frames as usize * 4];
    let mut next = Instant::now();
    while Instant::now() < end && !shared.stop.load(Ordering::Acquire) {
        let streams = snapshot(shared);
        for s in &streams {
            while s.ring.pop(&mut scratch) == scratch.len() {}
            s.wake_if_low(target);
        }
        next += pass;
        let wait = next.saturating_duration_since(Instant::now());
        // SAFETY: waits on our own event.
        unsafe { WaitForSingleObject(shared.stop_event as *mut c_void, wait.as_millis().max(1) as u32) };
    }
}

fn extensible_stereo_float48() -> [u8; 40] {
    let mut f = [0u8; 40];
    f[0..2].copy_from_slice(&0xfffeu16.to_le_bytes());
    f[2..4].copy_from_slice(&2u16.to_le_bytes());
    f[4..8].copy_from_slice(&RATE.to_le_bytes());
    f[8..12].copy_from_slice(&(RATE * 8).to_le_bytes());
    f[12..14].copy_from_slice(&8u16.to_le_bytes());
    f[14..16].copy_from_slice(&32u16.to_le_bytes());
    f[16..18].copy_from_slice(&22u16.to_le_bytes());
    f[18..20].copy_from_slice(&32u16.to_le_bytes());
    f[20..24].copy_from_slice(&3u32.to_le_bytes());
    let sub = GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);
    f[24..28].copy_from_slice(&sub.data1.to_le_bytes());
    f[28..30].copy_from_slice(&sub.data2.to_le_bytes());
    f[30..32].copy_from_slice(&sub.data3.to_le_bytes());
    f[32..40].copy_from_slice(&sub.data4);
    f
}

unsafe fn play(shared: &Shared) -> windows::core::Result<()> {
    // SAFETY: COM calls with parameters built here; the render buffer is
    // written only between `GetBuffer` and `ReleaseBuffer`.
    unsafe {
        let devices: IMMDeviceEnumerator = windows::Win32::System::Com::CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        let format = extensible_stereo_float48();
        let flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK
            | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
            | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 0, 0, format.as_ptr().cast::<WAVEFORMATEX>(), None)?;
        let ready = CreateEventW(std::ptr::null(), 0, 0, std::ptr::null());
        if ready.is_null() {
            return Err(windows::core::Error::from_hresult(E_FAIL));
        }
        let result = render(shared, &client, ready);
        windows_sys::Win32::Foundation::CloseHandle(ready);
        let _ = client.Stop();
        result
    }
}

unsafe fn render(shared: &Shared, client: &IAudioClient, ready: *mut c_void) -> windows::core::Result<()> {
    let cfg = &*CONFIG;
    // SAFETY: as in `play`.
    unsafe {
        client.SetEventHandle(windows::Win32::Foundation::HANDLE(ready))?;
        let size = client.GetBufferSize()?;
        let out: IAudioRenderClient = client.GetService()?;
        let first = out.GetBuffer(size)?;
        std::ptr::write_bytes(first, 0, size as usize * 8);
        out.ReleaseBuffer(size, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)?;
        client.Start()?;
        tracing::info!(buffer_frames = size, rate = RATE, "spatial audio: playing through shared-mode WASAPI");
        let target = cfg.target_frames();
        let mut shelf = Biquad::low_shelf(RATE as f32, cfg.bass_hz, cfg.bass_db);
        let mut mixed = vec![[0f32; 2]; size as usize];
        let mut part = vec![[0f32; 2]; size as usize];
        let handles = [ready, shared.stop_event as *mut c_void];
        let (mut passes, mut starved) = (0u64, 0u64);
        let mut logged = Instant::now();
        loop {
            let woke = WaitForMultipleObjects(2, handles.as_ptr(), 0, 200);
            if shared.stop.load(Ordering::Acquire) || woke == 1 {
                return Ok(());
            }
            let padding = client.GetCurrentPadding()?;
            let free = size.saturating_sub(padding) as usize;
            if free == 0 {
                continue;
            }
            let streams = snapshot(shared);
            mixed[..free].fill([0.0; 2]);
            let mut got_any = 0;
            for s in &streams {
                let got = s.ring.pop(&mut part[..free]);
                got_any = got_any.max(got);
                for (m, p) in mixed[..got].iter_mut().zip(&part[..got]) {
                    m[0] += p[0];
                    m[1] += p[1];
                }
            }
            if !streams.is_empty() && got_any < free {
                starved += 1;
            }
            if !shelf.is_identity() {
                shelf.process(&mut mixed[..free]);
            }
            let buffer = out.GetBuffer(free as u32)?.cast::<f32>();
            for (i, f) in mixed[..free].iter().enumerate() {
                *buffer.add(i * 2) = soft_clip(f[0] * cfg.master);
                *buffer.add(i * 2 + 1) = soft_clip(f[1] * cfg.master);
            }
            out.ReleaseBuffer(free as u32, 0)?;
            for s in &streams {
                s.wake_if_low(target);
            }
            passes += 1;
            if cfg.log && logged.elapsed() >= Duration::from_secs(5) {
                logged = Instant::now();
                tracing::info!(passes, starved, "spatial audio: output passes and underruns");
            }
        }
    }
}

// Objects.

struct ObjectState {
    kind: u32,
    buffer: Box<[std::cell::UnsafeCell<f32>]>,
    touched: AtomicBool,
    active: AtomicBool,
    volume: AtomicU32,
}

// SAFETY: the buffer is written by the title's render thread between
// `Begin` and `End` and read by `End` on the same thread; the flags are atomic.
unsafe impl Sync for ObjectState {}
unsafe impl Send for ObjectState {}

#[repr(C)]
struct ObjectVtbl {
    base: Unknown,
    GetBuffer: unsafe extern "system" fn(*mut c_void, *mut *mut u8, *mut u32) -> HRESULT,
    SetEndOfStream: unsafe extern "system" fn(*mut c_void, u32) -> HRESULT,
    IsActive: unsafe extern "system" fn(*mut c_void, *mut i32) -> HRESULT,
    GetAudioObjectType: unsafe extern "system" fn(*mut c_void, *mut i32) -> HRESULT,
    SetPosition: unsafe extern "system" fn(*mut c_void, f32, f32, f32) -> HRESULT,
    SetVolume: unsafe extern "system" fn(*mut c_void, f32) -> HRESULT,
}

struct SpatialObject {
    state: Arc<ObjectState>,
    stream: Arc<StreamState>,
}

impl Object for SpatialObject {
    fn answers(iid: &GUID) -> bool {
        *iid == ISpatialAudioObject::IID || *iid == ISpatialAudioObjectBase::IID
    }
}

impl Drop for SpatialObject {
    fn drop(&mut self) {
        lock(&self.stream.objects).retain(|o| !Arc::ptr_eq(o, &self.state));
    }
}

static OBJECT_VTBL: ObjectVtbl = ObjectVtbl {
    base: unknown::<ObjectVtbl, SpatialObject>(),
    GetBuffer: object_buffer,
    SetEndOfStream: object_end,
    IsActive: object_active,
    GetAudioObjectType: object_type,
    SetPosition: object_position,
    SetVolume: object_volume,
};

unsafe extern "system" fn object_buffer(this: *mut c_void, buffer: *mut *mut u8, bytes: *mut u32) -> HRESULT {
    if buffer.is_null() || bytes.is_null() {
        return E_POINTER;
    }
    // SAFETY: our object; out pointers checked above.
    unsafe {
        let o = &data::<ObjectVtbl, SpatialObject>(this).state;
        if !o.active.load(Ordering::Acquire) {
            return E_FAIL;
        }
        o.touched.store(true, Ordering::Release);
        *buffer = o.buffer.as_ptr().cast::<u8>().cast_mut();
        *bytes = (o.buffer.len() * 4) as u32;
    }
    S_OK
}

unsafe extern "system" fn object_end(this: *mut c_void, _frames: u32) -> HRESULT {
    // SAFETY: our object.
    unsafe { data::<ObjectVtbl, SpatialObject>(this).state.active.store(false, Ordering::Release) };
    S_OK
}

unsafe extern "system" fn object_active(this: *mut c_void, out: *mut i32) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    // SAFETY: our object; `out` checked above.
    unsafe { *out = data::<ObjectVtbl, SpatialObject>(this).state.active.load(Ordering::Acquire) as i32 };
    S_OK
}

unsafe extern "system" fn object_type(this: *mut c_void, out: *mut i32) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    // SAFETY: our object; `out` checked above.
    unsafe { *out = data::<ObjectVtbl, SpatialObject>(this).state.kind as i32 };
    S_OK
}

unsafe extern "system" fn object_position(_this: *mut c_void, _x: f32, _y: f32, _z: f32) -> HRESULT {
    S_OK
}

unsafe extern "system" fn object_volume(this: *mut c_void, volume: f32) -> HRESULT {
    if !volume.is_finite() {
        return E_INVALIDARG;
    }
    // SAFETY: our object.
    unsafe {
        data::<ObjectVtbl, SpatialObject>(this)
            .state
            .volume
            .store(volume.clamp(0.0, 4.0).to_bits(), Ordering::Relaxed)
    };
    S_OK
}

// The render stream.

#[repr(C)]
struct StreamVtbl {
    base: Unknown,
    GetAvailableDynamicObjectCount: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT,
    GetService: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    Start: unsafe extern "system" fn(*mut c_void) -> HRESULT,
    Stop: unsafe extern "system" fn(*mut c_void) -> HRESULT,
    Reset: unsafe extern "system" fn(*mut c_void) -> HRESULT,
    BeginUpdatingAudioObjects: unsafe extern "system" fn(*mut c_void, *mut u32, *mut u32) -> HRESULT,
    EndUpdatingAudioObjects: unsafe extern "system" fn(*mut c_void) -> HRESULT,
    ActivateSpatialAudioObject: unsafe extern "system" fn(*mut c_void, i32, *mut *mut c_void) -> HRESULT,
}

struct SpatialStream {
    state: Arc<StreamState>,
    sink: Arc<Sink>,
    mask: u32,
    scratch: Mutex<Vec<[f32; 2]>>,
    target: usize,
}

impl Object for SpatialStream {
    fn answers(iid: &GUID) -> bool {
        *iid == ISpatialAudioObjectRenderStream::IID || *iid == ISpatialAudioObjectRenderStreamBase::IID
    }
}

impl Drop for SpatialStream {
    fn drop(&mut self) {
        self.state.running.store(false, Ordering::Release);
        self.sink.remove(&self.state);
    }
}

static STREAM_VTBL: StreamVtbl = StreamVtbl {
    base: unknown::<StreamVtbl, SpatialStream>(),
    GetAvailableDynamicObjectCount: stream_dynamic,
    GetService: stream_service,
    Start: stream_start,
    Stop: stream_stop,
    Reset: stream_reset,
    BeginUpdatingAudioObjects: stream_begin,
    EndUpdatingAudioObjects: stream_end,
    ActivateSpatialAudioObject: stream_activate,
};

unsafe extern "system" fn stream_dynamic(_this: *mut c_void, out: *mut u32) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    // SAFETY: `out` checked above.
    unsafe { *out = 0 };
    S_OK
}

unsafe extern "system" fn stream_service(_this: *mut c_void, _iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    if !out.is_null() {
        // SAFETY: `out` checked above.
        unsafe { *out = std::ptr::null_mut() };
    }
    E_NOINTERFACE
}

unsafe extern "system" fn stream_start(this: *mut c_void) -> HRESULT {
    // SAFETY: our object.
    let s = unsafe { data::<StreamVtbl, SpatialStream>(this) };
    s.state.running.store(true, Ordering::Release);
    s.state.signal();
    S_OK
}

unsafe extern "system" fn stream_stop(this: *mut c_void) -> HRESULT {
    // SAFETY: our object.
    unsafe { data::<StreamVtbl, SpatialStream>(this).state.running.store(false, Ordering::Release) };
    S_OK
}

unsafe extern "system" fn stream_reset(this: *mut c_void) -> HRESULT {
    // SAFETY: our object.
    let s = unsafe { data::<StreamVtbl, SpatialStream>(this) };
    s.state.ring.request_flush();
    s.state.signal();
    S_OK
}

unsafe extern "system" fn stream_begin(this: *mut c_void, dynamic: *mut u32, frames: *mut u32) -> HRESULT {
    if dynamic.is_null() || frames.is_null() {
        return E_POINTER;
    }
    // SAFETY: our object; out pointers checked above.
    unsafe {
        *dynamic = 0;
        *frames = data::<StreamVtbl, SpatialStream>(this).state.frames;
    }
    S_OK
}

unsafe extern "system" fn stream_end(this: *mut c_void) -> HRESULT {
    // SAFETY: our object.
    let s = unsafe { data::<StreamVtbl, SpatialStream>(this) };
    let cfg = &*CONFIG;
    let frames = s.state.frames as usize;
    let mut scratch = lock(&s.scratch);
    scratch.clear();
    scratch.resize(frames, [0.0; 2]);
    {
        let objects = lock(&s.state.objects);
        for o in objects.iter() {
            if !o.touched.swap(false, Ordering::AcqRel) {
                continue;
            }
            // SAFETY: the title wrote this buffer on this thread since `Begin`.
            let src = unsafe { std::slice::from_raw_parts(o.buffer.as_ptr().cast::<f32>(), o.buffer.len()) };
            let volume = f32::from_bits(o.volume.load(Ordering::Relaxed));
            mix_object(&mut scratch, src, bed_gains(o.kind, cfg.lfe_gain), volume);
        }
    }
    if s.state.ring.push(&scratch) < frames {
        s.state.overflow.fetch_add(1, Ordering::Relaxed);
    }
    drop(scratch);
    s.state.wake_if_low(s.target);
    S_OK
}

unsafe extern "system" fn stream_activate(this: *mut c_void, kind: i32, out: *mut *mut c_void) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    // SAFETY: our object; `out` checked above.
    unsafe {
        *out = std::ptr::null_mut();
        let s = data::<StreamVtbl, SpatialStream>(this);
        let kind = kind as u32;
        if kind == 0 || !kind.is_power_of_two() || kind & s.mask == 0 {
            return E_INVALIDARG;
        }
        let state = Arc::new(ObjectState {
            kind,
            buffer: (0..s.state.frames).map(|_| std::cell::UnsafeCell::new(0.0)).collect(),
            touched: AtomicBool::new(false),
            active: AtomicBool::new(true),
            volume: AtomicU32::new(1f32.to_bits()),
        });
        lock(&s.state.objects).push(state.clone());
        *out = create(&OBJECT_VTBL, SpatialObject { state, stream: s.state.clone() });
    }
    S_OK
}

// The client and its format enumerator.

#[repr(C)]
struct ClientVtbl {
    base: Unknown,
    GetStaticObjectPosition: unsafe extern "system" fn(*mut c_void, i32, *mut f32, *mut f32, *mut f32) -> HRESULT,
    GetNativeStaticObjectTypeMask: unsafe extern "system" fn(*mut c_void, *mut i32) -> HRESULT,
    GetMaxDynamicObjectCount: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT,
    GetSupportedAudioObjectFormatEnumerator: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
    GetMaxFrameCount: unsafe extern "system" fn(*mut c_void, *const WAVEFORMATEX, *mut u32) -> HRESULT,
    IsAudioObjectFormatSupported: unsafe extern "system" fn(*mut c_void, *const WAVEFORMATEX) -> HRESULT,
    IsSpatialAudioStreamAvailable: unsafe extern "system" fn(*mut c_void, *const GUID, *const c_void) -> HRESULT,
    ActivateSpatialAudioStream: unsafe extern "system" fn(*mut c_void, *const c_void, *const GUID, *mut *mut c_void) -> HRESULT,
}

struct SpatialClient {
    sink: Arc<Sink>,
}

impl SpatialClient {
    fn new() -> SpatialClient {
        SpatialClient { sink: Arc::new(Sink::new()) }
    }
}

impl Object for SpatialClient {
    fn answers(iid: &GUID) -> bool {
        *iid == ISpatialAudioClient::IID
    }
}

static SPATIAL_CLIENT_VTBL: ClientVtbl = ClientVtbl {
    base: unknown::<ClientVtbl, SpatialClient>(),
    GetStaticObjectPosition: client_position,
    GetNativeStaticObjectTypeMask: client_mask,
    GetMaxDynamicObjectCount: client_dynamic,
    GetSupportedAudioObjectFormatEnumerator: client_formats,
    GetMaxFrameCount: client_frames,
    IsAudioObjectFormatSupported: client_supported,
    IsSpatialAudioStreamAvailable: client_available,
    ActivateSpatialAudioStream: client_activate,
};

unsafe extern "system" fn client_position(_this: *mut c_void, _kind: i32, _x: *mut f32, _y: *mut f32, _z: *mut f32) -> HRESULT {
    E_NOTIMPL
}

unsafe extern "system" fn client_mask(_this: *mut c_void, out: *mut i32) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    // SAFETY: `out` checked above.
    unsafe { *out = (OBJ_FRONT_LEFT | OBJ_FRONT_RIGHT) as i32 };
    S_OK
}

unsafe extern "system" fn client_dynamic(_this: *mut c_void, out: *mut u32) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    // SAFETY: `out` checked above.
    unsafe { *out = 0 };
    S_OK
}

unsafe extern "system" fn client_formats(_this: *mut c_void, out: *mut *mut c_void) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    // SAFETY: `out` checked above.
    unsafe { *out = create(&FORMATS_VTBL, FormatList) };
    S_OK
}

unsafe extern "system" fn client_frames(_this: *mut c_void, format: *const WAVEFORMATEX, out: *mut u32) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    match wave_format(format) {
        Some((t, c, r, b)) if is_object_format(t, c, r, b) => {
            // SAFETY: `out` checked above.
            unsafe { *out = CONFIG.frames };
            S_OK
        }
        _ => AUDCLNT_E_UNSUPPORTED_FORMAT,
    }
}

unsafe extern "system" fn client_supported(_this: *mut c_void, format: *const WAVEFORMATEX) -> HRESULT {
    match wave_format(format) {
        Some((t, c, r, b)) if is_object_format(t, c, r, b) => S_OK,
        _ => AUDCLNT_E_UNSUPPORTED_FORMAT,
    }
}

unsafe extern "system" fn client_available(_this: *mut c_void, kind: *const GUID, _params: *const c_void) -> HRESULT {
    // SAFETY: a GUID pointer from the title, when not null.
    match unsafe { kind.as_ref() } {
        Some(g) if *g == ISpatialAudioObjectRenderStream::IID => S_OK,
        _ => S_FALSE,
    }
}

#[repr(C)]
struct Propvariant {
    vt: u16,
    reserved: [u16; 3],
    size: u32,
    pad: u32,
    blob: *const u8,
}

unsafe extern "system" fn client_activate(
    this: *mut c_void,
    params: *const c_void,
    iid: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    if params.is_null() || iid.is_null() || out.is_null() {
        return E_POINTER;
    }
    // SAFETY: our object; the title's PROPVARIANT and the blob it points to.
    unsafe {
        *out = std::ptr::null_mut();
        let client = data::<ClientVtbl, SpatialClient>(this);
        let iid = &*iid;
        if *iid != ISpatialAudioObjectRenderStream::IID && *iid != ISpatialAudioObjectRenderStreamBase::IID {
            return E_NOINTERFACE;
        }
        let pv = &*params.cast::<Propvariant>();
        if pv.blob.is_null() {
            return E_INVALIDARG;
        }
        let blob = std::slice::from_raw_parts(pv.blob, pv.size as usize);
        let a = match parse_activation(pv.vt, blob) {
            Ok(a) => a,
            Err(why) => {
                tracing::warn!(why, "spatial audio: stream activation refused");
                return E_INVALIDARG;
            }
        };
        match wave_format(a.format_ptr as *const WAVEFORMATEX) {
            Some((t, c, r, b)) if is_object_format(t, c, r, b) => {}
            _ => return AUDCLNT_E_UNSUPPORTED_FORMAT,
        }
        if a.static_mask & !OBJ_BED_MASK != 0 || a.max_dynamic != 0 || a.event == 0 {
            tracing::warn!(?a, "spatial audio: stream activation outside what the bridge serves");
            return E_INVALIDARG;
        }
        let cfg = &*CONFIG;
        let state = Arc::new(StreamState {
            ring: StereoRing::new((cfg.target_frames() * 4).next_power_of_two()),
            event: a.event,
            frames: cfg.frames,
            running: AtomicBool::new(false),
            objects: Mutex::new(Vec::new()),
            overflow: AtomicU64::new(0),
        });
        client.sink.add(state.clone());
        tracing::info!(
            bed = ?bed_types(a.static_mask),
            category = a.category,
            frames = cfg.frames,
            "spatial audio: render stream created"
        );
        *out = create(
            &STREAM_VTBL,
            SpatialStream {
                state,
                sink: client.sink.clone(),
                mask: a.static_mask,
                scratch: Mutex::new(Vec::new()),
                target: cfg.target_frames(),
            },
        );
    }
    S_OK
}

#[repr(C)]
struct FormatsVtbl {
    base: Unknown,
    GetCount: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT,
    GetFormat: unsafe extern "system" fn(*mut c_void, u32, *mut *const WAVEFORMATEX) -> HRESULT,
}

struct FormatList;

impl Object for FormatList {
    fn answers(iid: &GUID) -> bool {
        *iid == IAudioFormatEnumerator::IID
    }
}

static FORMATS_VTBL: FormatsVtbl = FormatsVtbl {
    base: unknown::<FormatsVtbl, FormatList>(),
    GetCount: formats_count,
    GetFormat: formats_get,
};

unsafe extern "system" fn formats_count(_this: *mut c_void, out: *mut u32) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    // SAFETY: `out` checked above.
    unsafe { *out = 1 };
    S_OK
}

unsafe extern "system" fn formats_get(_this: *mut c_void, index: u32, out: *mut *const WAVEFORMATEX) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    if index != 0 {
        return E_INVALIDARG;
    }
    // SAFETY: `out` checked above; the format is a static that outlives every caller.
    unsafe { *out = &OBJECT_FORMAT };
    S_OK
}

// The hook.

type CoCreateInstanceFn =
    unsafe extern "system" fn(*const GUID, *mut c_void, u32, *const GUID, *mut *mut c_void) -> HRESULT;

fn host_create_instance() -> Option<CoCreateInstanceFn> {
    static REAL: OnceLock<Option<usize>> = OnceLock::new();
    let found = *REAL.get_or_init(|| crate::host::function("api-ms-win-core-com-l1-1-0.dll", "CoCreateInstance"));
    // SAFETY: the host's `CoCreateInstance` has exactly this signature.
    found.map(|p| unsafe { std::mem::transmute::<usize, CoCreateInstanceFn>(p) })
}

/// The title's `CoCreateInstance`: the host's, with the device enumerator it
/// returns wrapped when the bridge is on.
extern "system" fn CoCreateInstance(
    clsid: *const GUID,
    outer: *mut c_void,
    context: u32,
    iid: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    let Some(real) = host_create_instance() else {
        return E_FAIL;
    };
    // SAFETY: the title's own arguments go to the host unchanged.
    let hr = unsafe { real(clsid, outer, context, iid, out) };
    if !hr.is_ok() || out.is_null() || clsid.is_null() || iid.is_null() || !CONFIG.enabled {
        return hr;
    }
    // SAFETY: valid pointers on success; the new interface is the host's enumerator, which we take over.
    unsafe {
        if *clsid == MMDeviceEnumerator && *iid == IMMDeviceEnumerator::IID && !(*out).is_null() {
            let inner = IMMDeviceEnumerator::from_raw(*out);
            *out = create(&ENUMERATOR_VTBL, Enumerator { inner });
            tracing::debug!("spatial audio: MMDeviceEnumerator wrapped");
        }
    }
    hr
}

pub(crate) fn module() -> HleModule {
    HleModule {
        name: "spatial",
        dlls: &["api-ms-win-core-com-*", "ole32.dll"],
        exports: vec![hle_export!(CoCreateInstance)],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Media::Audio::{
        AudioObjectType, AudioObjectType_FrontCenter, AudioObjectType_FrontLeft,
        AudioObjectType_FrontRight, IAudioFormatEnumerator,
    };
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;

    fn client() -> ISpatialAudioClient {
        // SAFETY: a fresh COM object of ours with one reference, owned by the wrapper.
        unsafe { ISpatialAudioClient::from_raw(create(&SPATIAL_CLIENT_VTBL, SpatialClient::new())) }
    }

    fn signalled(event: *mut c_void) -> bool {
        // SAFETY: waits on our own event without blocking.
        unsafe { WaitForSingleObject(event, 0) == 0 }
    }

    #[test]
    fn the_output_format_matches_the_sdk_layout() {
        use windows::Win32::Media::Audio::WAVEFORMATEXTENSIBLE;
        let bytes = extensible_stereo_float48();
        assert_eq!(bytes.len(), std::mem::size_of::<WAVEFORMATEXTENSIBLE>());
        // SAFETY: 40 bytes laid out as the packed structure.
        let f = unsafe { bytes.as_ptr().cast::<WAVEFORMATEXTENSIBLE>().read_unaligned() };
        let sub = f.SubFormat;
        assert_eq!(sub, GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71));
        let (tag, ch, rate, bits, align) = (f.Format.wFormatTag, f.Format.nChannels, f.Format.nSamplesPerSec, f.Format.wBitsPerSample, f.Format.nBlockAlign);
        assert_eq!((tag, ch, rate, bits, align), (0xfffe, 2, 48_000, 32, 8));
        let mask = f.dwChannelMask;
        assert_eq!(mask, 3);
    }

    #[test]
    fn the_calls_the_title_makes_work_through_the_sdk_vtables() {
        let c = client();
        // SAFETY: calls through the SDK's own vtable layout into our objects.
        unsafe {
            assert_eq!(c.GetMaxDynamicObjectCount().unwrap(), 0);
            assert_eq!(c.GetNativeStaticObjectTypeMask().unwrap(), AudioObjectType(0x6));
            let list: IAudioFormatEnumerator = c.GetSupportedAudioObjectFormatEnumerator().unwrap();
            assert_eq!(list.GetCount().unwrap(), 1);
            assert!(list.GetFormat(1).is_err());
            let fmt = list.GetFormat(0).unwrap();
            c.IsAudioObjectFormatSupported(fmt).unwrap();
            let bad = WAVEFORMATEX { wFormatTag: 1, nChannels: 2, nSamplesPerSec: 44_100, nAvgBytesPerSec: 0, nBlockAlign: 4, wBitsPerSample: 16, cbSize: 0 };
            assert!(c.IsAudioObjectFormatSupported(&bad).is_err());

            let event = CreateEventW(std::ptr::null(), 0, 0, std::ptr::null());
            let mut params = [0u8; 40];
            params[0..8].copy_from_slice(&(fmt as usize as u64).to_le_bytes());
            params[8..12].copy_from_slice(&6u32.to_le_bytes());
            params[20..24].copy_from_slice(&6u32.to_le_bytes());
            params[24..32].copy_from_slice(&(event as usize as u64).to_le_bytes());
            let pv = Propvariant { vt: 0x41, reserved: [0; 3], size: 40, pad: 0, blob: params.as_ptr() };
            let stream: ISpatialAudioObjectRenderStream =
                c.ActivateSpatialAudioStream(std::ptr::from_ref(&pv).cast::<PROPVARIANT>()).unwrap();
            let base: ISpatialAudioObjectRenderStreamBase = stream.cast().unwrap();
            assert_eq!(base.GetAvailableDynamicObjectCount().unwrap(), 0);

            let mut refused = pv;
            refused.vt = 0x8;
            assert!(c.ActivateSpatialAudioStream::<ISpatialAudioObjectRenderStream>(std::ptr::from_ref(&refused).cast::<PROPVARIANT>()).is_err());

            assert!(!signalled(event));
            stream.Start().unwrap();
            assert!(signalled(event));

            let (mut dynamic, mut frames) = (9u32, 0u32);
            let cfg = &*CONFIG;
            let target = cfg.target_frames();
            let mut pushed = 0usize;
            while pushed < target {
                stream.BeginUpdatingAudioObjects(&mut dynamic, &mut frames).unwrap();
                assert_eq!((dynamic, frames), (0, cfg.frames));
                let left = stream.ActivateSpatialAudioObject(AudioObjectType_FrontLeft).unwrap();
                let right = stream.ActivateSpatialAudioObject(AudioObjectType_FrontRight).unwrap();
                assert!(stream.ActivateSpatialAudioObject(AudioObjectType_FrontCenter).is_err());
                assert!(left.IsActive().unwrap().as_bool());
                assert_eq!(right.GetAudioObjectType().unwrap(), AudioObjectType_FrontRight);
                for (obj, value) in [(&left, 0.5f32), (&right, 0.25f32)] {
                    let (mut p, mut bytes) = (std::ptr::null_mut::<u8>(), 0u32);
                    obj.GetBuffer(&mut p, &mut bytes).unwrap();
                    assert_eq!(bytes, frames * 4);
                    std::slice::from_raw_parts_mut(p.cast::<f32>(), frames as usize).fill(value);
                }
                right.SetVolume(0.5).unwrap();
                stream.EndUpdatingAudioObjects().unwrap();
                pushed += frames as usize;
                let low = pushed < target;
                assert_eq!(signalled(event), low, "event after {pushed} of {target}");
            }
            let s = data::<StreamVtbl, SpatialStream>(stream.as_raw());
            assert_eq!(s.state.ring.len(), target);
            let mut out = [[0f32; 2]; 4];
            assert_eq!(s.state.ring.pop(&mut out), 4);
            assert_eq!(out[0], [0.5, 0.125]);
            assert_eq!(lock(&s.state.objects).len(), 0);

            stream.Reset().unwrap();
            assert!(signalled(event));
            assert_eq!(s.state.ring.pop(&mut out), 0);
            stream.Stop().unwrap();
            drop(stream);
            windows_sys::Win32::Foundation::CloseHandle(event);
        }
    }

    #[test]
    #[ignore = "uses the machine's audio service (read-only: activates, never plays)"]
    fn the_enumerator_wrapper_swaps_only_the_spatial_client() {
        // SAFETY: COM on the test thread; the host's enumerator is wrapped like the hook does.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let real: IMMDeviceEnumerator =
                windows::Win32::System::Com::CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
            let wrapped = IMMDeviceEnumerator::from_raw(create(&ENUMERATOR_VTBL, Enumerator { inner: real }));
            let device = wrapped.GetDefaultAudioEndpoint(eRender, eConsole).unwrap();
            let id = device.GetId().unwrap().to_string().unwrap();
            assert!(id.starts_with("{0.0.0.00000000}"), "{id}");
            let audio: IAudioClient = device.Activate(CLSCTX_ALL, None).unwrap();
            let mix = audio.GetMixFormat().unwrap();
            assert!((*mix).nChannels >= 1);
            windows::Win32::System::Com::CoTaskMemFree(Some(mix as *const _));
            let spatial: ISpatialAudioClient = device.Activate(CLSCTX_ALL, None).unwrap();
            assert_eq!(spatial.GetMaxDynamicObjectCount().unwrap(), 0);
            assert!(wrapped.EnumAudioEndpoints(eRender, windows::Win32::Media::Audio::DEVICE_STATE_ACTIVE).unwrap().GetCount().unwrap() >= 1);
        }
    }

    #[test]
    #[ignore = "opens a silent shared-mode stream on the default output for about two seconds"]
    fn silent_playback_is_paced_by_the_device() {
        let c = client();
        // SAFETY: as in the test above; the sink thread is started here because tests do not start it.
        unsafe {
            let fmt = c.GetSupportedAudioObjectFormatEnumerator().unwrap().GetFormat(0).unwrap();
            let event = CreateEventW(std::ptr::null(), 0, 0, std::ptr::null());
            let mut params = [0u8; 40];
            params[0..8].copy_from_slice(&(fmt as usize as u64).to_le_bytes());
            params[8..12].copy_from_slice(&6u32.to_le_bytes());
            params[20..24].copy_from_slice(&6u32.to_le_bytes());
            params[24..32].copy_from_slice(&(event as usize as u64).to_le_bytes());
            let pv = Propvariant { vt: 0x41, reserved: [0; 3], size: 40, pad: 0, blob: params.as_ptr() };
            let stream: ISpatialAudioObjectRenderStream =
                c.ActivateSpatialAudioStream(std::ptr::from_ref(&pv).cast::<PROPVARIANT>()).unwrap();
            let shared = data::<ClientVtbl, SpatialClient>(c.as_raw()).sink.shared.clone();
            let thread = std::thread::spawn({
                let shared = shared.clone();
                move || sink_main(shared)
            });
            stream.Start().unwrap();
            let begun = Instant::now();
            let (mut passes, mut timeouts) = (0u32, 0u32);
            let (mut dynamic, mut frames) = (0u32, 0u32);
            while begun.elapsed() < Duration::from_millis(1500) {
                if WaitForSingleObject(event, 100) != 0 {
                    timeouts += 1;
                    continue;
                }
                stream.BeginUpdatingAudioObjects(&mut dynamic, &mut frames).unwrap();
                let left = stream.ActivateSpatialAudioObject(AudioObjectType_FrontLeft).unwrap();
                let (mut p, mut bytes) = (std::ptr::null_mut::<u8>(), 0u32);
                left.GetBuffer(&mut p, &mut bytes).unwrap();
                std::slice::from_raw_parts_mut(p.cast::<f32>(), frames as usize).fill(0.0);
                stream.EndUpdatingAudioObjects().unwrap();
                passes += 1;
            }
            let rate = passes as f32 * frames as f32 / begun.elapsed().as_secs_f32();
            eprintln!("passes {passes} timeouts {timeouts} frames/s {rate:.0}");
            assert!(timeouts <= 1, "{timeouts} timeouts");
            assert!((40_000.0..56_000.0).contains(&rate), "{rate}");
            stream.Stop().unwrap();
            drop(stream);
            drop(c);
            thread.join().unwrap();
            windows_sys::Win32::Foundation::CloseHandle(event);
        }
    }

    #[test]
    fn only_cocreateinstance_is_taken_from_the_com_api_set() {
        use larp_loader::Provenance;
        use larp_pe::ImportSymbol;
        let resolver = crate::HleResolver::default();
        let name = |n: &str| ImportSymbol::Name { hint: 0, name: n.into() };
        for dll in ["api-ms-win-core-com-l1-1-0.dll", "ole32.dll"] {
            assert_eq!(resolver.classify(dll, &name("CoCreateInstance")), Some(Provenance::Hle), "{dll}");
        }
        for n in ["CoInitializeEx", "CoTaskMemFree", "PropVariantClear", "CoCreateGuid"] {
            assert_eq!(resolver.classify("api-ms-win-core-com-l1-1-0.dll", &name(n)), Some(Provenance::Host), "{n}");
        }
    }
}