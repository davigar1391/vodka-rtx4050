//! Pure parts of the spatial-audio bridge (`spatial.rs`): the activation
//! block the title passes, the bed-to-stereo downmix, the low-shelf EQ, the
//! single-producer ring between the title's render thread and the WASAPI
//! thread, and the settings read from the environment. Nothing here touches
//! COM, so it is unit-tested on its own.

use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

pub const RATE: u32 = 48_000;
pub const SQRT_HALF: f32 = std::f32::consts::FRAC_1_SQRT_2;

pub const OBJ_FRONT_LEFT: u32 = 0x2;
pub const OBJ_FRONT_RIGHT: u32 = 0x4;
pub const OBJ_FRONT_CENTER: u32 = 0x8;
pub const OBJ_LOW_FREQUENCY: u32 = 0x10;
pub const OBJ_SIDE_LEFT: u32 = 0x20;
pub const OBJ_SIDE_RIGHT: u32 = 0x40;
pub const OBJ_BACK_LEFT: u32 = 0x80;
pub const OBJ_BACK_RIGHT: u32 = 0x100;
pub const OBJ_TOP_FRONT_LEFT: u32 = 0x200;
pub const OBJ_TOP_FRONT_RIGHT: u32 = 0x400;
pub const OBJ_TOP_BACK_LEFT: u32 = 0x800;
pub const OBJ_TOP_BACK_RIGHT: u32 = 0x1000;
pub const OBJ_BOTTOM_FRONT_LEFT: u32 = 0x2000;
pub const OBJ_BOTTOM_FRONT_RIGHT: u32 = 0x4000;
pub const OBJ_BOTTOM_BACK_LEFT: u32 = 0x8000;
pub const OBJ_BOTTOM_BACK_RIGHT: u32 = 0x10000;
pub const OBJ_BACK_CENTER: u32 = 0x20000;
pub const OBJ_BED_MASK: u32 = 0x3fffe;

/// The set bits of a static-bed mask, lowest first.
pub fn bed_types(mask: u32) -> Vec<u32> {
    (1..=17u32)
        .map(|bit| 1u32 << bit)
        .filter(|t| mask & t != 0)
        .collect()
}

/// Left and right gain of one static bed channel in a stereo downmix: the
/// ITU-style coefficients (centre and surrounds at -3 dB, back centre at -6
/// dB). `lfe` is the gain of the low-frequency channel.
pub fn bed_gains(object_type: u32, lfe: f32) -> (f32, f32) {
    let c = SQRT_HALF;
    match object_type {
        OBJ_FRONT_LEFT => (1.0, 0.0),
        OBJ_FRONT_RIGHT => (0.0, 1.0),
        OBJ_FRONT_CENTER => (c, c),
        OBJ_LOW_FREQUENCY => (lfe, lfe),
        OBJ_SIDE_LEFT | OBJ_BACK_LEFT | OBJ_TOP_FRONT_LEFT | OBJ_TOP_BACK_LEFT
        | OBJ_BOTTOM_FRONT_LEFT | OBJ_BOTTOM_BACK_LEFT => (c, 0.0),
        OBJ_SIDE_RIGHT | OBJ_BACK_RIGHT | OBJ_TOP_FRONT_RIGHT | OBJ_TOP_BACK_RIGHT
        | OBJ_BOTTOM_FRONT_RIGHT | OBJ_BOTTOM_BACK_RIGHT => (0.0, c),
        OBJ_BACK_CENTER => (0.5, 0.5),
        _ => (c, c),
    }
}

/// Adds `src * gain` of a mono object into the stereo pass.
pub fn mix_object(out: &mut [[f32; 2]], src: &[f32], gains: (f32, f32), volume: f32) {
    let l = gains.0 * volume;
    let r = gains.1 * volume;
    for (o, s) in out.iter_mut().zip(src) {
        o[0] += s * l;
        o[1] += s * r;
    }
}

/// Smooth limiter: untouched up to 0.8, then bent toward 1.0 so a summed
/// downmix cannot wrap or hard-clip the device.
pub fn soft_clip(x: f32) -> f32 {
    const KNEE: f32 = 0.8;
    let a = x.abs();
    if a <= KNEE {
        return x;
    }
    let over = (a - KNEE) / (1.0 - KNEE);
    let shaped = KNEE + (1.0 - KNEE) * (over / (1.0 + over));
    shaped.copysign(x)
}

