//! Offline shader preparation. Scan large files in windows and send distinct
//! containers to workers as they are decoded. Only the scanner owns the hash set.
use std::collections::{HashSet, VecDeque};
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;
use larp_gpu::pipeline::MemoryLimit;
use larp_hle::modules::d3d12x;
use larp_shader::HwStage;
use larp_shader::emit::{self, host};

use super::{VertexStubs, check_pipeline, lock, open_host, worker_threads};

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum PrepareMode {
    /// Translate shaders without the additional D3D12 pipeline checks.
    Fast,
    /// Also warm compute and shaders from previously drawn graphics pipelines.
    Balanced,
    /// Request a host pipeline for every successfully translated shader.
    Full,
}

impl PrepareMode {
    fn wants_pipeline(self, stage: HwStage, drawn: bool) -> bool {
        match self {
            Self::Fast => false,
            Self::Balanced => matches!(stage, HwStage::Cs) || drawn,
            Self::Full => true,
        }
    }

    // Adapted from hodenbaer (6d68f383, #1430). A replacement can supply
    // the stage, and only a definitive negative should bypass the driver.
    fn check_resolved(
        self,
        stage: HwStage,
        drawn: bool,
        mesh_support: Option<bool>,
        check: impl FnOnce() -> bool,
    ) -> PipelineCheck {
        if !self.wants_pipeline(stage, drawn) {
            PipelineCheck::NotRequested
        } else if stage == HwStage::Ms && mesh_support == Some(false) {
            PipelineCheck::UnsupportedMesh
        } else {
            PipelineCheck::Attempted(check())
        }
    }
}

enum PipelineCheck {
    NotRequested,
    UnsupportedMesh,
    Attempted(bool),
}

const MAX_BYTES: usize = 256 << 20;
const LIMIT_INTERVAL: Duration = Duration::from_millis(250);
const SCAN_REPORT_INTERVAL: Duration = Duration::from_secs(2);
const PROGRESS_INTERVAL: Duration = Duration::from_secs(2);

fn byte_budget(slots: usize) -> usize {
    // Keep the queue small when pressure has throttled workers.
    if slots <= 2 {
        MAX_BYTES / 8
    } else {
        MAX_BYTES
    }
}

#[derive(Default)]
struct State {
    waiting: VecDeque<(Vec<u8>, blake3::Hash)>,
    // Includes containers being processed. Admit a single oversized item alone.
    bytes: usize,
    active: usize,
    limit: Option<(MemoryLimit, usize)>,
    closed: bool,
    aborted: bool,
}

#[derive(Default)]
struct Queue {
    state: Mutex<State>,
    ready: Condvar,
    space: Condvar,
    limit_changed: Condvar,
}

impl Queue {
    fn push(
        &self,
        bytes: Vec<u8>,
        hash: blake3::Hash,
        limit: impl FnMut() -> usize,
        on_wait: impl FnMut(),
    ) -> Result<()> {
        self.push_with(bytes, hash, limit, LIMIT_INTERVAL, on_wait)
    }

