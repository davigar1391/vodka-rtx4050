//! Offline shader preparation. Scan large files in windows and send distinct
//! containers to workers as they are decoded. Only the scanner owns the hash set.
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;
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
}

// Different containers can translate to the same offline pipeline. The device
// and pixel stub are fixed for this run, and the vertex stub is a function of
// the pixel DXIL. Include the other inputs to Host::root_signature_for as well.
fn pipeline_key(shader: &emit::HostShader) -> blake3::Hash {
    let mut key = blake3::Hasher::new();
    key.update(&[shader.stage as u8]);
    key.update(&shader.user_data_dwords().max(1).to_le_bytes());
    for data in [
        &shader.dxil,
        &shader.root_cbvs,
        &shader.root_srvs,
        &shader.root_uavs,
    ] {
        key.update(&data.len().to_le_bytes());
        key.update(data);
    }
    // Fixed-width records, in register order. Preserve the float bits.
    for sampler in &shader.static_samplers {
        let [u, v, w] = sampler.address;
        for word in [
            sampler.filter,
            u,
            v,
            w,
            sampler.mip_lod_bias.to_bits(),
            sampler.max_anisotropy,
            sampler.comparison,
            sampler.border,
            sampler.min_lod.to_bits(),
            sampler.max_lod.to_bits(),
        ] {
            key.update(&word.to_le_bytes());
        }
    }
    key.finalize()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Check {
    Made,
    Reused,
    Failed,
}

// Keep only a success flag per pipeline, scoped to this preparation. The map
// lock is released before waiting on a peer or entering the driver.
#[derive(Default)]
struct PipelineChecks(Mutex<HashMap<blake3::Hash, Arc<Mutex<bool>>>>);

impl PipelineChecks {
    fn run(&self, key: blake3::Hash, make: impl FnOnce() -> bool) -> Check {
        let entry = lock(&self.0).entry(key).or_default().clone();
        let mut ready = lock(&entry);
        if *ready {
            Check::Reused
        } else if make() {
            *ready = true;
            Check::Made
        } else {
            Check::Failed
        }
    }
}

const MAX_BYTES: usize = 256 << 20;

#[derive(Default)]
struct State {
    waiting: VecDeque<(Vec<u8>, bool)>,
    // Includes containers being processed. Admit a single oversized item alone.
    bytes: usize,
    active: usize,
    closed: bool,
}

#[derive(Default)]
struct Queue {
    state: Mutex<State>,
    ready: Condvar,
    space: Condvar,
}

impl Queue {
    fn push(&self, bytes: Vec<u8>, drawn: bool, limit: usize) -> Result<()> {
        let q = lock(&self.state);
        let mut q = self
            .space
            .wait_while(q, |q| {
                !q.closed && q.bytes != 0 && bytes.capacity() > limit.saturating_sub(q.bytes)
            })
            .unwrap_or_else(|e| e.into_inner());
        anyhow::ensure!(!q.closed, "shader worker exited during discovery");
        q.bytes += bytes.capacity();
        q.waiting.push_back((bytes, drawn));
        self.ready.notify_one();
        Ok(())
    }

    fn take(&self, slots: &impl Fn() -> usize) -> Option<(Vec<u8>, bool)> {
        let q = lock(&self.state);
        let mut q = self
            .ready
            .wait_while(q, |q| {
                if q.waiting.is_empty() {
                    !q.closed
                } else {
                    q.active >= slots().max(1)
                }
            })
            .unwrap_or_else(|e| e.into_inner());
        let bytes = q.waiting.pop_front()?;
        q.active += 1;
        Some(bytes)
    }

    fn finish(&self, size: usize) {
        let mut q = lock(&self.state);
        q.bytes -= size;
        q.active -= 1;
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
            q.waiting.clear();
        }
        self.0.ready.notify_all();
        self.0.space.notify_all();
    }
}

#[derive(Default)]
struct Stats {
    done: usize,
    skipped: usize,
    pipelines: usize,
    reused: usize,
    failed_pipelines: usize,
    shader_time: Duration,
    pipeline_time: Duration,
    total: Option<usize>,
}

impl Stats {
    // Fast mode, policy exclusions and failed translations never attempt a
    // pipeline. A driver rejection does not undo a successful translation.
    fn record_pipeline(&mut self, made: Option<Check>) {
        match made {
            Some(Check::Made) => self.pipelines += 1,
            Some(Check::Reused) => self.reused += 1,
            Some(Check::Failed) => self.failed_pipelines += 1,
            None => {}
        }
    }