#[derive(Clone, Copy, Debug)]
pub struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: [f32; 2],
    z2: [f32; 2],
}

impl Biquad {
    pub fn identity() -> Self {
        Biquad { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0, z1: [0.0; 2], z2: [0.0; 2] }
    }

    /// RBJ low shelf, shelf slope 1.
    pub fn low_shelf(rate: f32, freq: f32, gain_db: f32) -> Self {
        if gain_db.abs() < 0.01 || !(10.0..rate * 0.45).contains(&freq) {
            return Self::identity();
        }
        let a = 10f32.powf(gain_db / 40.0);
        let w0 = 2.0 * std::f32::consts::PI * freq / rate;
        let (sin, cos) = w0.sin_cos();
        let alpha = sin / 2.0 * ((a + 1.0 / a) * 0.0 + 2.0).sqrt();
        let beta = 2.0 * a.sqrt() * alpha;
        let b0 = a * ((a + 1.0) - (a - 1.0) * cos + beta);
        let b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cos);
        let b2 = a * ((a + 1.0) - (a - 1.0) * cos - beta);
        let a0 = (a + 1.0) + (a - 1.0) * cos + beta;
        let a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cos);
        let a2 = (a + 1.0) + (a - 1.0) * cos - beta;
        Biquad {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
            z1: [0.0; 2],
            z2: [0.0; 2],
        }
    }

    pub fn is_identity(&self) -> bool {
        self.b0 == 1.0 && self.b1 == 0.0 && self.b2 == 0.0 && self.a1 == 0.0 && self.a2 == 0.0
    }

    /// Transposed direct form II over interleaved-pair frames, one state per channel.
    pub fn process(&mut self, frames: &mut [[f32; 2]]) {
        for f in frames {
            for ch in 0..2 {
                let x = f[ch];
                let y = self.b0 * x + self.z1[ch];
                self.z1[ch] = self.b1 * x - self.a1 * y + self.z2[ch];
                self.z2[ch] = self.b2 * x - self.a2 * y;
                f[ch] = y;
            }
        }
    }
}

/// Single-producer, single-consumer ring of stereo frames. The producer is
/// the title's render thread, the consumer the output thread. `flush` is a
/// request the consumer honours before its next read.
pub struct StereoRing {
    slots: Box<[UnsafeCell<[f32; 2]>]>,
    mask: usize,
    written: AtomicUsize,
    read: AtomicUsize,
    flush: AtomicBool,
}

// SAFETY: each slot is written only by the producer before `written` is
// published with Release and read only by the consumer after an Acquire load
// of it; `read` hands slots back the same way.
unsafe impl Sync for StereoRing {}
unsafe impl Send for StereoRing {}

impl StereoRing {
    pub fn new(capacity_frames: usize) -> Self {
        let cap = capacity_frames.next_power_of_two().max(2);
        StereoRing {
            slots: (0..cap).map(|_| UnsafeCell::new([0.0; 2])).collect(),
            mask: cap - 1,
            written: AtomicUsize::new(0),
            read: AtomicUsize::new(0),
            flush: AtomicBool::new(false),
        }
    }

    pub fn capacity(&self) -> usize {
        self.mask + 1
    }

    pub fn len(&self) -> usize {
        self.written.load(Ordering::Acquire).wrapping_sub(self.read.load(Ordering::Acquire))
    }

    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Producer only. Returns how many frames fit.
    pub fn push(&self, frames: &[[f32; 2]]) -> usize {
        let w = self.written.load(Ordering::Relaxed);
        let r = self.read.load(Ordering::Acquire);
        let free = self.capacity() - w.wrapping_sub(r);
        let n = frames.len().min(free);
        for (i, f) in frames[..n].iter().enumerate() {
            // SAFETY: slot `w + i` is free (not yet published) and ours alone.
            unsafe { *self.slots[w.wrapping_add(i) & self.mask].get() = *f };
        }
        self.written.store(w.wrapping_add(n), Ordering::Release);
        n
    }