    fn push_with(
        &self,
        bytes: Vec<u8>,
        hash: blake3::Hash,
        mut limit: impl FnMut() -> usize,
        interval: Duration,
        mut on_wait: impl FnMut(),
    ) -> Result<()> {
        let size = bytes.capacity();
        let interval = interval.max(Duration::from_millis(1));
        let mut q = lock(&self.state);
        let mut next_wait = None;
        loop {
            if q.closed {
                anyhow::bail!("shader worker exited during discovery");
            }
            if q.bytes == 0 || size == 0 || size <= limit().saturating_sub(q.bytes) {
                break;
            }
            let now = Instant::now();
            let deadline = *next_wait.get_or_insert_with(|| now + interval);
            let remaining = deadline.saturating_duration_since(now);
            if remaining.is_zero() {
                drop(q);
                on_wait();
                next_wait = Some(Instant::now() + interval);
                q = lock(&self.state);
                continue;
            }
            q = self
                .space
                .wait_timeout(q, remaining)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        q.bytes += size;
        q.waiting.push_back((bytes, hash));
        self.ready.notify_one();
        Ok(())
    }

    fn take(&self, budget: &impl Fn() -> (usize, Option<MemoryLimit>)) -> Option<(Vec<u8>, blake3::Hash)> {
        let mut q = lock(&self.state);
        loop {
            if q.waiting.is_empty() {
                if q.closed {
                    return None;
                }
                q = self.ready.wait(q).unwrap_or_else(|e| e.into_inner());
                continue;
            }
            let (slots, reason) = budget();
            let limit = reason.map(|why| (why, slots));
            if q.limit != limit {
                q.limit = limit;
                self.limit_changed.notify_one();
            }
            if q.active < slots.max(1) {
                break;
            }
            // Adapted from hodenbaer #1201. Discovery can be blocked on
            // bytes while active workers are in the driver. Memory can
            // recover without a queue event, even after discovery ends.
            q = self
                .ready
                .wait_timeout(q, LIMIT_INTERVAL)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        let bytes = q.waiting.pop_front()?;
        q.active += 1;
        Some(bytes)
    }

    // A stalled driver can keep every active worker from reporting progress.
    // Share the limit listener, but keep a separate deadline so limit changes
    // cannot starve slow batches. Never call either sink under the queue lock.
    fn report_status(
        &self,
        interval: Duration,
        mut report: impl FnMut(String),
        mut progress: impl FnMut(),
    ) {
        let mut reported = None;
        let mut next_limit = Instant::now();
        let mut next_progress = next_limit + interval;
        let mut q = lock(&self.state);
        loop {
            let now = Instant::now();
            let drained = q.closed && q.waiting.is_empty();
            if q.limit != reported && (drained || now >= next_limit) {
                let limit = q.limit;
                drop(q);
                reported = limit;
                report(match limit {
                    Some((MemoryLimit::Commit, n)) => format!("COMPILE_LIMIT commit {n}"),
                    Some((MemoryLimit::Ram, n)) => format!("COMPILE_LIMIT ram {n}"),
                    None => "COMPILE_LIMIT none 0".into(),
                });
                next_limit = Instant::now() + LIMIT_INTERVAL;
                q = lock(&self.state);
                continue;
            }
            // Admission ends before the last driver calls return. A panicking
            // worker can skip finish(), leaving an outstanding active count.
            if q.aborted || (drained && q.active == 0) {
                return;
            }
            if now >= next_progress {
                if q.closed {
                    drop(q);
                    progress();
                    q = lock(&self.state);
                }
                next_progress = Instant::now() + interval;
                continue;
            }
            let deadline = if q.limit == reported {
                next_progress
            } else {
                next_progress.min(next_limit)
            };
            q = self.limit_changed
                .wait_timeout(q, deadline.saturating_duration_since(now))
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    fn finish(&self, size: usize) {
        let mut q = lock(&self.state);
        q.bytes -= size;
        q.active -= 1;
        if q.closed && q.active == 0 && q.waiting.is_empty() {
            self.limit_changed.notify_one();
        }
        self.space.notify_one();
        // Another worker may have been held back by a low commit limit.
        self.ready.notify_one();
    }
}

// Close on EOF and on unwinding either side. A failed worker must not leave
// discovery blocked on the byte budget, or peers waiting for an active slot.
struct Close<'a>(&'a Queue);

impl Drop for Close<'_> {
    fn drop(&mut self) {
        let mut q = lock(&self.0.state);
        q.closed = true;
        if std::thread::panicking() {
            q.aborted = true;
            q.waiting.clear();
        }
        self.0.ready.notify_all();
        self.0.space.notify_all();
        self.0.limit_changed.notify_one();
    }
}

#[derive(Default)]
struct Stats {
    done: usize,
    skipped: usize,
    skipped_reasons: super::Skipped,
    pipelines: usize,
    failed_pipelines: usize,
    unsupported_mesh: usize,
    shader_time: Duration,
    pipeline_time: Duration,
    total: Option<usize>,
    last_reported: Option<usize>,
}

impl Stats {
    // Fast mode, policy exclusions and failed translations never attempt a
    // pipeline. A driver rejection does not undo a successful translation.
    fn record(&mut self, failure: Option<(&str, blake3::Hash)>, check: PipelineCheck) {
        self.done += 1;
        if let Some((error, hash)) = failure {
            self.skipped += 1;
            self.skipped_reasons.add(error, hash);
        }
        match check {
            PipelineCheck::Attempted(true) => self.pipelines += 1,
            PipelineCheck::Attempted(false) => self.failed_pipelines += 1,
            PipelineCheck::UnsupportedMesh => self.unsupported_mesh += 1,
            PipelineCheck::NotRequested => {}
        }
    }

    fn report_completion(&mut self, emit: impl FnOnce(String)) {
        if self.done.is_multiple_of(64) || self.total == Some(self.done) {
            self.report(emit);
        }
    }

    // The total is exact only at EOF. Serialize progress with completions so
    // delayed workers cannot move the launcher's counter backwards.
    fn report(&mut self, emit: impl FnOnce(String)) {
        if let Some(total) = self.total
            && self.last_reported != Some(self.done)
        {
            emit(format!("PROGRESS {}/{total}", self.done));
            self.last_reported = Some(self.done);
        }
    }
}

fn print_status(line: String) {
    println!("{line}");
    let _ = std::io::stdout().flush();
}

struct ScanReporter<F> {
    last: Option<(usize, usize, usize)>,
    emit: F,
}

impl<F: FnMut(String)> ScanReporter<F> {
    fn new(emit: F) -> Self {
        Self { last: None, emit }
    }

    fn report(&mut self, files: usize, unique: usize, processed: usize) {
        let counts = (files, unique, processed);
        if self.last == Some(counts) {
            return;
        }
        self.last = Some(counts);
        (self.emit)(format!(
            "containers   scanning for shaders (files scanned: {files}, unique shaders: {unique}, processed: {processed})"
        ));
    }
}

// An inaccessible game file is skippable. Running out of memory means
// preparation is incomplete and must surface to the launcher.
fn check_read(path: &std::path::Path, result: std::io::Result<()>) -> Result<()> {
    if let Err(error) = result
        && error.kind() == std::io::ErrorKind::OutOfMemory
    {
        return Err(anyhow::Error::new(error)
            .context(format!("out of memory scanning shaders in {}", path.display())));
    }
    Ok(())
}

fn scan(
    paths: &[PathBuf],
    submit: impl FnMut(Vec<u8>, blake3::Hash, &mut dyn FnMut()) -> Result<()>,
    report: impl FnMut(usize, usize),
) -> Result<(usize, Duration)> {
    scan_with_interval(paths, SCAN_REPORT_INTERVAL, submit, report)
}

fn scan_with_interval(
    paths: &[PathBuf],
    report_interval: Duration,
    mut submit: impl FnMut(Vec<u8>, blake3::Hash, &mut dyn FnMut()) -> Result<()>,
    mut report: impl FnMut(usize, usize),
) -> Result<(usize, Duration)> {
    let mut hashing = Duration::ZERO;
    let mut seen = HashSet::new();
    let mut last = Instant::now();
    let mut scanner = super::discovery::Scanner::default();
    for (i, entry) in super::input_files(paths).enumerate() {
        let files = i + 1;
        let mut tick = |unique| {
            if last.elapsed() >= report_interval {
                report(files, unique);
                last = Instant::now();
            }
        };
        // Keep skipping unreadable files. A stopped worker queue, however,
        // must interrupt this file and propagate its original error.
        let mut submitted = Ok(());
        let read = scanner.visit(entry.path(), |bytes| {
            let before = Instant::now();
            let hash = blake3::hash(&bytes);
            let fresh = seen.insert(hash);
            hashing += before.elapsed();
            let unique = seen.len();
            if fresh {
                let mut on_wait = || tick(unique);
                submitted = submit(bytes.into_owned(), hash, &mut on_wait);
                if submitted.is_err() {
                    return false;
                }
            }
            tick(unique);
            true
        });
        submitted?;
        check_read(entry.path(), read)?;
        tick(seen.len());
    }
    Ok((seen.len(), hashing))
}

/// Resolve the same profile as run.rs without mounting the title, creating
/// storage or touching saves. Standalone archive scans use the configured title.
fn settings_path(cfg: &larp_core::Config, paths: &[PathBuf]) -> PathBuf {
    let dir = match paths {
        [path] if path.is_dir() => Some(path),
        _ => cfg.game_dir.as_ref(),
    };
    let manifest = dir
        .and_then(|dir| std::fs::read_to_string(dir.join("MicrosoftGame.config")).ok())
        .unwrap_or_default();
    let mut title = larp_hle::runtime::Title::from_manifest(&manifest);
    title.storage = cfg.data_dir.join(format!("{:08X}/storage", title.id));
    title.settings_file()
}

fn preparation_device<H>(
    mode: PrepareMode,
    prepare_cache: impl FnOnce() -> Result<(), &'static str>,
    make_device: impl FnOnce() -> Result<H, String>,
) -> Result<Option<H>> {
    let pipelines = mode != PrepareMode::Fast;
    if !pipelines {
        // Only pipeline validation supports WARP. Never warm Fast's cache
        // with fallback settings after an unsuccessful hardware probe.
        prepare_cache().map_err(anyhow::Error::msg)?;
    }
    open_host(pipelines, make_device)
}

pub fn prepare_shaders(paths: Vec<PathBuf>, mode: PrepareMode, jobs: Option<usize>) -> Result<()> {
    let failures_before = larp_gpu::shader_cache::store_failures();
    let pipelines = mode != PrepareMode::Fast;
    let paths = crate::default_paths(paths)?;
    let cfg = larp_core::Config::load()?;
    larp_hle::settings::prepare_screen_effects(&settings_path(&cfg, &paths));
    let cache_dir = cfg.cache_subdir("shaders")?;
    d3d12x::use_shader_cache(cache_dir.clone());
    d3d12x::shader_replace::open().map_err(anyhow::Error::msg)?;
    let device = preparation_device(mode, d3d12x::prepare_host_for_cache, larp_gpu::shader_cache::pipeline_host)?
        .map(|h| (h, host::stub_ps()));
    let mesh_support = device
        .as_ref()
        .and_then(|(h, _)| larp_gpu::mesh_shader_support(&h.device));
    #[cfg(feature = "diagnostics")]
    if pipelines {
        tracing::debug!(?mesh_support, "shader preparation: selected device validation capability");
    }

    println!("cache_dir    {}", cache_dir.display());
    println!(
        "host         wave32={} view_heap_limit={} view_title_limit={}",
        larp_shader::emit::host_uses_wave32(),
        larp_shader::emit::view_heap_limit(),
        larp_shader::emit::view_title_limit()
    );
    println!("containers   scanning for shaders");
    let _ = std::io::stdout().flush();

    let logical = std::thread::available_parallelism().map_or(4, |n| n.get());
    // This pool starts before discovery, so unlike a batch it cannot cap
    // an excessive --jobs value by the number of containers in advance.
    let amd = emit::host_is_amd();
    let threads = worker_threads(jobs, logical, pipelines, amd, |n| n).min(logical.max(24));
    let slots = || larp_gpu::pipeline::compile_budget(threads);
    let queue = Queue::default();
    let stats = Mutex::new(Stats::default());
    // A failed stub pair does not identify a failing gameplay pipeline.
    // Keep a small sample of actual check errors, even on software devices
    // that bypass the native compiler guard.
    #[cfg(feature = "diagnostics")]
    let rejection_samples = std::sync::atomic::AtomicUsize::new(0);
    let start = Instant::now();
    let drawn = if mode == PrepareMode::Balanced {
        larp_gpu::pipeline::drawn_shaders_to_prepare()
    } else {
        HashSet::new()
    };
    let history = start.elapsed();
    let mut blocked = Duration::ZERO;
    let ((total, hashing), discovery) = std::thread::scope(|scope| -> Result<_> {
        let _producer = Close(&queue);
        std::thread::Builder::new().name("larp-prepare-limits".into()).spawn_scoped(scope, || {
            queue.report_status(PROGRESS_INTERVAL, print_status, || lock(&stats).report(print_status));
        })?;
        super::spawn_workers(scope, threads, || {
            let _worker = Close(&queue);
            let mut stubs = VertexStubs::default();
            while let Some((bytes, hash)) = queue.take(&slots) {
                let size = bytes.capacity();
                let before = Instant::now();
                let mut shader = d3d12x::warm_container(&bytes);
                let shader_time = before.elapsed();
                let mut pipeline_time = Duration::ZERO;
                let mut check = PipelineCheck::NotRequested;
                if let Some(device) = &device {
                    let before = Instant::now();
                    let hex = hash.to_hex();
                    let name = &hex[..16];
                    let used = !drawn.is_empty() && drawn.contains(name);
                    // An untranslated program can still have a replacement with
                    // its own interface. Only then do we learn its stage here.
                    if (!amd || !larp_gpu::pipeline::left_out_on_amd(name))
                        && shader.as_ref().map_or(true, |s| mode.wants_pipeline(s.stage, used))
                    {
                        shader = larp_gpu::pipeline::shader_for_preparation(&bytes, name, shader);
                        if let Ok(s) = &shader {
                            check = mode.check_resolved(s.stage, used, mesh_support, || {
                                let result = check_pipeline(device, name, s, &mut stubs);
                                #[cfg(feature = "diagnostics")]
                                if let Err(error) = &result
                                    && rejection_samples.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 4
                                {
                                    tracing::debug!(container = name, stage = ?s.stage, %error, "shader preparation: pipeline check failed");
                                }
                                result.is_ok()
                            });
                        }
                    }
                    pipeline_time = before.elapsed();
                }
                drop(bytes);
                queue.finish(size);
                let mut s = lock(&stats);
                s.record(shader.as_ref().err().map(|why| (why.as_str(), hash)), check);
                s.shader_time += shader_time;
                s.pipeline_time += pipeline_time;
                s.report_completion(print_status);
            }
        })?;
        let mut reporter = ScanReporter::new(print_status);
        let counts = scan(
            &paths,
            |bytes, hash, on_wait| {
                let before = Instant::now();
                queue.push(bytes, hash, || byte_budget(slots().0), on_wait)?;
                blocked += before.elapsed();
                Ok(())
            },
            |files, unique| reporter.report(files, unique, lock(&stats).done),
        )?;
        let mut s = lock(&stats);
        s.total = Some(counts.0);
        s.report(print_status);
        Ok((counts, start.elapsed().saturating_sub(blocked + history)))
    })?;

    if total == 0 {
        println!("prepared     0/0 shaders (no shader containers found)");
        return Ok(());
    }
    let s = stats.into_inner().unwrap();
    if s.unsupported_mesh != 0 {
        eprintln!(
            "Shader preparation: {} mesh pipeline checks unsupported on this device.",
            s.unsupported_mesh,
        );
    }
    if s.failed_pipelines != 0 {
        eprintln!(
            "Shader preparation: {} pipeline checks failed. These pipelines may need to compile during play.",
            s.failed_pipelines,
        );
    }
    let (hits, misses) = d3d12x::shader_cache_stats();
    println!(
        "timing       wall_ms={} scan_ms={} dedup_ms={} enqueue_ms={} shader_worker_ms={} pipeline_worker_ms={} workers={threads} mode={mode:?} history_ms={}",
        start.elapsed().as_millis(),
        discovery.as_millis(),
        hashing.as_millis(),
        blocked.as_millis(),
        s.shader_time.as_millis(),
        s.pipeline_time.as_millis(),
        history.as_millis(),
    );
    println!(
        "prepared     {}/{total} shaders ({hits} cached, {misses} newly translated, {} pipelines, {} skipped)",
        s.done - s.skipped,
        s.pipelines,
        s.skipped,
    );
    for line in s.skipped_reasons.lines() {
        println!("{line}");
    }
    // A usable shader in this process is not a warm entry for the next
    // launch. Finish all work and preserve the summary before failing.
    let failures = larp_gpu::shader_cache::store_failures().saturating_sub(failures_before);
    check_cache_writes(failures)
}

fn check_cache_writes(failures: u64) -> Result<()> {
    if failures != 0 {
        eprintln!("Shader preparation: {failures} shader cache errors.");
        anyhow::bail!(
            "Shader preparation incomplete. Check free space and write access in the cache folder, then retry."
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_requires_hardware_settings_without_creating_a_pipeline_device() {
        let unused = || -> Result<(), String> { panic!("Fast requested pipeline validation") };
        let message = "VODKA could not initialize Direct3D 12 (0x80004005).";
        let error = preparation_device(PrepareMode::Fast, || Err(message), unused).unwrap_err();
        assert_eq!(error.to_string(), message);
        assert_eq!(preparation_device(PrepareMode::Fast, || Ok(()), unused).unwrap(), None);
        for mode in [PrepareMode::Balanced, PrepareMode::Full] {
            let no_probe = || panic!("pipeline validation must select its own device");
            assert_eq!(preparation_device(mode, no_probe, || Ok(42)).unwrap(), Some(42));
            let error = preparation_device::<()>(mode, no_probe, || Err(message.into())).unwrap_err();
            assert_eq!(error.to_string(), message);
        }
    }

    #[test]
    fn usable_translations_do_not_hide_cache_write_failures() {
        check_cache_writes(0).unwrap();
        for failures in [1, 12, u64::MAX] {
            assert!(check_cache_writes(failures).unwrap_err().to_string().contains("write access"));
        }
    }
    use larp_shader::Container;

    #[test]
    fn completion_reports_batches_and_non_batch_final_without_ticks() {
        let mut lines = Vec::new();
        let mut stats = Stats::default();
        for _ in 0..64 {
            stats.record(None, PipelineCheck::NotRequested);
            stats.report_completion(|line| lines.push(line));
        }
        assert!(lines.is_empty());
        stats.total = Some(129);
        stats.report(|line| lines.push(line));
        for _ in 64..129 {
            stats.record(None, PipelineCheck::NotRequested);
            stats.report_completion(|line| lines.push(line));
        }
        assert_eq!(lines, ["PROGRESS 64/129", "PROGRESS 128/129", "PROGRESS 129/129"]);
    }

    #[test]
    fn eof_between_finish_and_record_still_reports_the_final_count() {
        let queue = Queue::default();
        let mut stats = Stats::default();
        let mut lines = Vec::new();
        let mut emit = |line| lines.push(line);
        queue.push(vec![1], blake3::hash(&[1]), || 8, || {}).unwrap();
        let (job, _) = queue.take(&|| (1, None)).unwrap();
        queue.finish(job.capacity());

        // The listener can exit before the last worker acquires the stats lock.
        stats.total = Some(1);
        stats.report(&mut emit);
        drop(Close(&queue));
        queue.report_status(PROGRESS_INTERVAL, |_| unreachable!(), || unreachable!());
        stats.record(None, PipelineCheck::NotRequested);
        stats.report_completion(emit);
        assert_eq!(lines, ["PROGRESS 0/1", "PROGRESS 1/1"]);
    }

    #[test]
    fn producer_error_drains_active_work_without_reporting_a_partial_total() {
        use std::sync::mpsc::channel;

        let queue = Queue::default();
        let stats = Mutex::new(Stats::default());
        let lines = Mutex::new(Vec::new());
        let emit = |line| lock(&lines).push(line);
        queue.push(vec![1], blake3::hash(&[1]), || 8, || {}).unwrap();
        let (job, _) = queue.take(&|| (1, None)).unwrap();
        let end_scan = || -> Result<()> {
            let _producer = Close(&queue);
            check_read("fixture.rpf".as_ref(), Err(std::io::ErrorKind::OutOfMemory.into()))?;
            lock(&stats).total = Some(1);
            Ok(())
        };
        assert!(end_scan().is_err());

        std::thread::scope(|scope| {
            let (tx, rx) = channel();
            let (q, s) = (&queue, &stats);
            scope.spawn(move || {
                q.report_status(Duration::from_millis(10), |_| unreachable!(), || {
                    lock(s).report(emit);
                    let _ = tx.send(());
                });
            });
            let tick = rx.recv_timeout(Duration::from_secs(3));
            queue.finish(job.capacity());
            let mut s = lock(&stats);
            s.record(None, PipelineCheck::NotRequested);
            s.report_completion(emit);
            tick.unwrap();
        });
        assert!(lock(&lines).is_empty());
    }

    #[test]
    fn slow_tail_reports_between_batches_without_repeating_the_final_count() {
        use std::sync::mpsc::channel;

        let queue = Queue::default();
        let stats = Mutex::new(Stats::default());
        let lines = Mutex::new(Vec::new());
        let emit = |line| lock(&lines).push(line);
        let complete = |size| {
            queue.finish(size);
            let mut s = lock(&stats);
            s.record(None, PipelineCheck::Attempted(true));
            s.report_completion(emit);
        };
        for n in 0..128u8 {
            queue.push(vec![n], blake3::hash(&[n]), || 1024, || {}).unwrap();
        }
        {
            let mut s = lock(&stats);
            s.total = Some(128);
            s.report(emit);
        }
        drop(Close(&queue));
        for _ in 0..127 {
            let (job, _) = queue.take(&|| (1, None)).unwrap();
            complete(job.capacity());
        }
        let (last, _) = queue.take(&|| (1, None)).unwrap();
        assert_eq!(*lock(&lines), ["PROGRESS 0/128", "PROGRESS 64/128"]);

        let timeout = Duration::from_secs(3);
        let before_final = std::thread::scope(|scope| {
            let (tx, rx) = channel();
            let (release, resume) = channel();
            let (q, s) = (&queue, &stats);
            scope.spawn(move || {
                let mut ticks = 0;
                q.report_status(Duration::from_millis(10), |_| unreachable!(), || {
                    ticks += 1;
                    if ticks == 3 {
                        // Let the worker publish 128 before this late tick reads stats.
                        let _ = tx.send(());
                        let _ = resume.recv_timeout(timeout);
                    }
                    lock(s).report(emit);
                });
            });
            let observed = rx.recv_timeout(timeout);
            let snapshot = lock(&lines).clone();
            // Drain even on timeout, before asserting on the listener.
            complete(last.capacity());
            drop(Close(&queue));
            let _ = release.send(());
            observed.unwrap();
            snapshot
        });
        assert_eq!(before_final, ["PROGRESS 0/128", "PROGRESS 64/128", "PROGRESS 127/128"]);
        assert_eq!(*lock(&lines), [
            "PROGRESS 0/128", "PROGRESS 64/128", "PROGRESS 127/128", "PROGRESS 128/128",
        ]);
    }

    #[test]
    fn worker_unwind_wakes_listener_with_an_unfinished_job() {
        use std::sync::mpsc::channel;

        let queue = Queue::default();
        queue.push(vec![1], blake3::hash(&[1]), || 8, || {}).unwrap();
        let (job, _) = queue.take(&|| (1, Some(MemoryLimit::Commit))).unwrap();
        drop(Close(&queue));
        let timeout = Duration::from_secs(3);
        std::thread::scope(|scope| {
            let (limit_tx, limit_rx) = channel();
            let (done_tx, done_rx) = channel();
            let q = &queue;
            scope.spawn(move || {
                q.report_status(Duration::from_secs(30), |line| limit_tx.send(line).unwrap(), || {});
                let _ = done_tx.send(());
            });
            let limit = limit_rx.recv_timeout(timeout);
            let worker = scope.spawn(|| {
                let _worker = Close(&queue);
                panic!("synthetic failure before finish");
            });
            let panicked = worker.join().is_err();
            let result = done_rx.recv_timeout(timeout);
            if result.is_err() {
                // Rescue a listener that incorrectly waits for active to reach zero.
                queue.finish(job.capacity());
                drop(Close(&queue));
            }
            assert!(panicked);
            assert_eq!(limit.unwrap(), "COMPILE_LIMIT commit 1");
            result.unwrap();
        });
    }

    #[test]
    fn compile_limit_reports_changes_without_any_completion() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::mpsc::channel;

        let queue = Queue::default();
        for n in [1, 2, 3] {
            queue.push(vec![n], blake3::hash(&[n]), || 3, || {}).unwrap();
        }
        // Two calls stuck in the driver, one waiting for a slot after EOF.
        let first = queue.take(&|| (3, None)).unwrap();
        let second = queue.take(&|| (3, None)).unwrap();
        drop(Close(&queue));
        let phase = AtomicUsize::new(0);
        let (tx, rx) = channel();
        std::thread::scope(|scope| {
            scope.spawn(|| queue.report_status(PROGRESS_INTERVAL, |line| tx.send(line).unwrap(), || {}));
            let last = scope.spawn(|| {
                let _worker = Close(&queue);
                queue.take(&|| match phase.load(Ordering::Acquire) {
                    0 => (2, Some(MemoryLimit::Commit)),
                    1 => (2, Some(MemoryLimit::Ram)),
                    2 => (1, Some(MemoryLimit::Ram)),
                    _ => (3, None),
                }).unwrap()
            });
            let mut messages = Vec::new();
            for next in 1..=4 {
                messages.push(rx.recv_timeout(Duration::from_secs(3)));
                phase.store(next, Ordering::Release);
            }
            // Always release blocked workers before checking the result.
            queue.finish(first.0.capacity());
            queue.finish(second.0.capacity());
            let job = last.join().unwrap();
            queue.finish(job.0.capacity());
            assert_eq!(job.0, [3]);
            let lines: Vec<_> = messages.into_iter().map(|message| message.unwrap()).collect();
            assert_eq!(lines, [
                "COMPILE_LIMIT commit 2", "COMPILE_LIMIT ram 2", "COMPILE_LIMIT ram 1", "COMPILE_LIMIT none 0",
            ]);
        });
        assert!(rx.try_recv().is_err());
        assert_eq!(lock(&queue.state).active, 0);
    }

    #[test]
    fn preparation_resolves_the_game_profile_without_creating_it() -> std::io::Result<()> {
        let nonce = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("vodka-prep-{}-{nonce}", std::process::id()));
        std::fs::create_dir(&dir)?;
        let cfg = larp_core::Config {
            game_dir: Some(dir.clone()),
            data_dir: dir.join("data"),
            ..Default::default()
        };
        let manifest = dir.join("MicrosoftGame.config");
        std::fs::write(&manifest, "<Game><TitleId>00ab4321</TitleId></Game>")?;
        let expected = cfg.data_dir.join("00AB4321/settings.ini");
        assert_eq!(settings_path(&cfg, std::slice::from_ref(&dir)), expected);
        assert_eq!(settings_path(&cfg, &[dir.join("archive.rpf")]), expected);
        std::fs::remove_file(manifest)?;
        assert_eq!(settings_path(&cfg, &[]), cfg.data_dir.join("00000000/settings.ini"));
        assert!(!cfg.data_dir.exists());
        std::fs::remove_dir(dir)
    }

    #[test]
    fn pipeline_counts_separate_failures_from_skips() {
        use PipelineCheck::*;
        let mut s = Stats::default();
        for check in [NotRequested, Attempted(false), Attempted(true), UnsupportedMesh, Attempted(true)] {
            s.record(None, check);
        }
        assert_eq!((s.pipelines, s.failed_pipelines, s.skipped), (2, 1, 0));
        assert_eq!((s.done, s.unsupported_mesh), (5, 1));
    }

    #[test]
    fn unsupported_mesh_is_prepared_but_failed_translation_is_skipped() {
        let mut s = Stats::default();
        let check = PrepareMode::Full.check_resolved(HwStage::Ms, false, Some(false), || unreachable!());
        s.record(None, check);
        s.record(Some(("bad shader", blake3::hash(b"bad"))), PipelineCheck::NotRequested);
        assert!(s.skipped_reasons.lines()[0].starts_with("skipped      1 x bad shader ("));
        assert_eq!((s.done, s.done - s.skipped, s.skipped), (2, 1, 1));
        assert_eq!((s.unsupported_mesh, s.pipelines, s.failed_pipelines), (1, 0, 0));
    }

    #[test]
    fn supported_or_unknown_mesh_and_non_mesh_stages_still_reach_the_driver() {
        let mut s = Stats::default();
        for stage in [HwStage::Cs, HwStage::Ps, HwStage::Vs] {
            s.record(None, PrepareMode::Full.check_resolved(stage, false, Some(false), || true));
        }
        s.record(None, PrepareMode::Full.check_resolved(HwStage::Ms, false, Some(true), || true));
        s.record(None, PrepareMode::Full.check_resolved(HwStage::Ms, false, None, || false));
        assert_eq!((s.pipelines, s.failed_pipelines, s.unsupported_mesh, s.skipped), (4, 1, 0, 0));
    }

    #[test]
    fn resolved_replacement_stage_obeys_mode_before_mesh_support() {
        use PrepareMode::*;
        let check = |mode: PrepareMode, drawn| {
            mode.check_resolved(HwStage::Ms, drawn, Some(false), || unreachable!())
        };
        assert!(matches!(check(Fast, true), PipelineCheck::NotRequested));
        assert!(matches!(check(Balanced, false), PipelineCheck::NotRequested));
        assert!(matches!(check(Balanced, true), PipelineCheck::UnsupportedMesh));
        assert!(matches!(check(Full, false), PipelineCheck::UnsupportedMesh));
    }

    #[test]
    fn modes_select_only_the_requested_host_work() {
        use PrepareMode::*;
        assert!(!Fast.wants_pipeline(HwStage::Cs, true));
        assert!(Balanced.wants_pipeline(HwStage::Cs, false));
        assert!(Balanced.wants_pipeline(HwStage::Vs, true));
        assert!(!Balanced.wants_pipeline(HwStage::Vs, false));
        assert!(!Balanced.wants_pipeline(HwStage::Ms, false));
        assert!(Full.wants_pipeline(HwStage::Ms, false));
    }

    #[test]
    fn legacy_flags_and_mode_selection_are_unambiguous() {
        use clap::Parser;
        let parse = |args: &[&str]| {
            crate::Cli::try_parse_from(
                ["vodka", "prepare-shaders"]
                    .into_iter()
                    .chain(args.iter().copied()),
            )
        };
        assert!(parse(&[]).is_ok());
        assert!(parse(&["--pipelines"]).is_ok());
        for mode in ["fast", "balanced", "full"] {
            assert!(parse(&["--prepare-mode", mode, "--jobs", "8"]).is_ok());
        }
        assert!(parse(&["--prepare-mode", "unknown"]).is_err());
        assert!(parse(&["--prepare-mode", "fast", "--pipelines"]).is_err());
    }

    #[test]
    fn unreadable_files_are_skipped_but_allocation_failure_stops_preparation() {
        use std::io::{Error, ErrorKind};

        let path = std::path::Path::new("large.rpf");
        check_read(path, Err(Error::from(ErrorKind::PermissionDenied))).unwrap();
        let err = check_read(path, Err(Error::from(ErrorKind::OutOfMemory))).unwrap_err();
        assert!(err.to_string().contains("large.rpf"));
        assert_eq!(err.downcast_ref::<Error>().unwrap().kind(), ErrorKind::OutOfMemory);
    }

    #[test]
    fn scan_stops_at_the_first_rejected_job_for_small_and_windowed_files() -> std::io::Result<()> {
        let nonce = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("vodka-stop-{}-{nonce}", std::process::id()));
        for offset in [0, (1 << 20) - 2] {
            let mut data = vec![0; offset];
            for id in 1..=2 {
                let mut shader = [0u8; 32];
                shader[..4].copy_from_slice(b"DXBC");
                shader[4] = id;
                shader[24] = 32;
                data.extend(shader);
            }
            std::fs::write(&path, data)?;
            let mut ids = Vec::new();
            let result = scan(
                std::slice::from_ref(&path),
                |bytes, _, _| {
                    ids.push(bytes[4]);
                    anyhow::bail!("queue closed")
                },
                |_, _| {},
            );
            std::fs::remove_file(&path)?;
            assert_eq!(result.unwrap_err().to_string(), "queue closed");
            assert_eq!(ids, [1]);
        }
        Ok(())
    }

    #[test]
    fn scan_prioritizes_the_shader_archive_within_each_input_only() -> std::io::Result<()> {
        let nonce = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("vodka-order-{}-{nonce}", std::process::id()));
        let nested = root.join("data");
        std::fs::create_dir_all(&nested)?;
        let shader = |id| {
            let mut bytes = [0u8; 32];
            bytes[..4].copy_from_slice(b"DXBC");
            bytes[4] = id;
            bytes[24] = 32;
            bytes
        };
        let first = nested.join("explicit.bin");
        let extra = nested.join("other.bin");
        let archive = root.join("ShAdErS.RpF");
        std::fs::write(&first, shader(1))?;
        std::fs::write(&extra, [shader(2), shader(3)].concat())?;
        std::fs::write(&archive, shader(3))?;

        let mut ids = Vec::new();
        let (unique, _) = scan(
            &[first.clone(), root.clone()],
            |bytes, _, _| {
                ids.push(bytes[4]);
                Ok(())
            },
            |_, _| {},
        )
        .unwrap();
        std::fs::remove_file(first)?;
        std::fs::remove_file(extra)?;
        std::fs::remove_file(archive)?;
        std::fs::remove_dir(nested)?;
        std::fs::remove_dir(root)?;
        assert_eq!(unique, 3);
        assert_eq!(ids, [1, 3, 2]);
        Ok(())
    }

