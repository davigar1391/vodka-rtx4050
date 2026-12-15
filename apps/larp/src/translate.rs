//! The offline batch: every shader found goes through the translator, and
//! what it cannot handle yet is tallied (decision 0003).

use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::Result;
use larp_shader::emit::host::{self, Host};
use larp_shader::emit::{self, validator::Validator};
use larp_shader::structure::{self, Atom, LaneExit};
use larp_shader::{
    Container, FourCC, HwStage, NativeProgram, RootType, ShaderError, ir, native_programs,
};
use larp_shader::{io, resource};

use crate::shader::{MAX_FILE, Source, sources};
use larp_hle::modules::d3d12x::shader_replace;

#[derive(Default)]
struct Tally {
    containers: usize,
    duplicates: usize,
    programs: usize,
    translated: usize,
    instructions: usize,
    structured: usize,
    vector: usize,
    guarded: usize,
    /// Guards that read a mask the pass cannot see into.
    opaque: usize,
    lane_branches: usize,
    uniform_branches: usize,
    tracked: usize,
    loaded: usize,
    built: usize,
    constant: usize,
    /// Descriptors and scalar accesses with a computed address term.
    dynamic: usize,
    scalar: usize,
    used: usize,
    /// Used-resource entries whose root parameter no descriptor traces
    /// to, by resource and root type.
    untraced_used: BTreeMap<String, usize>,
    /// Root parameters descriptors trace to that no used entry names.
    unlisted: usize,
    /// Vertex and pixel programs, and those whose I/O was raised.
    io_programs: usize,
    io_raised: usize,
    interpolated: usize,
    vertex_values: usize,
    /// Exports by target kind.
    exports: BTreeMap<&'static str, usize>,
    /// Exports still packed as f16 pairs after the export patch.
    compressed: usize,
    /// Vertex and pixel programs every earlier stage handled, and how far
    /// emission got with them.
    emit_programs: usize,
    emitted: usize,
    validated: usize,
    pipelines: usize,
    /// The same for compute programs.
    cs_programs: usize,
    cs_emitted: usize,
    cs_validated: usize,
    cs_pipelines: usize,
    /// The same for mesh programs.
    ms_programs: usize,
    ms_emitted: usize,
    ms_validated: usize,
    ms_pipelines: usize,
    /// Programs whose code was replaced by our own (`shader_replace`).
    replaced: usize,
    /// Pixel programs emitted whose killed lanes go on with their quad, their kills (a quad
    /// without a live lane leaves there; every lane goes on), and those translated with
    /// killed lanes leaving at the kill, as before (`structure::without_live_quads`).
    live_quads: usize,
    live_quad_kills: [usize; 2],
    live_quads_before: usize,
    /// Compute programs emitted as console waves in two host waves that meet around their LDS
    /// accesses (`emit::HostShader::lds_meetings`), and their meetings made and left out.
    lds_split: usize,
    lds_meetings: [usize; 2],
    /// Reason → programs stopped by it, and the first one.
    failed: BTreeMap<String, (usize, String)>,
    /// With `--list`: one line per program and outcome.
    list: bool,
    lines: Vec<String>,
}

impl Tally {
    fn fail(&mut self, reason: String, example: impl FnOnce() -> String) {
        if self.list {
            let e = example();
            self.lines.push(format!("{e}  {reason}"));
            self.failed.entry(reason).or_insert((0, e)).0 += 1;
            return;
        }
        self.failed
            .entry(reason)
            .or_insert_with(|| (0, example()))
            .0 += 1;
    }

    fn merge(&mut self, other: Tally) {
        self.containers += other.containers;
        self.duplicates += other.duplicates;
        self.programs += other.programs;
        self.translated += other.translated;
        self.instructions += other.instructions;
        self.structured += other.structured;
        self.vector += other.vector;
        self.guarded += other.guarded;
        self.opaque += other.opaque;
        self.lane_branches += other.lane_branches;
        self.uniform_branches += other.uniform_branches;
        self.tracked += other.tracked;
        self.loaded += other.loaded;
        self.built += other.built;
        self.constant += other.constant;
        self.dynamic += other.dynamic;
        self.scalar += other.scalar;
        self.used += other.used;
        for (k, n) in other.untraced_used {
            *self.untraced_used.entry(k).or_default() += n;
        }
        self.unlisted += other.unlisted;
        self.io_programs += other.io_programs;
        self.io_raised += other.io_raised;
        self.interpolated += other.interpolated;
        self.vertex_values += other.vertex_values;
        self.compressed += other.compressed;
        self.emit_programs += other.emit_programs;
        self.emitted += other.emitted;
        self.validated += other.validated;
        self.pipelines += other.pipelines;
        self.cs_programs += other.cs_programs;
        self.cs_emitted += other.cs_emitted;
        self.cs_validated += other.cs_validated;
        self.cs_pipelines += other.cs_pipelines;
        self.ms_programs += other.ms_programs;
        self.ms_emitted += other.ms_emitted;
        self.ms_validated += other.ms_validated;
        self.ms_pipelines += other.ms_pipelines;
        self.replaced += other.replaced;
        self.live_quads += other.live_quads;
        self.live_quad_kills[0] += other.live_quad_kills[0];
        self.live_quad_kills[1] += other.live_quad_kills[1];
        self.live_quads_before += other.live_quads_before;
        self.lds_split += other.lds_split;
        self.lds_meetings[0] += other.lds_meetings[0];
        self.lds_meetings[1] += other.lds_meetings[1];
        for (k, n) in other.exports {
            *self.exports.entry(k).or_default() += n;
        }
        self.lines.extend(other.lines);
        for (reason, (n, example)) in other.failed {
            self.failed.entry(reason).or_insert((0, example)).0 += n;
        }
    }
}