    /// Consumer only. Returns how many frames were read.
    pub fn pop(&self, out: &mut [[f32; 2]]) -> usize {
        if self.flush.swap(false, Ordering::AcqRel) {
            self.read.store(self.written.load(Ordering::Acquire), Ordering::Release);
        }
        let r = self.read.load(Ordering::Relaxed);
        let avail = self.written.load(Ordering::Acquire).wrapping_sub(r);
        let n = out.len().min(avail);
        for (i, o) in out[..n].iter_mut().enumerate() {
            // SAFETY: slot `r + i` was published by the producer and is ours until `read` moves.
            *o = unsafe { *self.slots[r.wrapping_add(i) & self.mask].get() };
        }
        self.read.store(r.wrapping_add(n), Ordering::Release);
        n
    }

    pub fn request_flush(&self) {
        self.flush.store(true, Ordering::Release);
    }
}

/// Whether the title's render thread should be woken for another pass.
pub fn wants_pass(fill_frames: usize, target_frames: usize) -> bool {
    fill_frames < target_frames
}

pub const VT_BLOB: u16 = 0x41;
const ACTIVATION_BYTES: usize = 40;

/// `SpatialAudioObjectRenderStreamActivationParams` as the title builds it.
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Activation {
    pub format_ptr: usize,
    pub static_mask: u32,
    pub min_dynamic: u32,
    pub max_dynamic: u32,
    pub category: i32,
    pub event: usize,
    pub notify: usize,
}

/// Reads the activation block out of the `PROPVARIANT`'s blob.
pub fn parse_activation(vt: u16, blob: &[u8]) -> Result<Activation, &'static str> {
    if vt != VT_BLOB {
        return Err("not a blob");
    }
    if blob.len() < ACTIVATION_BYTES {
        return Err("blob too small");
    }
    let u32_at = |o: usize| u32::from_le_bytes(blob[o..o + 4].try_into().unwrap());
    let u64_at = |o: usize| u64::from_le_bytes(blob[o..o + 8].try_into().unwrap());
    Ok(Activation {
        format_ptr: u64_at(0) as usize,
        static_mask: u32_at(8),
        min_dynamic: u32_at(12),
        max_dynamic: u32_at(16),
        category: u32_at(20) as i32,
        event: u64_at(24) as usize,
        notify: u64_at(32) as usize,
    })
}

/// Whether a `WAVEFORMATEX` is the one object format the platform offers:
/// 48 kHz, one channel, 32-bit float.
pub fn is_object_format(tag: u16, channels: u16, rate: u32, bits: u16) -> bool {
    tag == 3 && channels == 1 && rate == RATE && bits == 32
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub enabled: bool,
    pub frames: u32,
    pub target_ms: u32,
    pub bass_db: f32,
    pub bass_hz: f32,
    pub lfe_gain: f32,
    pub master: f32,
    pub log: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            enabled: true,
            frames: 480,
            target_ms: 30,
            bass_db: 0.0,
            bass_hz: 150.0,
            lfe_gain: SQRT_HALF,
            master: 1.0,
            log: false,
        }
    }
}

fn flag(text: &str) -> Option<bool> {
    match text.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "on" | "yes" => Some(true),
        "0" | "false" | "off" | "no" => Some(false),
        _ => None,
    }
}

fn number(text: &str, min: f32, max: f32) -> Option<f32> {
    text.trim().parse::<f32>().ok().filter(|v| v.is_finite() && (min..=max).contains(v))
}

impl Config {
    /// `get` answers an environment variable by name.
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Config {
        let mut c = Config::default();
        if let Some(v) = get("LARP_SPATIAL_AUDIO").as_deref().and_then(flag) {
            c.enabled = v;
        }
        if let Some(v) = get("LARP_SPATIAL_FRAMES").as_deref().and_then(|t| number(t, 120.0, 4800.0)) {
            c.frames = v as u32;
        }
        if let Some(v) = get("LARP_SPATIAL_LATENCY_MS").as_deref().and_then(|t| number(t, 10.0, 200.0)) {
            c.target_ms = v as u32;
        }
        if let Some(v) = get("LARP_SPATIAL_BASS_DB").as_deref().and_then(|t| number(t, -12.0, 18.0)) {
            c.bass_db = v;
        }
        if let Some(v) = get("LARP_SPATIAL_BASS_HZ").as_deref().and_then(|t| number(t, 40.0, 500.0)) {
            c.bass_hz = v;
        }
        if let Some(v) = get("LARP_SPATIAL_LFE_DB").as_deref().and_then(|t| number(t, -24.0, 12.0)) {
            c.lfe_gain = 10f32.powf(v / 20.0);
        }
        if let Some(v) = get("LARP_SPATIAL_GAIN_DB").as_deref().and_then(|t| number(t, -24.0, 12.0)) {
            c.master = 10f32.powf(v / 20.0);
        }
        if let Some(v) = get("LARP_SPATIAL_LOG").as_deref().and_then(flag) {
            c.log = v;
        }
        c
    }