    #[test]
    fn scan_submits_each_distinct_container_once() -> std::io::Result<()> {
        let nonce = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("vodka-scan-{}-{nonce}", std::process::id()));
        std::fs::create_dir(&root)?;
        let mut shader = [0u8; 32];
        shader[..4].copy_from_slice(b"DXBC");
        shader[24] = 32;
        let first = root.join("first");
        let other = root.join("other");
        let copy = root.join("copy");
        std::fs::write(&first, shader)?;
        std::fs::write(&other, b"invalid DXBC")?;
        std::fs::write(&copy, [shader, shader].concat())?;

        let paths = [first.clone(), other.clone(), copy.clone()];
        let mut prepared = Vec::new();
        let (n, _) = scan(
            &paths,
            |bytes, _, _| {
                prepared.push(bytes);
                Ok(())
            },
            |_, _| {},
        )
        .unwrap();
        assert_eq!(n, 1);
        assert_eq!(prepared, [shader]);
        std::fs::remove_file(first)?;
        std::fs::remove_file(other)?;
        std::fs::remove_file(copy)?;
        std::fs::remove_dir(root)
    }

    #[test]
    fn scan_finds_packed_shaders_in_nested_files() -> std::io::Result<()> {
        let nonce = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let root =
            std::env::temp_dir().join(format!("vodka-packed-{}-{nonce}", std::process::id()));
        let dir = root.join("nested");
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("archive");
        // A raw deflate stream containing a 32-byte DXBC header with no parts.
        let archive = b"SGD5\x00\x32\x17\0\0\0\xe7\xdc\x0d\0\x17\0\0\0\x20\0\0\0\x73\x89\x70\x72\x66\xc0\x02\x14\xa0\x34\x00";
        std::fs::write(&path, archive)?;
        let paths = [root.clone()];
        let mut prepared = Vec::new();
        assert_eq!(
            scan(
                &paths,
                |bytes, _, _| {
                    prepared.push(bytes);
                    Ok(())
                },
                |_, _| {}
            )
            .unwrap()
            .0,
            1
        );
        assert_eq!(prepared.len(), 1);
        assert_eq!(Container::parse(&prepared[0]).unwrap().size, 32);
        std::fs::remove_file(path)?;
        std::fs::remove_dir(dir)?;
        std::fs::remove_dir(root)
    }

    #[test]
    fn empty_scan_ends_immediately() {
        let (count, _) = scan(&[], |_, _, _| unreachable!(), |_, _| unreachable!()).unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn oversized_job_runs_alone_and_eof_drains_pending_work() {
        let q = Queue::default();
        std::thread::scope(|scope| {
            let _producer = Close(&q);
            scope.spawn(|| {
                let _worker = Close(&q);
                let mut sizes = Vec::new();
                while let Some((bytes, hash)) = q.take(&|| (1, None)) {
                    assert_eq!(hash, blake3::hash(&bytes));
                    sizes.push(bytes.len());
                    let s = lock(&q.state);
                    assert!(s.bytes <= 100 || (s.bytes == bytes.len() && s.waiting.is_empty()));
                    drop(s);
                    q.finish(bytes.len());
                }
                assert_eq!(sizes, [40, 40, 40, 10, 200, 5]);
            });
            for size in [40, 40, 40, 10, 200, 5] {
                let bytes = vec![0; size];
                let hash = blake3::hash(&bytes);
                q.push(bytes, hash, || 100, || {}).unwrap();
            }
        });
        assert_eq!(lock(&q.state).bytes, 0);
    }

    #[test]
    fn a_stopped_worker_releases_a_blocked_producer() {
        let q = Queue::default();
        q.push(vec![0; 32], blake3::hash(&[]), || 32, || {}).unwrap();
        std::thread::scope(|scope| {
            let blocked = scope.spawn(|| q.push(vec![0; 32], blake3::hash(&[]), || 32, || {}));
            drop(Close(&q));
            assert!(blocked.join().unwrap().is_err());
        });
    }

    #[test]
    fn a_throttled_worker_notices_more_memory_without_another_push_or_completion() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::mpsc::channel;

        let queue = Queue::default();
        for n in [1, 2] {
            queue.push(vec![n], blake3::hash(&[n]), || 2, || {}).unwrap();
        }
        let first = queue.take(&|| (1, Some(MemoryLimit::Commit))).unwrap();
        drop(Close(&queue)); // No more pushes or EOF notifications.
        let slots = AtomicUsize::new(1);
        let (checked_tx, checked_rx) = channel();
        let (taken_tx, taken_rx) = channel();
        std::thread::scope(|scope| {
            let queue = &queue;
            let slots = &slots;
            scope.spawn(move || {
                let job = queue
                    .take(&|| {
                        let n = slots.load(Ordering::Acquire);
                        if n == 1 {
                            let _ = checked_tx.send(());
                        }
                        (n, (n == 1).then_some(MemoryLimit::Commit))
                    })
                    .unwrap();
                queue.finish(job.0.capacity());
                let _ = taken_tx.send(job.0);
            });
            let checked = checked_rx.recv_timeout(Duration::from_secs(5));
            slots.store(2, Ordering::Release);
            let result = taken_rx.recv_timeout(Duration::from_secs(3));
            // Release even an indefinitely parked worker before asserting.
            queue.finish(first.0.capacity());
            checked.unwrap();
            assert_eq!(result.unwrap(), [2]);
        });
        let state = lock(&queue.state);
        assert_eq!((state.bytes, state.active, state.limit), (0, 0, None));
    }

    #[test]
    fn workers_drain_queue_when_memory_limits_change() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let q = Queue::default();
        let count = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            let _producer = Close(&q);
            for _ in 0..4 {
                scope.spawn(|| {
                    let _worker = Close(&q);
                    while let Some((bytes, _)) = q.take(&|| (count.load(Ordering::Relaxed) % 4, None)) {
                        count.fetch_add(1, Ordering::Relaxed);
                        q.finish(bytes.len());
                    }
                });
            }
            for _ in 0..1000 {
                q.push(vec![0; 8], blake3::hash(&[]), || 64, || {}).unwrap();
            }
        });
        assert_eq!(count.into_inner(), 1000);
    }

    fn dxbc_fixture(id: u8) -> [u8; 32] {
        let mut shader = [0u8; 32];
        shader[..4].copy_from_slice(b"DXBC");
        shader[4] = id;
        shader[24] = 32;
        shader
    }

    fn parse_scan_progress(line: &str) -> Option<(usize, usize, usize)> {
        let rest = line
            .strip_prefix("containers   scanning for shaders (files scanned: ")?
            .strip_suffix(')')?;
        let (files, rest) = rest.split_once(", unique shaders: ")?;
        let (unique, processed) = rest.split_once(", processed: ")?;
        Some((files.parse().ok()?, unique.parse().ok()?, processed.parse().ok()?))
    }

    #[test]
    fn blocked_push_reevaluates_byte_budget_without_notification_and_keeps_oversized_item() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::mpsc::channel;

        assert_eq!(byte_budget(1), MAX_BYTES / 8);
        assert_eq!(byte_budget(2), MAX_BYTES / 8);
        assert_eq!(byte_budget(3), MAX_BYTES);

        let queue = Queue::default();
        queue.push(vec![1; 64], blake3::hash(&[1]), || 128, || {}).unwrap();

        let limit = AtomicUsize::new(32);
        let (waited_tx, waited_rx) = channel();
        let (pushed_tx, pushed_rx) = channel();
        std::thread::scope(|scope| {
            let queue = &queue;
            let limit = &limit;
            scope.spawn(move || {
                let mut signaled = false;
                let result = queue.push_with(
                    vec![2; 16],
                    blake3::hash(&[2]),
                    || limit.load(Ordering::Acquire),
                    Duration::from_millis(10),
                    || {
                        if !signaled {
                            signaled = true;
                            let _ = waited_tx.send(());
                        }
                    },
                );
                let _ = pushed_tx.send(result);
            });
            let waited = waited_rx.recv_timeout(Duration::from_secs(3));
            let still_blocked = pushed_rx.try_recv().is_err();
            // Recover byte budget without completing any job or notifying space.
            limit.store(128, Ordering::Release);
            let pushed = pushed_rx.recv_timeout(Duration::from_secs(3));
            if waited.is_err() || pushed.is_err() {
                drop(Close(queue));
            }
            waited.unwrap();
            assert!(still_blocked);
            pushed.unwrap().unwrap();
        });
        assert_eq!(lock(&queue.state).bytes, 80);

        for expected in [64, 16] {
            let job = queue.take(&|| (2, None)).unwrap();
            assert_eq!(job.0.len(), expected);
            queue.finish(job.0.capacity());
        }
        assert_eq!(lock(&queue.state).bytes, 0);

        // An empty queue admits a single oversized item immediately without polling.
        let limit_calls = AtomicUsize::new(0);
        let wait_calls = AtomicUsize::new(0);
        queue
            .push_with(
                vec![3; 200],
                blake3::hash(&[3]),
                || {
                    limit_calls.fetch_add(1, Ordering::Relaxed);
                    32
                },
                Duration::from_secs(60),
                || {
                    wait_calls.fetch_add(1, Ordering::Relaxed);
                },
            )
            .unwrap();
        assert_eq!(limit_calls.load(Ordering::Relaxed), 0);
        assert_eq!(wait_calls.load(Ordering::Relaxed), 0);
        assert_eq!(lock(&queue.state).bytes, 200);
        let oversized = queue.take(&|| (1, None)).unwrap();
        assert_eq!(oversized.0.len(), 200);
        queue.finish(oversized.0.capacity());
        assert_eq!(lock(&queue.state).bytes, 0);
    }

    #[test]
    fn blocked_scan_reports_worker_progress_and_stops_at_eof() -> std::io::Result<()> {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::mpsc::{TryRecvError, channel};

        let nonce = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let path =
            std::env::temp_dir().join(format!("vodka-progress-{}-{nonce}", std::process::id()));
        let mut data = Vec::new();
        for id in 1..=4 {
            data.extend_from_slice(&dxbc_fixture(id));
        }
        std::fs::write(&path, data)?;

        let queue = Queue::default();
        let stats = Mutex::new(Stats::default());
        let saw_report_after_eof = AtomicBool::new(false);
        let (blocked_tx, blocked_rx) = channel();
        let (report_tx, report_rx) = channel();
        let mut lines = Vec::new();

        let (blocked, saw_first, saw_second, total_before_eof, disconnected, scan_result) =
            std::thread::scope(|scope| {
                let queue = &queue;
                let stats = &stats;
                let saw_report_after_eof = &saw_report_after_eof;
                let path = &path;
                let scanner = scope.spawn(move || {
                    let mut submitted = 0usize;
                    let mut signaled = false;
                    let mut reporter = ScanReporter::new(|line| {
                        let _ = report_tx.send(line);
                    });
                    let result = scan_with_interval(
                        std::slice::from_ref(path),
                        Duration::from_millis(10),
                        |bytes, hash, on_wait| {
                            submitted += 1;
                            let cap = if submitted < 4 { 1024 } else { 32 };
                            queue.push_with(
                                bytes,
                                hash,
                                || {
                                    if cap == 32 && !signaled {
                                        signaled = true;
                                        let _ = blocked_tx.send(());
                                    }
                                    cap
                                },
                                Duration::from_millis(10),
                                on_wait,
                            )
                        },
                        |files, unique| {
                            let s = lock(stats);
                            if s.total.is_some() {
                                saw_report_after_eof.store(true, Ordering::Release);
                            }
                            reporter.report(files, unique, s.done);
                        },
                    );
                    if let Ok((total, _)) = &result {
                        lock(stats).total = Some(*total);
                    }
                    drop(Close(queue));
                    result
                });

                let wait_for_processed = |want: usize, lines: &mut Vec<String>| -> bool {
                    let deadline = Instant::now() + Duration::from_secs(3);
                    while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
                        match report_rx.recv_timeout(remaining) {
                            Ok(line) => {
                                let matched = parse_scan_progress(&line) == Some((1, 4, want));
                                lines.push(line);
                                if matched {
                                    return true;
                                }
                            }
                            Err(_) => return false,
                        }
                    }
                    false
                };

                let blocked = blocked_rx.recv_timeout(Duration::from_secs(3));
                let mut saw_first = false;
                let mut saw_second = false;
                let mut total_before_eof = None;
                if blocked.is_ok() {
                    // Finish two jobs while the fourth stays blocked on the 32-byte cap.
                    let first = queue.take(&|| (4, None)).unwrap();
                    queue.finish(first.0.capacity());
                    lock(stats).done += 1;
                    saw_first = wait_for_processed(1, &mut lines);

                    let second = queue.take(&|| (4, None)).unwrap();
                    queue.finish(second.0.capacity());
                    lock(stats).done += 1;
                    saw_second = wait_for_processed(2, &mut lines);
                    total_before_eof = lock(stats).total;

                    // Draining the third item lets the fourth enter and scan reach EOF.
                    while let Some(job) = queue.take(&|| (4, None)) {
                        queue.finish(job.0.capacity());
                        lock(stats).done += 1;
                    }
                } else {
                    drop(Close(queue));
                }
                let scan_result = scanner.join().unwrap();
                while let Ok(line) = report_rx.try_recv() {
                    lines.push(line);
                }
                let disconnected = matches!(report_rx.try_recv(), Err(TryRecvError::Disconnected));
                (blocked, saw_first, saw_second, total_before_eof, disconnected, scan_result)
            });

        let _ = std::fs::remove_file(&path);
        blocked.unwrap();
        assert!(saw_first, "expected processed: 1 while push blocked; got {lines:?}");
        assert!(saw_second, "expected processed: 2 while push blocked; got {lines:?}");
        assert_eq!(total_before_eof, None);
        assert!(disconnected);
        assert!(!saw_report_after_eof.load(Ordering::Acquire));
        assert_eq!(scan_result.unwrap().0, 4);
        assert_eq!(lock(&stats).done, 4);
        assert_eq!(lock(&stats).total, Some(4));
        assert_eq!(lock(&queue.state).bytes, 0);

        let parsed: Vec<_> = lines
            .iter()
            .map(|line| parse_scan_progress(line).expect("launcher-compatible scan progress line"))
            .collect();
        assert!(!parsed.is_empty());
        for pair in parsed.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            assert!(a.0 <= b.0 && a.1 <= b.1 && a.2 <= b.2, "counters regressed: {parsed:?}");
            assert_ne!(a, b, "duplicate scan progress report: {parsed:?}");
        }
        assert!(parsed.iter().all(|&(_, unique, processed)| processed <= unique));
        Ok(())
    }

    #[test]
    fn blocked_scan_stops_reporting_on_worker_abort() -> std::io::Result<()> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::mpsc::channel;

        let nonce = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let path =
            std::env::temp_dir().join(format!("vodka-abort-{}-{nonce}", std::process::id()));
        let mut data = Vec::new();
        for id in 1..=3 {
            data.extend_from_slice(&dxbc_fixture(id));
        }
        std::fs::write(&path, data)?;

        let queue = Queue::default();
        let submitted = AtomicUsize::new(0);
        let (blocked_tx, blocked_rx) = channel();
        let reports = Mutex::new(Vec::new());

        let (blocked, before_abort, scan_result) = std::thread::scope(|scope| {
            let queue = &queue;
            let submitted = &submitted;
            let reports = &reports;
            let path = &path;
            let scanner = scope.spawn(move || {
                let mut signaled = false;
                let mut reporter = ScanReporter::new(|line| lock(reports).push(line));
                scan_with_interval(
                    std::slice::from_ref(path),
                    Duration::ZERO,
                    |bytes, hash, on_wait| {
                        let n = submitted.fetch_add(1, Ordering::AcqRel) + 1;
                        queue.push_with(
                            bytes,
                            hash,
                            || {
                                if n == 2 && !signaled {
                                    signaled = true;
                                    let _ = blocked_tx.send(());
                                }
                                32
                            },
                            Duration::from_secs(60),
                            on_wait,
                        )
                    },
                    |files, unique| reporter.report(files, unique, 0),
                )
            });

            let blocked = blocked_rx.recv_timeout(Duration::from_secs(3));
            let before_abort = lock(reports).len();
            // Simulate a failed worker closing the queue while the producer is blocked.
            drop(Close(queue));
            let scan_result = scanner.join().unwrap();
            (blocked, before_abort, scan_result)
        });

        let _ = std::fs::remove_file(&path);
        blocked.unwrap();
        assert_eq!(before_abort, 1);
        assert_eq!(
            scan_result.unwrap_err().to_string(),
            "shader worker exited during discovery"
        );
        assert_eq!(submitted.load(Ordering::Acquire), 2);
        assert_eq!(lock(&reports).len(), before_abort);
        Ok(())
    }
}