/// The optional checks after emission, one set per thread: a validator of
/// its own, and the one host device the threads share ([`open_host`]).
struct Checks<'a> {
    validator: Option<Validator>,
    host: Option<&'a (Host, emit::HostShader)>,
    stubs: VertexStubs,
}

#[derive(Default)]
struct VertexStubs(VecDeque<(Box<[u8]>, emit::HostShader)>);

impl VertexStubs {
    const LIMIT: usize = 16;

    // stub_vs reads only the pixel shader's ISG1. Keep the last few signatures
    // on each worker, without retaining the pixel shaders themselves.
    fn vertex(&mut self, ps: &emit::HostShader) -> Result<Cow<'_, emit::HostShader>, String> {
        let container = Container::parse(&ps.dxil).map_err(|e| e.to_string())?;
        let Some(input) = container.part(FourCC::ISG1) else {
            return host::stub_vs(ps).map(Cow::Owned);
        };
        if let Some(i) = self.0.iter().position(|(key, _)| key.as_ref() == input.data) {
            return Ok(Cow::Borrowed(&self.0[i].1));
        }
        let vs = host::stub_vs(ps)?;
        if input.data.len() + vs.dxil.capacity() > 16 * 1024 {
            return Ok(Cow::Owned(vs));
        }
        if self.0.len() == Self::LIMIT {
            self.0.pop_front();
        }
        self.0.push_back((input.data.into(), vs));
        Ok(Cow::Borrowed(&self.0.back().unwrap().1))
    }
}

fn check_pipeline(
    (h, stub_ps): &(Host, emit::HostShader),
    hash: &str,
    shader: &emit::HostShader,
    stubs: &mut VertexStubs,
) -> Result<(), String> {
    larp_gpu::pipeline::with_offline_shader(hash, shader.stage, || match shader.stage {
        HwStage::Vs => h.pipeline(shader, stub_ps).map(drop),
        HwStage::Cs => h.compute_pipeline(shader).map(drop),
        HwStage::Ms => h.mesh_pipeline(shader, stub_ps).map(drop),
        _ => h.pipeline(stubs.vertex(shader)?.as_ref(), shader).map(drop),
    })
}

pub fn run(
    paths: Vec<PathBuf>,
    validate: bool,
    pipelines: bool,
    list: bool,
    jobs: Option<usize>,
) -> Result<()> {
    let paths = crate::default_paths(paths)?;
    // As the layer does, with our replacements (`shader_replace`).
    shader_replace::open().map_err(anyhow::Error::msg)?;
    // `LARP_HOST_MAX_WAVE=32`: translate as for a host whose waves have
    // at most 32 lanes (as the runtime does on such a card).
    if let Some(n) = std::env::var("LARP_HOST_MAX_WAVE").ok().and_then(|v| v.parse().ok()) {
        larp_shader::emit::set_host_max_wave(n);
    }
    let nvidia = std::env::var("LARP_HOST_NVIDIA").ok().is_some_and(|v| {
        let s = v.trim();
        s == "1" || s.eq_ignore_ascii_case("on") || s.eq_ignore_ascii_case("true")
    });
    larp_shader::emit::set_host_nvidia(nvidia);
    let dll = validate.then(Validator::default_path).flatten();
    if validate {
        Validator::load(dll.as_deref()).map_err(anyhow::Error::msg)?;
        println!(
            "validator    {}",
            dll.as_ref()
                .map_or("dxil.dll".into(), |p| p.display().to_string())
        );
    }
    let device = open_host(pipelines, larp_gpu::shader_cache::pipeline_host)?.map(|h| (h, host::stub_ps()));
    let logical = std::thread::available_parallelism().map_or(4, |n| n.get());
    let threads = worker_threads(
        jobs, logical, pipelines, emit::host_is_amd(), larp_gpu::pipeline::compile_slots,
    );
    let seen = Mutex::new(HashSet::new());
    let total = Mutex::new(Tally::default());
    for root in &paths {
        for entry in walkdir::WalkDir::new(root)
            .into_iter()
            .filter_map(Result::ok)
        {
            if !entry.file_type().is_file() || entry.metadata().map_or(0, |m| m.len()) > MAX_FILE {
                continue;
            }
            let Ok(data) = std::fs::read(entry.path()) else {
                continue;
            };
            let jobs = sources(&data);
            let next = AtomicUsize::new(0);
            let named = AtomicUsize::new(0);
            pool(threads.min(jobs.len()), device.as_ref(), |device| {
                if larp_tracy::ON {
                    let n = named.fetch_add(1, Ordering::Relaxed);
                    larp_tracy::thread_name(&format!("larp-translate-{n}"));
                }
                let mut t = Tally {
                    list,
                    ..Tally::default()
                };
                let mut checks = Checks {
                    validator: validate
                        .then(|| Validator::load(dll.as_deref()))
                        .transpose()
                        .map_err(anyhow::Error::msg)?,
                    host: device,
                    stubs: VertexStubs::default(),
                };
                while let Some(job) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    translate(job, entry.path(), &seen, &mut t, &mut checks);
                }
                lock(&total).merge(t);
                Ok(())
            })?;
        }
    }
    let t = total.into_inner().unwrap_or_else(|e| e.into_inner());
    println!(
        "containers   {} ({} duplicates skipped)",
        t.containers, t.duplicates
    );
    println!(
        "programs     {} translated of {} ({} IR instructions)",
        t.translated, t.programs, t.instructions
    );
    println!(
        "structured   {} of {} ({} vector instructions, {} guarded, {} on opaque masks; \
         branches {} per lane, {} uniform)",
        t.structured,
        t.translated,
        t.vector,
        t.guarded,
        t.opaque,
        t.lane_branches,
        t.uniform_branches
    );
    println!(
        "resources    {} of {} tracked (descriptors {} loaded, {} built, {} constant; \
         {} scalar accesses; {} with a computed term)",
        t.tracked, t.translated, t.loaded, t.built, t.constant, t.scalar, t.dynamic
    );
    println!(
        "  used-resource entries {}: {} not traced {:?}; {} traced parameters not listed",
        t.used,
        t.untraced_used.values().sum::<usize>(),
        t.untraced_used,
        t.unlisted
    );
    println!(
        "I/O          {} of {} vertex and pixel programs raised ({} interpolations, \
         {} vertex values; exports {:?}, {} still f16 pairs)",
        t.io_raised, t.io_programs, t.interpolated, t.vertex_values, t.exports, t.compressed
    );
    println!(
        "DXIL         {} emitted of {} vertex and pixel programs; {} validated, {} pipelines",
        t.emitted, t.emit_programs, t.validated, t.pipelines
    );
    println!(
        "             {} emitted of {} compute programs; {} validated, {} pipelines",
        t.cs_emitted, t.cs_programs, t.cs_validated, t.cs_pipelines
    );
    println!(
        "             {} emitted of {} mesh programs; {} validated, {} pipelines",
        t.ms_emitted, t.ms_programs, t.ms_validated, t.ms_pipelines
    );
    println!(
        "live quads   {} pixel programs whose killed lanes go on with their quad ({} kills a quad \
         without a live lane leaves at, {} every lane goes on past; listed with --list); {} \
         translated with them leaving at the kill, as before",
        t.live_quads, t.live_quad_kills[0], t.live_quad_kills[1], t.live_quads_before
    );
    println!(
        "LDS meetings {} compute programs whose console waves are two host waves meeting around their \
         LDS accesses: {} meetings made, {} left out where no LDS write lies since they met (listed with --list)",
        t.lds_split, t.lds_meetings[0], t.lds_meetings[1]
    );
    let [_, refused, untranslated] = shader_replace::counts();
    println!(
        "replaced     {} programs by our own code; {refused} replacements refused, {untranslated} for programs that do not translate",
        t.replaced
    );
    let mut lines = t.lines;
    lines.sort();
    for l in lines {
        println!("{l}");
    }
    let mut failed: Vec<_> = t.failed.into_iter().collect();
    failed.sort_by_key(|(_, (n, _))| std::cmp::Reverse(*n));
    for (reason, (n, example)) in failed {
        println!("  {n:>7}  {reason}  (e.g. {example})");
    }
    Ok(())
}