    // The total is exact only at EOF. Serialize progress with completions so
    // delayed workers cannot move the launcher's counter backwards.
    fn report(&self) {
        if let Some(total) = self.total {
            println!("PROGRESS {}/{total}", self.done);
            let _ = std::io::stdout().flush();
        }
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
    mut submit: impl FnMut(Vec<u8>, blake3::Hash) -> Result<()>,
    mut report: impl FnMut(usize, usize),
) -> Result<(usize, Duration)> {
    let mut hashing = Duration::ZERO;
    let mut seen = HashSet::new();
    let mut last = Instant::now();
    for (i, entry) in super::input_files(paths).enumerate() {
        let mut tick = |unique| {
            if last.elapsed() >= Duration::from_secs(2) {
                report(i + 1, unique);
                last = Instant::now();
            }
        };
        // Keep skipping unreadable files. A stopped worker queue, however,
        // must interrupt this file and propagate its original error.
        let mut submitted = Ok(());
        let read = super::discovery::visit(entry.path(), |bytes| {
            let before = Instant::now();
            let hash = blake3::hash(&bytes);
            let fresh = seen.insert(hash);
            hashing += before.elapsed();
            if fresh {
                submitted = submit(bytes.into_owned(), hash);
            }
            tick(seen.len());
            submitted.is_ok()
        });
        submitted?;
        check_read(entry.path(), read)?;
        tick(seen.len());
    }
    Ok((seen.len(), hashing))
}

pub fn prepare_shaders(paths: Vec<PathBuf>, mode: PrepareMode, jobs: Option<usize>) -> Result<()> {
    let pipelines = mode != PrepareMode::Fast;
    let paths = crate::default_paths(paths)?;
    let cfg = larp_core::Config::load()?;
    let cache_dir = cfg.cache_subdir("shaders")?;
    d3d12x::use_shader_cache(cache_dir.clone());
    d3d12x::shader_replace::open().map_err(anyhow::Error::msg)?;
    if !pipelines {
        d3d12x::prepare_host_for_cache();
    }
    let device =
        open_host(pipelines, larp_gpu::shader_cache::pipeline_host)?.map(|h| (h, host::stub_ps()));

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
    let slots = || larp_gpu::pipeline::compile_slots(threads);
    let queue = Queue::default();
    let stats = Mutex::new(Stats::default());
    let checks = PipelineChecks::default();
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
        super::spawn_workers(scope, threads, || {
            let _worker = Close(&queue);
            let mut stubs = VertexStubs::default();
            while let Some((bytes, used)) = queue.take(&slots) {
                let size = bytes.capacity();
                let before = Instant::now();
                let shader = d3d12x::warm_container(&bytes);
                let shader_time = before.elapsed();
                let mut pipeline_time = Duration::ZERO;
                let mut made = None;
                if let (Ok(shader), Some(device)) = (&shader, &device)
                    && mode.wants_pipeline(shader.stage, used)
                    && (!amd
                        || !larp_gpu::pipeline::left_out_on_amd(
                            &blake3::hash(&bytes).to_hex()[..16],
                        ))
                {
                    let before = Instant::now();
                    made = Some(checks.run(pipeline_key(shader), || {
                        check_pipeline(device, shader, &mut stubs).is_ok()
                    }));
                    pipeline_time = before.elapsed();
                }
                drop(bytes);
                queue.finish(size);
                let mut s = lock(&stats);
                s.done += 1;
                s.skipped += usize::from(shader.is_err());
                s.record_pipeline(made);
                s.shader_time += shader_time;
                s.pipeline_time += pipeline_time;
                if s.done.is_multiple_of(64) || s.total == Some(s.done) {
                    s.report();
                }
            }
        })?;
        let counts = scan(
            &paths,
            |bytes, hash| {
                let used = !drawn.is_empty() && drawn.contains(&hash.to_hex()[..16]);
                let before = Instant::now();
                // Keep the queue small when pressure has throttled workers.
                let budget = if slots() <= 2 {
                    MAX_BYTES / 8
                } else {
                    MAX_BYTES
                };
                queue.push(bytes, used, budget)?;
                blocked += before.elapsed();
                Ok(())
            },
            |files, unique| {
                println!(
                    "containers   scanning for shaders (files scanned: {files}, unique shaders: {unique}, processed: {})",
                    lock(&stats).done
                );
                let _ = std::io::stdout().flush();
            },
        )?;
        let mut s = lock(&stats);
        s.total = Some(counts.0);
        s.report();
        Ok((counts, start.elapsed().saturating_sub(blocked + history)))
    })?;

    if total == 0 {
        println!("prepared     0/0 shaders (no shader containers found)");
        return Ok(());
    }
    let s = stats.into_inner().unwrap();
    if s.failed_pipelines != 0 {
        eprintln!(
            "Shader preparation: {} pipeline checks failed. These pipelines may need to compile during play.",
            s.failed_pipelines,
        );
    }
    let (hits, misses) = d3d12x::shader_cache_stats();
    println!(
        "timing       wall_ms={} scan_ms={} dedup_ms={} enqueue_ms={} shader_worker_ms={} pipeline_worker_ms={} workers={threads} mode={mode:?} history_ms={} pipeline_reused={}",
        start.elapsed().as_millis(),
        discovery.as_millis(),
        hashing.as_millis(),
        blocked.as_millis(),
        s.shader_time.as_millis(),
        s.pipeline_time.as_millis(),
        history.as_millis(),
        s.reused,
    );
    // The launcher counts covered shaders. Report avoided calls separately above.
    println!(
        "prepared     {}/{total} shaders ({hits} cached, {misses} newly translated, {} pipelines, {} skipped)",
        s.done - s.skipped,
        s.pipelines + s.reused,
        s.skipped,
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use larp_shader::Container;

    #[test]
    fn pipeline_counts_separate_failures_from_skips() {
        let mut s = Stats::default();
        for result in [
            None,
            Some(Check::Failed),
            Some(Check::Reused),
            None,
            Some(Check::Made),
        ] {
            s.record_pipeline(result);
        }
        assert_eq!(
            (s.pipelines, s.reused, s.failed_pipelines, s.skipped),
            (1, 1, 1, 0)
        );
    }

    #[test]
    fn pipeline_checks_distinguish_code_stage_and_root_inputs() {
        let mut ps = host::stub_ps();
        let mut keys = HashSet::new();
        assert!(keys.insert(pipeline_key(&ps)));
        assert!(!keys.insert(pipeline_key(&host::stub_ps())));
        ps.dxil[4] ^= 1;
        assert!(keys.insert(pipeline_key(&ps)));
        ps.stage = HwStage::Vs;
        assert!(keys.insert(pipeline_key(&ps)));
        ps.user_data.push(emit::UserData {
            index: 4,
            slot: 0,
            root: larp_shader::RootType::Constants,
            dword: 0,
        });
        assert!(keys.insert(pipeline_key(&ps)));
        ps.root_cbvs.push(1);
        assert!(keys.insert(pipeline_key(&ps)));
        ps.root_cbvs.clear();
        ps.root_srvs.push(1);
        assert!(keys.insert(pipeline_key(&ps)));
        ps.root_srvs.clear();
        ps.root_uavs.push(1);
        assert!(keys.insert(pipeline_key(&ps)));
        ps.static_samplers
            .push(emit::StaticSampler::from_words([0; 4]));
        assert!(keys.insert(pipeline_key(&ps)));
        ps.static_samplers[0].min_lod = 1.0;
        assert!(keys.insert(pipeline_key(&ps)));
    }

    #[test]
    fn pipeline_checks_share_only_successes_within_one_run() {
        let checks = PipelineChecks::default();
        let key = blake3::hash(b"same");
        assert_eq!(checks.run(key, || false), Check::Failed);
        std::thread::scope(|scope| {
            let peers: Vec<_> = (0..8)
                .map(|_| scope.spawn(|| checks.run(key, || true)))
                .collect();
            let results: Vec<_> = peers.into_iter().map(|p| p.join().unwrap()).collect();
            assert_eq!(results.iter().filter(|&&r| r == Check::Made).count(), 1);
            assert_eq!(results.iter().filter(|&&r| r == Check::Reused).count(), 7);
        });
        assert_eq!(checks.run(key, || panic!("duplicate check")), Check::Reused);
        assert_eq!(PipelineChecks::default().run(key, || true), Check::Made);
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
                |bytes, _| {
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
            |bytes, _| {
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
                |bytes, _| {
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
        let (count, _) = scan(&[], |_, _| unreachable!(), |_, _| unreachable!()).unwrap();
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
                while let Some((bytes, _)) = q.take(&|| 1) {
                    sizes.push(bytes.len());
                    let s = lock(&q.state);
                    assert!(s.bytes <= 100 || (s.bytes == bytes.len() && s.waiting.is_empty()));
                    drop(s);
                    q.finish(bytes.len());
                }
                assert_eq!(sizes, [40, 40, 40, 10, 200, 5]);
            });
            for size in [40, 40, 40, 10, 200, 5] {
                q.push(vec![0; size], false, 100).unwrap();
            }
        });
        assert_eq!(lock(&q.state).bytes, 0);
    }

    #[test]
    fn a_stopped_worker_releases_a_blocked_producer() {
        let q = Queue::default();
        q.push(vec![0; 32], false, 32).unwrap();
        std::thread::scope(|scope| {
            let blocked = scope.spawn(|| q.push(vec![0; 32], false, 32));
            drop(Close(&q));
            assert!(blocked.join().unwrap().is_err());
        });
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
                    while let Some((bytes, _)) = q.take(&|| count.load(Ordering::Relaxed) % 4) {
                        count.fetch_add(1, Ordering::Relaxed);
                        q.finish(bytes.len());
                    }
                });
            }
            for _ in 0..1000 {
                q.push(vec![0; 8], false, 64).unwrap();
            }
        });
        assert_eq!(count.into_inner(), 1000);
    }
}