    pub fn target_frames(&self) -> usize {
        let t = (RATE / 1000 * self.target_ms) as usize;
        t.max(self.frames as usize * 2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stereo_bed_is_front_pair() {
        assert_eq!(bed_types(0x6), vec![OBJ_FRONT_LEFT, OBJ_FRONT_RIGHT]);
        assert_eq!(bed_types(OBJ_BED_MASK).len(), 17);
        assert_eq!(bed_types(0), Vec::<u32>::new());
    }

    #[test]
    fn downmix_places_channels() {
        let mut out = vec![[0.0f32; 2]; 4];
        let src = [1.0f32; 4];
        mix_object(&mut out, &src, bed_gains(OBJ_FRONT_LEFT, 1.0), 1.0);
        assert_eq!(out[0], [1.0, 0.0]);
        mix_object(&mut out, &src, bed_gains(OBJ_FRONT_RIGHT, 1.0), 0.5);
        assert_eq!(out[3], [1.0, 0.5]);
        mix_object(&mut out, &src, bed_gains(OBJ_FRONT_CENTER, 1.0), 1.0);
        assert!((out[1][0] - (1.0 + SQRT_HALF)).abs() < 1e-6);
        assert_eq!(bed_gains(OBJ_LOW_FREQUENCY, 0.25), (0.25, 0.25));
        assert_eq!(bed_gains(OBJ_BACK_CENTER, 1.0), (0.5, 0.5));
    }

    #[test]
    fn soft_clip_is_bounded_and_monotonic() {
        assert_eq!(soft_clip(0.5), 0.5);
        assert_eq!(soft_clip(-0.8), -0.8);
        let mut last = 0.0;
        for i in 0..2000 {
            let y = soft_clip(i as f32 * 0.01);
            assert!(y >= last && y < 1.0001);
            last = y;
        }
        assert!(soft_clip(100.0) < 1.0);
        assert_eq!(soft_clip(-3.0), -soft_clip(3.0));
    }

    fn rms_gain_db(f: &mut Biquad, hz: f32) -> f32 {
        let n = 48_000;
        let mut buf: Vec<[f32; 2]> = (0..n)
            .map(|i| {
                let v = (2.0 * std::f32::consts::PI * hz * i as f32 / RATE as f32).sin() * 0.1;
                [v, v]
            })
            .collect();
        f.process(&mut buf);
        let tail = &buf[n / 2..];
        let e: f32 = tail.iter().map(|x| x[0] * x[0]).sum::<f32>() / tail.len() as f32;
        let r: f32 = 0.1 / std::f32::consts::SQRT_2;
        20.0 * (e.sqrt() / r).log10()
    }

    #[test]
    fn low_shelf_boosts_bass_and_leaves_treble() {
        let mut f = Biquad::low_shelf(RATE as f32, 150.0, 9.0);
        assert!(!f.is_identity());
        let low = rms_gain_db(&mut f, 40.0);
        let mut f = Biquad::low_shelf(RATE as f32, 150.0, 9.0);
        let high = rms_gain_db(&mut f, 8000.0);
        assert!((low - 9.0).abs() < 0.6, "low {low}");
        assert!(high.abs() < 0.3, "high {high}");
    }

    #[test]
    fn low_shelf_cut_and_off() {
        let mut f = Biquad::low_shelf(RATE as f32, 150.0, -6.0);
        assert!((rms_gain_db(&mut f, 40.0) + 6.0).abs() < 0.6);
        assert!(Biquad::low_shelf(RATE as f32, 150.0, 0.0).is_identity());
        assert!(Biquad::low_shelf(RATE as f32, 5.0, 6.0).is_identity());
    }

    #[test]
    fn ring_round_trip_wrap_and_overflow() {
        let r = StereoRing::new(8);
        assert_eq!(r.capacity(), 8);
        let a: Vec<[f32; 2]> = (0..6).map(|i| [i as f32, -(i as f32)]).collect();
        assert_eq!(r.push(&a), 6);
        assert_eq!(r.push(&a), 2);
        assert_eq!(r.len(), 8);
        let mut out = [[0.0; 2]; 4];
        assert_eq!(r.pop(&mut out), 4);
        assert_eq!(out[3], [3.0, -3.0]);
        assert_eq!(r.push(&a), 4);
        let mut all = [[0.0; 2]; 16];
        assert_eq!(r.pop(&mut all), 8);
        assert_eq!(all[0], [4.0, -4.0]);
        assert_eq!(all[2], [0.0, 0.0]);
        assert_eq!(all[3], [1.0, -1.0]);
        assert!(r.is_empty());
    }

    #[test]
    fn ring_flush_drops_pending() {
        let r = StereoRing::new(8);
        r.push(&[[1.0, 1.0]; 5]);
        r.request_flush();
        let mut out = [[9.0; 2]; 4];
        assert_eq!(r.pop(&mut out), 0);
        assert_eq!(r.push(&[[2.0, 2.0]; 2]), 2);
        assert_eq!(r.pop(&mut out), 2);
        assert_eq!(out[0], [2.0, 2.0]);
    }

    #[test]
    fn ring_threads_keep_order() {
        use std::sync::Arc;
        let r = Arc::new(StereoRing::new(256));
        let p = r.clone();
        let t = std::thread::spawn(move || {
            let mut n = 0u32;
            while n < 100_000 {
                let f = [[n as f32, 0.0]];
                if p.push(&f) == 1 {
                    n += 1;
                }
            }
        });
        let mut expect = 0u32;
        let mut buf = [[0.0f32; 2]; 64];
        while expect < 100_000 {
            let got = r.pop(&mut buf);
            for f in &buf[..got] {
                assert_eq!(f[0], expect as f32);
                expect += 1;
            }
        }
        t.join().unwrap();
    }

    #[test]
    fn activation_block_parses_like_the_title_builds_it() {
        let mut b = [0u8; 40];
        b[0..8].copy_from_slice(&0x1234_5678u64.to_le_bytes());
        b[8..12].copy_from_slice(&6u32.to_le_bytes());
        b[20..24].copy_from_slice(&6i32.to_le_bytes());
        b[24..32].copy_from_slice(&0xabcdu64.to_le_bytes());
        let a = parse_activation(VT_BLOB, &b).unwrap();
        assert_eq!(a.static_mask, 6);
        assert_eq!((a.min_dynamic, a.max_dynamic), (0, 0));
        assert_eq!(a.category, 6);
        assert_eq!(a.event, 0xabcd);
        assert_eq!(a.notify, 0);
        assert_eq!(a.format_ptr, 0x1234_5678);
        assert!(parse_activation(0x8, &b).is_err());
        assert!(parse_activation(VT_BLOB, &b[..39]).is_err());
    }

    #[test]
    fn object_format_is_float_mono_48k() {
        assert!(is_object_format(3, 1, 48_000, 32));
        assert!(!is_object_format(3, 2, 48_000, 32));
        assert!(!is_object_format(1, 1, 48_000, 16));
        assert!(!is_object_format(3, 1, 44_100, 32));
    }

    #[test]
    fn config_defaults_and_overrides() {
        let none = Config::from_lookup(|_| None);
        assert_eq!(none, Config::default());
        assert!(none.enabled);
        assert!(!Config::from_lookup(|k| (k == "LARP_SPATIAL_AUDIO").then(|| "0".to_string())).enabled);
        let c = Config::from_lookup(|k| match k {
            "LARP_SPATIAL_AUDIO" => Some("1".into()),
            "LARP_SPATIAL_BASS_DB" => Some("6.5".into()),
            "LARP_SPATIAL_BASS_HZ" => Some("999".into()),
            "LARP_SPATIAL_LFE_DB" => Some("0".into()),
            "LARP_SPATIAL_FRAMES" => Some("junk".into()),
            _ => None,
        });
        assert!(c.enabled);
        assert_eq!(c.bass_db, 6.5);
        assert_eq!(c.bass_hz, 150.0);
        assert!((c.lfe_gain - 1.0).abs() < 1e-6);
        assert_eq!(c.frames, 480);
        assert_eq!(c.target_frames(), 1440);
    }

    #[test]
    fn pacing_wakes_below_target_only() {
        assert!(wants_pass(0, 1440));
        assert!(wants_pass(1439, 1440));
        assert!(!wants_pass(1440, 1440));
    }
}