fn translate(
    source: &Source,
    path: &Path,
    seen: &Mutex<HashSet<blake3::Hash>>,
    t: &mut Tally,
    checks: &mut Checks,
) {
    let example = || format!("{}{}", path.display(), source.label());
    let Some(bytes) = source.bytes() else {
        return t.fail("corrupt record".into(), example);
    };
    // The hash a run's log names the shader by (`hash=` in "first bind",
    // "shader does not translate", "host pipeline refused").
    let hash = blake3::hash(&bytes).to_hex()[..16].to_owned();
    let _zone = larp_tracy::zone!("translate (offline)", "{hash}");
    let example = || format!("{}{} #{hash}", path.display(), source.label());
    t.containers += 1;
    let Ok(container) = Container::parse(&bytes) else {
        return t.fail("no DXIL part (SM5 or older)".into(), example);
    };
    let Some(dxil) = container.part(FourCC::DXIL).map(|p| p.data) else {
        return t.fail("no DXIL part (SM5 or older)".into(), example);
    };
    // `~`: the hash of the code alone; containers that differ only around
    // it are translated once, the others listed as duplicates of it.
    let code = blake3::hash(dxil);
    let code8 = code.to_hex()[..8].to_owned();
    let example = || format!("{} ~{code8}", example());
    if !lock(seen).insert(code) {
        t.duplicates += 1;
        if t.list {
            t.lines.push(format!("{}  duplicate", example()));
        }
        return;
    }
    let programs = match native_programs(dxil) {
        Ok(p) => p,
        Err(e) => return t.fail(e.to_string(), example),
    };
    translate_programs(&container, &hash, programs, &example, t, checks);
}

fn translate_programs(
    container: &Container,
    hash: &str,
    programs: Vec<NativeProgram>,
    example: &dyn Fn() -> String,
    t: &mut Tally,
    checks: &mut Checks,
) {
    for p in programs {
        // A pixel program whose killed lanes go on with their quad and does not translate so:
        // once more with them leaving at the kill, as `emit::translate` does
        // (`structure::without_live_quads`).
        let mut first = Tally { list: t.list, ..Tally::default() };
        let emitted = translate_program(container, hash, &p, example, &mut first, checks);
        let quads = || {
            larp_shader::spill::build(&p).is_ok_and(|q| !structure::live_quad_sources(&q).is_empty())
        };
        if emitted || !quads() {
            t.merge(first);
            continue;
        }
        let mut again = Tally { list: t.list, ..Tally::default() };
        if structure::without_live_quads(|| translate_program(container, hash, &p, example, &mut again, checks)) {
            again.live_quads_before += 1;
            if again.list {
                // (the reason, and where: the example's offset)
                let why = first.failed.iter().next().map_or(String::new(), |(why, (_, e))| {
                    format!("{why}{}", e.rfind(" at 0x").map_or("", |at| &e[at..]))
                });
                again.lines.push(format!(
                    "{} {:?}  killed lanes leave at the kill, as before (going on with their quad: {why})",
                    example(),
                    p.stage
                ));
            }
        }
        t.merge(again);
    }
}

/// [`translate_programs`] of one program: whether it was emitted.
fn translate_program(
    container: &Container,
    hash: &str,
    p: &NativeProgram,
    example: &dyn Fn() -> String,
    t: &mut Tally,
    checks: &mut Checks,
) -> bool {
    let _zone = larp_tracy::zone!("translate program", "{:?}", p.stage);
    t.programs += 1;
    let mut emitted = false;
    match larp_shader::spill::build(p) {
        Ok(program) => {
            // Listed structure walks as host ray queries, as the layer translates them.
            let program = emit::sites::substituted(container, p, &program).unwrap_or(program);
            t.translated += 1;
            t.instructions += program.blocks.iter().map(|b| b.insts.len()).sum::<usize>();
            // Per-lane descriptors are traced on the per-lane form; its
            // failure is listed after the resources' and I/O's.
            let structured = structure::structure(&program);
            let lanes = structured.as_ref().ok();
            let res = match resource::track(&program, &p.layout, p.stage, lanes) {
                Ok(r) => {
                    tally_resources(p, &r, t);
                    Some(r)
                }
                Err(ShaderError::Unsupported { offset, what }) => {
                    t.fail(format!("resources: {what}"), || {
                        format!("{} {:?} at {offset:#x}", example(), p.stage)
                    });
                    None
                }
                Err(e) => {
                    t.fail(e.to_string(), || format!("{} {:?}", example(), p.stage));
                    None
                }
            };
            let graphics = matches!(p.stage, HwStage::Vs | HwStage::Ps);
            let compute = p.stage == HwStage::Cs;
            let mut raised = None;
            if graphics || compute || p.stage == HwStage::Ms {
                t.io_programs += usize::from(graphics);
                match io::raise(&program, p) {
                    Ok(r) => {
                        if graphics {
                            tally_io(&r, t);
                        }
                        raised = Some(r);
                    }
                    Err(ShaderError::Unsupported { offset, what }) => t
                        .fail(format!("I/O: {what}"), || {
                            format!("{} {:?} at {offset:#x}", example(), p.stage)
                        }),
                    Err(e) => t.fail(e.to_string(), || format!("{} {:?}", example(), p.stage)),
                }
            }
            let structured = match structured {
                Ok(s) => {
                    tally_structured(&program, &s, t);
                    Some(s)
                }
                Err(e) => {
                    let reason = match e {
                        ShaderError::Unsupported { what, .. } => format!("structure: {what}"),
                        ShaderError::Isa { reason, .. } => format!("structure: {reason}"),
                        e => e.to_string(),
                    };
                    t.fail(reason, || format!("{} {:?}", example(), p.stage));
                    None
                }
            };
            if let (Some(r), Some(i), Some(s)) = (res, raised, structured) {
                let label = || format!("{} {:?}", example(), p.stage);
                *counter(t, p.stage, 0) += 1;
                match emit::emit(container, p, &program, &s, &i, &r) {
                    Ok(mut shader) => {
                        *counter(t, p.stage, 1) += 1;
                        emitted = true;
                        // Kills whose killed lanes go on with their quad.
                        let [by_quad, on] = emit::live_quads_lowered();
                        if by_quad + on > 0 {
                            t.live_quads += 1;
                            t.live_quad_kills[0] += by_quad as usize;
                            t.live_quad_kills[1] += on as usize;
                            if t.list {
                                t.lines.push(format!(
                                    "{}  killed lanes go on with their quad: {by_quad} kills a quad without a live lane leaves at, {on} every lane goes on past",
                                    label()
                                ));
                            }
                        }
                        let [made, left] = shader.lds_meetings;
                        if made + left > 0 {
                            t.lds_split += 1;
                            t.lds_meetings[0] += made as usize;
                            t.lds_meetings[1] += left as usize;
                            if t.list {
                                t.lines.push(format!("{}  LDS meetings: {made} made, {left} left out", label()));
                            }
                        }
                        // As the layer does, our own code in place of
                        // the translation's; the checks below are then of it.
                        let replaced = shader_replace::stage_name(shader.stage)
                            .and_then(|stage| shader_replace::apply(hash, stage, &mut shader));
                        if let Some(file) = replaced {
                            t.replaced += 1;
                            if t.list {
                                t.lines.push(format!("{}  replaced by {}", label(), file.display()));
                            }
                        }
                        check(shader, hash, t, checks, label);
                    }
                    Err(ShaderError::Unsupported { offset, what }) => t
                        .fail(format!("emit: {what}"), || {
                            format!("{} at {offset:#x}", label())
                        }),
                    Err(e) => t.fail(format!("emit: {e}"), label),
                }
            }
        }
        Err(e) => {
            let reason = match e {
                ShaderError::Unsupported { what, .. } => format!("unsupported: {what}"),
                e => e.to_string(),
            };
            t.fail(reason, || format!("{} {:?}", example(), p.stage));
        }
    }
    if !emitted && let Some(stage) = shader_replace::stage_name(p.stage) {
        // As the layer does: a replacement with an interface of its own made from the layout.
        let replaced = shader_replace::without_translation(hash, stage, p).and_then(|mut shader| {
            shader_replace::apply(hash, stage, &mut shader).map(|file| (shader, file))
        });
        match replaced {
            Some((shader, file)) => {
                t.replaced += 1;
                let label = || format!("{} {:?}", example(), p.stage);
                if t.list {
                    t.lines.push(format!("{}  replaced without a translation by {}", label(), file.display()));
                }
                check(shader, hash, t, checks, label);
            }
            None => shader_replace::untranslated(hash, stage),
        }
    }
    emitted
}

/// Validates an emitted shader if asked to.
fn check(
    mut shader: emit::HostShader,
    hash: &str,
    t: &mut Tally,
    checks: &mut Checks,
    label: impl Fn() -> String,
) {
    if t.list && !shader.half_views.is_empty() {
        t.lines.push(format!(
            "{}  moves halves as unsigned integers through table places {:?} ({} accesses)",
            label(),
            shader.half_views,
            shader.half_accesses
        ));
    }
    if t.list && !shader.slot_views.is_empty() {
        t.lines.push(format!(
            "{}  takes as a view's slot alone the table entries (table, entry) {:?}",
            label(),
            shader.slot_views
        ));
    }
    if t.list && shader.root_srvs.contains(&emit::SLOT_SHIFTS) {
        t.lines.push(format!("{}  adds raw view shifts (t253)", label()));
    }
    // `LARP_EMIT_DUMP` with `--list`: every emitted shader as a file.
    if t.list
        && let Ok(dir) = std::env::var("LARP_EMIT_DUMP")
    {
        let name: String = label()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let _ = std::fs::write(
            format!("{dir}/{}.dxil", &name[name.len().saturating_sub(100)..]),
            &shader.dxil,
        );
    }
    if let Some(device) = checks.host
        && !larp_gpu::pipeline::left_out_on_amd(hash)
    {
        match check_pipeline(device, hash, &shader, &mut checks.stubs) {
            Ok(()) => {
                *counter(t, shader.stage, 3) += 1;
                if t.list {
                    t.lines.push(format!("{}  pipeline created", label()));
                }
            }
            Err(e) => t.fail(format!("pipeline: {e}"), &label),
        }
    }
    let Some(v) = checks.validator.as_mut() else {
        return;
    };
    match v.validate(&mut shader.dxil) {
        Ok(()) => {
            *counter(t, shader.stage, 2) += 1;
            if t.list {
                t.lines.push(format!("{}  validated", label()));
            }
        }
        Err(text) => {
            let first = text
                .lines()
                .find(|l| l.contains("error"))
                .unwrap_or(text.lines().next().unwrap_or(""))
                .to_owned();
            if let Ok(dir) = std::env::var("LARP_EMIT_DUMP") {
                let n = t
                    .failed
                    .get(&format!("validator: {first}"))
                    .map_or(0, |f| f.0);
                if n < 3 {
                    let name = format!(
                        "{dir}/{}_{n}",
                        first
                            .chars()
                            .filter(char::is_ascii_alphanumeric)
                            .take(40)
                            .collect::<String>()
                    );
                    let _ = std::fs::write(format!("{name}.dxil"), &shader.dxil);
                    let _ = std::fs::write(format!("{name}.txt"), format!("{}\n{text}", label()));
                }
            }
            t.fail(format!("validator: {first}"), label);
        }
    }
}

/// Emission counts of `stage`'s kind: 0 programs, 1 emitted, 2 validated,
/// 3 pipelines.
fn counter(t: &mut Tally, stage: HwStage, k: usize) -> &mut usize {
    let [a, b, c, d] = match stage {
        HwStage::Cs => [
            &mut t.cs_programs,
            &mut t.cs_emitted,
            &mut t.cs_validated,
            &mut t.cs_pipelines,
        ],
        HwStage::Ms => [
            &mut t.ms_programs,
            &mut t.ms_emitted,
            &mut t.ms_validated,
            &mut t.ms_pipelines,
        ],
        _ => [
            &mut t.emit_programs,
            &mut t.emitted,
            &mut t.validated,
            &mut t.pipelines,
        ],
    };
    [a, b, c, d].into_iter().nth(k).expect("0 to 3")
}

fn tally_io(r: &io::Io, t: &mut Tally) {
    t.io_raised += 1;
    for (_, i) in &r.interps {
        match i {
            io::Interp::Interpolated { .. } => t.interpolated += 1,
            io::Interp::Vertex { .. } => t.vertex_values += 1,
            io::Interp::Weighted { .. } => t.interpolated += 1,
        }
    }
    for e in &r.exports {
        let kind = match e.target {
            io::Target::Color(_) => "color",
            io::Target::Depth => "depth",
            io::Target::Null => "null",
            io::Target::Position(_) => "position",
            io::Target::Param { .. } => "param",
            io::Target::Unread => "unread param",
            io::Target::Primitive => "primitive",
            io::Target::PrimitiveParam { .. } => "primitive param",
        };
        *t.exports.entry(kind).or_default() += 1;
        t.compressed += usize::from(e.compressed);
    }
}

fn tally_resources(p: &NativeProgram, r: &resource::Resources, t: &mut Tally) {
    t.tracked += 1;
    t.scalar += r.scalar.len();
    t.dynamic += r.scalar.iter().filter(|s| s.1.dynamic.is_some()).count();
    let address = |load| r.scalar.iter().find(|s| s.0 == load).map(|s| s.1);
    let mut traced = HashSet::new();
    for leaf in r.descriptors.iter().flat_map(|d| d.source.leaves()) {
        let a = match *leaf {
            resource::Source::Loaded { load, .. } | resource::Source::Fetched { load, .. } => {
                t.loaded += 1;
                address(load)
            }
            resource::Source::Built { address, .. } => {
                t.built += 1;
                t.dynamic += usize::from(address.dynamic.is_some());
                Some(address)
            }
            resource::Source::Constant(_) => {
                t.constant += 1;
                None
            }
            resource::Source::Phi { .. }
            | resource::Source::Select { .. }
            | resource::Source::Lanes { .. }
            | resource::Source::LanePhi { .. } => {
                unreachable!("leaves are no phis, selects or per-lane choices")
            }
        };
        // Heaps hold dynamic resources, which no used entry lists; code
        // tables are no root parameter.
        if let Some(a) = a
            && a.param != resource::CODE
            && !matches!(
                p.layout[a.param].root,
                RootType::ResourceHeap | RootType::SamplerHeap
            )
        {
            traced.insert(p.layout[a.param].user_data);
        }
    }
    // Root constants are listed as a CBV, read straight from the SGPRs.
    traced.extend(
        r.params
            .iter()
            .map(|&(_, param, _)| &p.layout[param])
            .filter(|l| l.root == RootType::Constants)
            .map(|l| l.user_data),
    );
    let listed: HashSet<u8> = p.used.iter().map(|u| u.user_data).collect();
    t.used += p.used.len();
    // Immediate samplers are literals in the code: the distinct sampler
    // values (decoded) are matched against the listed entries, which do not
    // say which value is whose.
    let mut values: Vec<emit::StaticSampler> = Vec::new();
    for d in r
        .descriptors
        .iter()
        .filter(|d| d.role == resource::Role::Sampler)
    {
        for leaf in d.source.leaves() {
            if let resource::Source::Constant(words) = leaf
                && let Ok(w) = <[u32; 4]>::try_from(&words[..words.len().min(4)])
            {
                let s = emit::StaticSampler::from_words(w);
                if !values.contains(&s) {
                    values.push(s);
                }
            }
        }
    }
    // Engines often declare equal samplers at several registers, so equal
    // values may stand for several entries, but never more values than
    // entries.
    let immediate = p
        .used
        .iter()
        .filter(|u| u.root == RootType::ImmediateSampler)
        .count();
    let samplers_match = !values.is_empty() && values.len() <= immediate;
    let matched = |u: &&larp_shader::UsedResource| {
        if u.root == RootType::ImmediateSampler {
            samplers_match
        } else {
            traced.contains(&u.user_data)
        }
    };
    for u in p.used.iter().filter(|u| !matched(u)) {
        *t.untraced_used
            .entry(format!("{:?} via {:?}", u.kind, u.root))
            .or_default() += 1;
    }
    t.unlisted += traced.difference(&listed).count();
}

fn tally_structured(program: &ir::Program, s: &structure::Structured, t: &mut Tally) {
    t.structured += 1;
    for (block, guards) in program.blocks.iter().zip(&s.guards) {
        t.vector += block
            .insts
            .iter()
            .filter(|i| i.read(ir::Reg::S(ir::EXEC)).is_some())
            .count();
        for &g in guards.iter().flatten() {
            t.guarded += 1;
            let support = s.bools.support(g);
            t.opaque += usize::from(support.iter().any(|a| matches!(a, Atom::Opaque(..))));
        }
    }
    for exit in &s.exits {
        if let LaneExit::Branch { when, .. } = *exit {
            if s.bools
                .support(when)
                .iter()
                .all(|a| matches!(a, Atom::Uniform(_)))
            {
                t.uniform_branches += 1;
            } else {
                t.lane_branches += 1;
            }
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The host device pipelines are made on, with `--pipelines`: one for the
/// whole batch, made by `make`, whose error ends the batch.
///
/// Each worker made a device of its own before, up to one per logical
/// processor at once (issue #129). One is enough: `Host` holds only an
/// `ID3D12Device`, which the `windows` crate declares `Send` and `Sync`,
/// and D3D12 devices are free-threaded, pipeline creation included.
fn open_host<H>(pipelines: bool, make: impl FnOnce() -> Result<H, String>) -> Result<Option<H>> {
    pipelines.then(make).transpose().map_err(anyhow::Error::msg)
}

/// Runs `work` on `threads` threads at once, each given the one `host`.
fn pool<H: Sync>(threads: usize, host: Option<&H>, work: impl Fn(Option<&H>) -> Result<()> + Sync) -> Result<()> {
    let failure = std::sync::OnceLock::new();
    std::thread::scope(|scope| {
        spawn_workers(scope, threads, || {
            if let Err(error) = work(host) {
                let _ = failure.set(error);
            }
        })
    })?;
    failure.into_inner().map_or(Ok(()), Err)
}

/// Fast preparation and translation-only jobs still translate shader cache misses.
fn spawn_workers<'scope, 'env: 'scope>(
    scope: &'scope std::thread::Scope<'scope, 'env>,
    threads: usize,
    work: impl Fn() + Copy + Send + 'scope,
) -> std::io::Result<()> {
    for _ in 0..threads {
        larp_gpu::pipeline::worker_builder().spawn_scoped(scope, work)?;
    }
    Ok(())
}

/// How many threads translate (`jobs`, else every one of `logical`
/// processors). With `pipelines` each also has the host driver compile,
/// which commits memory of its own: at most as many as a run's workers
/// (three quarters of the processors, 2 to 24, at most 8 on an AMD card
/// (`amd`), `larp_gpu::pipeline`; an explicit `jobs` 1 to 24, as
/// `LARP_PIPELINE_WORKERS` is), and of those what the commit headroom
/// allows (`slots`, `larp_gpu::pipeline::compile_slots`). At least one.
fn worker_threads(
    jobs: Option<usize>,
    logical: usize,
    pipelines: bool,
    amd: bool,
    slots: impl Fn(usize) -> usize,
) -> usize {
    if !pipelines {
        return jobs.unwrap_or(logical).max(1);
    }
    let wanted = jobs.map_or_else(
        || {
            // AMD's compiler (`amdxc64`) crashed with more at once (larp #208).
            let n = (logical * 3 / 4).clamp(2, 24);
            if amd { n.min(8) } else { n }
        },
        |j| j.clamp(1, 24),
    );
    slots(wanted).clamp(1, wanted)
}

mod discovery;
mod prepare;
pub use prepare::{PrepareMode, prepare_shaders};

// Adapted from readmet3xt-lab/Beer-by-Foxhound 3a862ed (GPL-3.0-or-later).
#[derive(Default)]
struct Skipped(BTreeMap<String, (usize, Vec<String>)>);

impl Skipped {
    const EXAMPLES: usize = 8;
    const REASONS: usize = 40;

    fn add(&mut self, error: &str, hash: blake3::Hash) {
        let reason = error
            .lines()
            .next()
            .unwrap_or_default()
            .chars()
            .take(160)
            .map(|c| if c.is_ascii_digit() { '#' } else { c })
            .collect();
        let (count, examples) = self.0.entry(reason).or_default();
        *count += 1;
        // Keep the smallest hashes regardless of worker completion order.
        let hex = hash.to_hex();
        let name = &hex[..16];
        if let Err(at) = examples.binary_search_by(|s| s.as_str().cmp(name))
            && at < Self::EXAMPLES
        {
            examples.insert(at, name.to_owned());
            examples.truncate(Self::EXAMPLES);
        }
    }

    fn lines(&self) -> Vec<String> {
        let mut reasons: Vec<_> = self.0.iter().collect();
        // Stable sort preserves the map's alphabetical order for ties.
        reasons.sort_by_key(|(_, (count, _))| std::cmp::Reverse(*count));
        let mut lines: Vec<_> = reasons
            .iter()
            .take(Self::REASONS)
            .map(|(why, (count, examples))| {
                let more = if *count > examples.len() { ", ..." } else { "" };
                format!("skipped      {count} x {why} ({}{more})", examples.join(", "))
            })
            .collect();
        if reasons.len() > Self::REASONS {
            lines.push(format!("skipped      and {} more reasons", reasons.len() - Self::REASONS));
        }
        lines
    }
}

fn input_files(paths: &[PathBuf]) -> impl Iterator<Item = walkdir::DirEntry> {
    // Let workers start on the shader archive while discovery scans the rest
    // of the tree. This is only a scheduling hint: keep explicit input order
    // and still look for packed and raw shaders in every eligible file.
    paths.iter()
        .flat_map(|path| {
            walkdir::WalkDir::new(path).sort_by_key(|entry| {
                !(entry.file_type().is_file() && entry.file_name().eq_ignore_ascii_case("shaders.rpf"))
            })
        })
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file() && entry.metadata().is_ok_and(|m| m.len() <= MAX_FILE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skipped_groups_offsets_and_sorts_by_count_then_reason() {
        let mut skipped = Skipped::default();
        assert!(skipped.lines().is_empty());
        skipped.add("unknown stage", blake3::hash(b"a"));
        skipped.add("opcode 12 at 40\nextra detail", blake3::hash(b"b"));
        skipped.add("opcode 15 at 96", blake3::hash(b"c"));
        skipped.add("missing entry", blake3::hash(b"d"));
        let lines = skipped.lines();
        assert_eq!(lines.len(), 3);
        assert!(lines[0].starts_with("skipped      2 x opcode ## at ## ("));
        assert!(lines[1].starts_with("skipped      1 x missing entry ("));
        assert!(lines[2].starts_with("skipped      1 x unknown stage ("));
    }

    #[test]
    fn skipped_caps_reasons_and_selects_the_same_sorted_hashes_in_any_order() {
        let mut skipped = Skipped::default();
        let mut hashes: Vec<_> = (0u8..12).map(|n| blake3::hash(&[n])).collect();
        hashes.sort_by_key(|h| *h.as_bytes());
        for &hash in hashes.iter().rev() {
            skipped.add("common", hash);
        }
        for ch in 'A'..='Z' {
            for prefix in ["left", "right"] {
                skipped.add(&format!("{prefix} {ch}"), blake3::hash(&[ch as u8]));
            }
        }
        let lines = skipped.lines();
        let names: Vec<_> = hashes[..8].iter().map(|h| h.to_hex()[..16].to_owned()).collect();
        assert_eq!(lines[0], format!("skipped      12 x common ({}, ...)", names.join(", ")));
        assert_eq!(lines.len(), 41);
        assert_eq!(lines[40], "skipped      and 13 more reasons");
    }

    /// Stands in for the host device: counts how many are made.
    struct Device(u32);

    #[test]
    fn one_host_is_made_and_every_worker_shares_it() {
        let made = AtomicUsize::new(0);
        let host = open_host(true, || {
            made.fetch_add(1, Ordering::Relaxed);
            Ok(Device(7))
        })
        .unwrap();
        let seen = Mutex::new(Vec::new());
        // Two batches of eight workers, as two files or batches are.
        for _ in 0..2 {
            pool(8, host.as_ref(), |h| {
                lock(&seen).push(h.map(|d| (std::ptr::from_ref(d) as usize, d.0)));
                Ok(())
            }).unwrap();
        }
        assert_eq!(made.load(Ordering::Relaxed), 1, "one device for the whole run");
        let seen = seen.into_inner().unwrap();
        assert_eq!(seen.len(), 16);
        let first = seen[0].expect("workers are given the host");
        assert!(seen.iter().all(|s| *s == Some(first)), "every worker shares the one host");

        let none = open_host(false, || -> Result<Device, String> { panic!("no device without --pipelines") });
        assert!(none.unwrap().is_none());
        assert!(open_host(true, || -> Result<Device, String> { Err("no device".into()) }).is_err());
    }

    #[test]
    fn translate_only_pool_runs_every_worker_without_a_device() {
        let calls = AtomicUsize::new(0);
        pool::<Device>(3, None, |host| {
            assert!(host.is_none());
            calls.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }).unwrap();
        assert_eq!(calls.load(Ordering::Relaxed), 3);
    }

    #[test]
    fn one_worker_failing_validator_initialization_fails_the_batch() {
        let calls = AtomicUsize::new(0);
        let result = pool::<Device>(3, None, |_| {
            if calls.fetch_add(1, Ordering::Relaxed) == 1 {
                anyhow::bail!("validator initialization failed");
            }
            Ok(())
        });
        assert_eq!(result.unwrap_err().to_string(), "validator initialization failed");
        assert_eq!(calls.load(Ordering::Relaxed), 3);
    }

    #[cfg(windows)]
    #[test]
    fn offline_workers_use_the_requested_stack_without_a_device() {
        // Use a child so other tests never see a changed environment.
        const CHILD: &str = "VODKA_TEST_OFFLINE_STACK";
        if std::env::var_os(CHILD).is_none() {
            let test = std::thread::current();
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", test.name().unwrap()])
                .env(CHILD, "1")
                .env("LARP_WORKER_STACK_MB", "12")
                .env("RUST_MIN_STACK", "2097152")
                .output()
                .unwrap();
            let report = String::from_utf8_lossy(&output.stdout);
            assert!(output.status.success() && report.contains("1 passed"), "{report}");
            return;
        }
        let reserved = std::sync::OnceLock::new();
        pool::<Device>(1, None, |_| {
            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn GetCurrentThreadStackLimits(low: *mut usize, high: *mut usize);
            }
            let (mut low, mut high) = (0, 0);
            // SAFETY: both output pointers refer to live, distinct pointer-sized integers.
            unsafe { GetCurrentThreadStackLimits(&mut low, &mut high) };
            reserved.set(high - low).unwrap();
            Ok(())
        }).unwrap();
        assert_eq!(reserved.into_inner(), Some(12 << 20), "unexpected worker stack reservation");
    }

    #[test]
    fn the_host_device_and_its_stub_are_shared_across_threads() {
        fn shared<T: Send + Sync>() {}
        shared::<Host>();
        shared::<emit::HostShader>();
    }

    #[test]
    fn vertex_stubs_reuse_matching_inputs_and_evict_old_entries() {
        let mut stubs = VertexStubs::default();
        let mut ps = host::stub_ps();
        let first = stubs.vertex(&ps).unwrap().dxil.as_ptr();
        ps.dxil[4] ^= 1; // A different digest with the same input signature.
        assert_eq!(first, stubs.vertex(&ps).unwrap().dxil.as_ptr());

        // One ISG1 part with a float4 TEXCOORD. Vary only the semantic index.
        ps.dxil = vec![0; 32];
        ps.dxil[..4].copy_from_slice(b"DXBC");
        ps.dxil[28] = 1;
        ps.dxil.extend(36u32.to_le_bytes());
        ps.dxil.extend(b"ISG1");
        for word in [52u32, 1, 8, 0, 40, 0, 0, 3, 0, 15, 0] {
            ps.dxil.extend(word.to_le_bytes());
        }
        ps.dxil.extend(b"TEXCOORD\0\0\0\0");
        ps.dxil[24] = ps.dxil.len() as u8;
        for index in 0..VertexStubs::LIMIT {
            ps.dxil[60] = index as u8;
            assert_eq!(*stubs.vertex(&ps).unwrap(), host::stub_vs(&ps).unwrap());
        }
        assert_eq!(stubs.0.len(), VertexStubs::LIMIT);
        assert!(stubs.0.iter().all(|(key, _)| key.len() == 52));
    }

    #[test]
    fn invalid_absent_and_oversized_signatures_do_not_populate_the_stub_cache() {
        let mut ps = host::stub_ps();
        let input = Container::parse(&ps.dxil).unwrap().part(FourCC::ISG1).unwrap().offset;
        let mut stubs = VertexStubs::default();
        ps.dxil[input + 4..input + 8].fill(0);
        assert_eq!(stubs.vertex(&ps).unwrap_err(), host::stub_vs(&ps).unwrap_err());

        ps.dxil[input..input + 4].copy_from_slice(b"NONE");
        assert_eq!(*stubs.vertex(&ps).unwrap(), host::stub_vs(&ps).unwrap());

        // The empty signature still decodes with trailing padding.
        ps.dxil[input..input + 4].copy_from_slice(b"ISG1");
        ps.dxil.resize(input + 8 + 16384, 0);
        let len = ps.dxil.len() as u32;
        ps.dxil[24..28].copy_from_slice(&len.to_le_bytes());
        ps.dxil[input + 4..input + 8].copy_from_slice(&16384u32.to_le_bytes());
        assert_eq!(*stubs.vertex(&ps).unwrap(), host::stub_vs(&ps).unwrap());
        assert!(stubs.0.is_empty());
    }

    #[test]
    fn workers_making_pipelines_are_bounded_by_commit_headroom() {
        // Translation alone: every logical processor, or as asked.
        assert_eq!(worker_threads(None, 32, false, false, |_| 1), 32);
        assert_eq!(worker_threads(Some(5), 32, false, false, |_| 1), 5);
        // With pipelines: the runtime's worker count at most, then the
        // commit headroom's slots.
        assert_eq!(worker_threads(None, 32, true, false, |n| n), 24);
        assert_eq!(worker_threads(None, 8, true, false, |n| n), 6);
        assert_eq!(worker_threads(None, 32, true, false, |n| n.min(3)), 3);
        assert_eq!(worker_threads(Some(64), 32, true, false, |n| n.min(4)), 4);
        // An explicit --jobs is held to the runtime's 24 workers at most too.
        assert_eq!(worker_threads(Some(64), 32, true, false, |n| n), 24);
        assert_eq!(worker_threads(Some(3), 32, true, false, |n| n), 3);
        assert_eq!(worker_threads(Some(0), 32, true, false, |_| 0), 1);
        assert_eq!(worker_threads(None, 1, false, false, |n| n), 1);
        // On an AMD card, 8 at most unless --jobs asks, as a run's workers.
        assert_eq!(worker_threads(None, 16, true, true, |n| n), 8);
        assert_eq!(worker_threads(None, 32, true, true, |n| n), 8);
        assert_eq!(worker_threads(None, 8, true, true, |n| n), 6);
        assert_eq!(worker_threads(Some(12), 32, true, true, |n| n), 12);
        assert_eq!(worker_threads(None, 32, false, true, |n| n), 32);
    }
}
