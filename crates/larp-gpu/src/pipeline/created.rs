//! Every pipeline the title creates, kept on disk as the title described
//! it with the containers of its shaders, so that the next start can make
//! the host pipeline of each before the title creates it (`make::listed`).
//!
//! The title creates its whole set while it loads, the same in every run:
//! some 60,000 in its first seconds, before its menu (54,474 vertex and
//! pixel pipelines, its 2,682 compute, 2,829 with a mesh stage), and some
//! 23,500 after the start is pressed, about 23 s before its world's first
//! frame (21,984 of them with a mesh stage: the world's materials); tens
//! more in minutes of play. It never says which of
//! them a place in the world draws with: its own are precompiled, so it
//! creates every permutation and binds what it needs. Compiled anew the
//! second batch takes minutes (3.5 of them on 32 threads) and
//! the title gives it 23 seconds; with this list they are compiled while
//! the menu shows.
//!
//! A record is one creation: its shaders by stage and container hash, then
//! the subobjects of its stream that the graphics state reads
//! (`GraphicsState::read`), as the title passed them, with an input
//! layout's elements and names written out in place of its pointers. A
//! record replayed goes through the same reading as the title's call, so
//! the list outlives a change to how those subobjects are read, and a
//! change to the translator. A subobject type the reading newly takes is
//! not in the records written before: the runs after such a change list
//! those creations again, and the files are then to be deleted for a run
//! to write anew.
//!
//! Three files beside the pipelines' blobs. [`FILE`]: [`TAG`], then each record
//! behind its length. [`SHADERS_FILE`]: the containers the records name.
//! [`QUADS_FILE`]: the keys of the pipelines a draw asked a quad mask
//! variant of, which the title says only at the draw ([`note_quad`]). A
//! run appends what the files lack; creations are told apart by the key a
//! title pipeline has across runs (`make::key_of`: the title's bytes can
//! differ in their padding). The creating thread only puts its record
//! aside ([`note`]); the files are read and written by whoever saves
//! ([`save`]: the blobs' writer, and the end). The first save indexes the
//! files a record at a time, keeping only their keys. A file's
//! reading ends at the first record that does not read (one a kill cut
//! short), and the next append writes over it.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, CString};
use std::io::{self, BufRead, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Mutex, Weak};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;
use windows::core::PCSTR;

use super::Shader;
use super::host::GraphicsState;

const FILE: &str = "created-pipelines.bin";
const TAG: &[u8; 8] = b"VICPSOS1";
/// The containers of the listed creations' shaders, each behind its length.
const SHADERS_FILE: &str = "created-shaders.bin";
const SHADERS_TAG: &[u8; 8] = b"VICPSHD1";
/// The keys of the pipelines a draw asked a quad mask variant of, a line each.
const QUADS_FILE: &str = "quad-pipelines.txt";
/// The keys of the pipelines actually drawn in earlier runs, a line each, so
/// the next launch preloads them into RAM during startup (`make::listed`).
const DRAWN_FILE: &str = "drawn-pipelines.txt";
/// The newest drawn keys the history keeps. Each kept host PSO holds its
/// driver code in RAM; upstream's report puts that at some 120 KB each, so
/// 4,096 bounds this list to roughly half a gigabyte. It is a retention
/// bound, not a claim that 4,096 covers a session's draws.
const DRAWN_MOST: usize = 4_096;
const _: () = assert!(DRAWN_MOST > 0);

/// The stages a record names, by their number in it.
const STAGES: [&str; 8] = ["vertex", "pixel", "domain", "hull", "geometry", "compute", "amplification", "mesh"];

/// The input layout's subobject type: the one whose data is pointers.
const INPUT_LAYOUT: u32 = 12;

/// One creation, taken down while the title's description is read.
pub(crate) struct Record {
    /// Per shader: its stage's number, then its container hash.
    shaders: Vec<u8>,
    count: u8,
    /// The subobjects of a stream, each as its type, its length and its
    /// data; `None` for a description that is no stream.
    state: Option<Vec<u8>>,
}

impl Record {
    pub(crate) fn new(stream: bool) -> Record {
        Record { shaders: Vec::new(), count: 0, state: stream.then(Vec::new) }
    }

    pub(crate) fn shader(&mut self, s: &Shader) {
        let (Some(stage), Ok(hash)) = (STAGES.iter().position(|&n| n == s.stage), u64::from_str_radix(&s.hash, 16))
        else {
            return;
        };
        self.shaders.push(stage as u8);
        self.shaders.extend_from_slice(&hash.to_le_bytes());
        self.count += 1;
    }

    /// Takes down a subobject the graphics state read.
    ///
    /// # Safety
    /// `at` points at a whole subobject of type `kind`, `size` bytes long.
    pub(crate) unsafe fn subobject(&mut self, kind: u32, at: *const u8, size: usize) {
        let Some(state) = &mut self.state else { return };
        let mut data = Vec::new();
        if kind == INPUT_LAYOUT {
            // SAFETY: an input layout's description lies at +8; its
            // elements and their names are the title's, alive for the call.
            unsafe {
                let layout = at.add(8).cast::<D3D12_INPUT_LAYOUT_DESC>().read_unaligned();
                if layout.pInputElementDescs.is_null() {
                    return;
                }
                let elements = std::slice::from_raw_parts(layout.pInputElementDescs, layout.NumElements as usize);
                data.extend_from_slice(&layout.NumElements.to_le_bytes());
                for e in elements {
                    let name = CStr::from_ptr(e.SemanticName.0.cast()).to_bytes();
                    data.extend_from_slice(&(name.len() as u32).to_le_bytes());
                    data.extend_from_slice(name);
                    for field in [
                        e.SemanticIndex,
                        e.Format.0 as u32,
                        e.InputSlot,
                        e.AlignedByteOffset,
                        e.InputSlotClass.0 as u32,
                        e.InstanceDataStepRate,
                    ] {
                        data.extend_from_slice(&field.to_le_bytes());
                    }
                }
            }
        } else {
            // SAFETY: the caller's subobject; its data begins at +4.
            data.extend_from_slice(unsafe { std::slice::from_raw_parts(at.add(4), size.saturating_sub(4)) });
        }
        state.extend_from_slice(&kind.to_le_bytes());
        state.extend_from_slice(&(data.len() as u32).to_le_bytes());
        state.extend_from_slice(&data);
    }

    fn body(&self) -> Vec<u8> {
        let mut body = vec![self.count];
        body.extend_from_slice(&self.shaders);
        body.push(u8::from(self.state.is_some()));
        body.extend_from_slice(self.state.as_deref().unwrap_or_default());
        body
    }
}

/// This run's creations: their keys and their shaders' hashes, and what
/// of them is not looked up in the files yet (records by key, containers
/// by hash); and the pipelines a draw asked a quad mask variant of.
#[derive(Default)]
struct Noted {
    keys: HashSet<String>,
    fresh: Vec<(String, Vec<u8>)>,
    shaders: HashSet<String>,
    // The shared shader already owns its immutable container until the end of the run.
    fresh_shaders: Vec<Arc<Shader>>,
    quads: HashSet<String>,
    fresh_quads: Vec<String>,
    drawn: HashSet<String>,
    fresh_drawn: Vec<String>,
}

static NOTED: Mutex<Option<Noted>> = Mutex::new(None);

/// The title created the pipeline with `key`, described by `record`, of
/// `shaders`: put aside for the next save, with the containers of its
/// shaders, if this run has not seen the key. Nothing is kept without a
/// cache folder.
pub(crate) fn note(key: &str, record: &Record, shaders: &[Arc<Shader>]) {
    if super::blobs::dir().is_none() {
        return;
    }
    let mut noted = NOTED.lock().unwrap_or_else(|e| e.into_inner());
    let noted = noted.get_or_insert_with(Noted::default);
    if noted.keys.insert(key.to_owned()) {
        noted.fresh.push((key.to_owned(), record.body()));
        for s in shaders {
            if noted.shaders.insert(s.hash.clone()) {
                noted.fresh_shaders.push(Arc::clone(s));
            }
        }
    }
}

/// A draw asked for the quad mask variant of the pipeline with `key`.
pub(crate) fn note_quad(key: &str) {
    if super::blobs::dir().is_none() {
        return;
    }
    let mut noted = NOTED.lock().unwrap_or_else(|e| e.into_inner());
    let noted = noted.get_or_insert_with(Noted::default);
    if noted.quads.insert(key.to_owned()) {
        noted.fresh_quads.push(key.to_owned());
    }
}

/// A draw actually bound the graphics pipeline with `key`, so future runs
/// preload its host PSO into RAM during startup.
pub(crate) fn note_drawn(key: &str) {
    if super::blobs::dir().is_none() {
        return;
    }
    let mut noted = NOTED.lock().unwrap_or_else(|e| e.into_inner());
    let noted = noted.get_or_insert_with(Noted::default);
    if noted.drawn.insert(key.to_owned()) {
        noted.fresh_drawn.push(key.to_owned());
    }
}

/// Whether anything waits for a save.
pub(crate) fn waiting() -> bool {
    NOTED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .is_some_and(|n| {
            !n.fresh.is_empty()
                || !n.fresh_shaders.is_empty()
                || !n.fresh_quads.is_empty()
                || !n.fresh_drawn.is_empty()
        })
}

/// The files as the saves of this run know them: the keys of the list's
/// records, the hashes of the stored containers, each file's length up to
/// its last whole record, and the pipelines with a quad mask variant.
struct Disk {
    keys: HashSet<String>,
    whole: u64,
    shaders: HashSet<String>,
    shaders_whole: u64,
    quads: HashSet<String>,
    drawn: HashSet<String>,
}

static DISK: Mutex<Option<Disk>> = Mutex::new(None);

const IO_BUFFER: usize = 1024 * 1024;

/// A missing file has no entries. Propagate other errors so a subsequent
/// save retries the scan before truncating either file.
fn index_file(path: &Path, tag: &[u8; 8], key: fn(&[u8]) -> Option<String>) -> io::Result<(HashSet<String>, u64)> {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok((HashSet::new(), 0)),
        Err(e) => return Err(e),
    };
    index_records(BufReader::with_capacity(IO_BUFFER, file), tag, key)
}

/// The save index leaves the record buffer in place for the next read.
fn index_records(
    input: impl Read,
    tag: &[u8; 8],
    key: fn(&[u8]) -> Option<String>,
) -> io::Result<(HashSet<String>, u64)> {
    let mut keys = HashSet::new();
    let whole = read_records(input, tag, |body| {
        let Some(key) = key(body) else { return false };
        keys.insert(key);
        true
    })?;
    Ok((keys, whole))
}

/// Only a short read ending in Ok(0) is a torn tail. Propagate actual
/// errors (even UnexpectedEof) so a failed save scan cannot truncate the file.
fn read_field(input: &mut impl Read, mut field: &mut [u8]) -> io::Result<bool> {
    while !field.is_empty() {
        match input.read(field) {
            Ok(0) => return Ok(false),
            Ok(n) => field = &mut field[n..],
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(true)
}

/// Stop before the first incomplete or rejected record. Both indexes need
/// only one copy of consecutive empty records, but every length counts.
fn read_records(
    mut input: impl Read,
    tag: &[u8; 8],
    mut accept: impl FnMut(&mut Vec<u8>) -> bool,
) -> io::Result<u64> {
    let mut header = [0; 8];
    if !read_field(&mut input, &mut header)? || &header != tag {
        return Ok(0);
    }
    let mut whole = tag.len() as u64;
    let mut body = Vec::new();
    let mut previous_empty = false;
    let mut len = [0; 4];
    while read_field(&mut input, &mut len)? {
        let len = u32::from_le_bytes(len) as usize;
        if len == 0 && previous_empty {
            whole += 4;
            continue;
        }
        previous_empty = len == 0;
        body.clear();
        // A torn length can claim up to 4 GiB. Grow large records only as
        // bytes arrive, reserving a complete buffer only for small records.
        if body.capacity() == 0 && len <= IO_BUFFER {
            body.try_reserve_exact(len).map_err(io::Error::other)?;
        }
        if input.by_ref().take(len as u64).read_to_end(&mut body)? != len || !accept(&mut body) {
            break;
        }
        whole += 4 + len as u64;
    }
    Ok(whole)
}

/// The indexes the saves of this run start from. Reading the drawn history
/// may shorten that file; `save` calls this under `DISK`.
fn load_disk(dir: &Path) -> io::Result<Disk> {
    let (keys, whole) = index_file(&dir.join(FILE), TAG, indexed_key)?;
    let (shaders, shaders_whole) = index_file(&dir.join(SHADERS_FILE), SHADERS_TAG, |body| {
        Some(blake3::hash(body).to_hex()[..16].to_owned())
    })?;
    Ok(Disk {
        keys,
        whole,
        shaders,
        shaders_whole,
        quads: read_keys(&dir.join(QUADS_FILE)),
        drawn: drawn_history(&dir.join(DRAWN_FILE)),
    })
}

/// Writes `bodies`, each behind its length, at `whole` of the file at
/// `path` (behind `tag` in a new file); the file's length then.
fn append<'a>(path: &Path, whole: u64, tag: &[u8; 8], bodies: impl Iterator<Item = &'a [u8]>) -> std::io::Result<u64> {
    let mut file = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(path)?;
    file.set_len(whole)?;
    file.seek(SeekFrom::End(0))?;
    let mut out = BufWriter::with_capacity(IO_BUFFER, file);
    if whole == 0 {
        out.write_all(tag)?;
    }
    for body in bodies {
        let len = u32::try_from(body.len()).map_err(|_| std::io::ErrorKind::InvalidInput)?;
        out.write_all(&len.to_le_bytes())?;
        out.write_all(body)?;
    }
    out.flush()?;
    out.get_ref().sync_data()?;
    out.stream_position()
}

/// Keep the text lists streaming too. Repeated lines after a failed
/// append are harmless because the reader collects them into a set.
fn append_keys(path: &Path, keys: &[String]) -> io::Result<()> {
    let mut file = std::fs::OpenOptions::new().create(true).read(true).append(true).open(path)?;
    // A kill can cut the last line short. End it so the next key stands
    // alone, preserving even a complete key missing only its newline.
    let torn = file.seek(SeekFrom::End(0))? > 0 && {
        file.seek(SeekFrom::End(-1))?;
        let mut last = [0];
        file.read_exact(&mut last)?;
        last != [b'\n']
    };
    let mut out = BufWriter::new(file);
    if torn {
        out.write_all(b"\n")?;
    }
    for key in keys {
        writeln!(out, "{key}")?;
    }
    out.flush()
}

fn read_keys(path: &Path) -> HashSet<String> {
    let Ok(file) = std::fs::File::open(path) else { return HashSet::new() };
    read_key_lines(BufReader::new(file))
}

// Adapted from hodenbaer #1521 (dd6bfd84), following HailLucifer666 #1090.
fn read_key_lines(mut reader: impl BufRead) -> HashSet<String> {
    // Both files contain the 32 lowercase hex digits of key_of or quad_key.
    // A corrupt line must neither end the scan at an invalid UTF-8 byte nor
    // grow the line buffer indefinitely. Accept LF, CRLF and a whole final
    // key without a terminator. Stop on a real read error.
    const MAX_LINE: usize = 32 + 2 + 1; // key, CRLF, and one byte to detect an overlong line
    let mut keys = HashSet::new();
    let mut buf = Vec::with_capacity(MAX_LINE);
    loop {
        buf.clear();
        match (&mut reader).take(MAX_LINE as u64).read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => break,
            Ok(MAX_LINE) => {
                if !buf.ends_with(b"\n") && reader.skip_until(b'\n').is_err() {
                    break;
                }
                continue;
            }
            Ok(_) => {}
        }
        let line = buf.strip_suffix(b"\r\n").or_else(|| buf.strip_suffix(b"\n")).unwrap_or(&buf);
        if line.len() == 32 && line.iter().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            let key = std::str::from_utf8(line).expect("ASCII hex");
            if !keys.contains(key) {
                keys.insert(key.to_owned());
            }
        }
    }
    keys
}

/// The newest [`DRAWN_MOST`] keys a drawn history holds, by each key's last
/// line. A file with duplicate lines or more than that many keys is written
/// anew with exactly those, so an install's history stays bounded and its
/// next start does not read or preload keys no recent run drew. A failed
/// rewrite keeps the old file: the returned set is still bounded, and the
/// next start tries again.
fn drawn_history(path: &Path) -> HashSet<String> {
    let Ok(file) = std::fs::File::open(path) else { return HashSet::new() };
    let lines: Vec<String> = BufReader::new(file)
        .lines()
        .filter_map(Result::ok)
        .filter(|line| is_drawn_key(line))
        .collect();
    let mut kept: Vec<String> = Vec::with_capacity(DRAWN_MOST.min(lines.len()));
    let mut seen = HashSet::new();
    for line in lines.iter().rev() {
        if kept.len() == DRAWN_MOST {
            break;
        }
        if seen.insert(line.clone()) {
            kept.push(line.clone());
        }
    }
    if lines.len() > kept.len() {
        kept.reverse();
        if let Err(e) = write_whole(path, &kept) {
            tracing::warn!(error = %e, path = %path.display(), "drawn pipelines: the history is not shortened");
        }
    }
    kept.into_iter().collect()
}

/// Whether `line` is one drawn key: `make::key_of` writes 32 lower-case hex
/// digits. A killed append can merge two keys into one 64-digit line, and a
/// torn one is shorter: both are dropped, not kept as keys no pipeline has.
fn is_drawn_key(line: &str) -> bool {
    line.len() == 32 && line.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Writes `keys`, a line each, to a temporary file beside `path` and renames
/// it over, so a kill leaves either the old history or the new one, never a
/// torn one. The temporary name carries the process id: a stale file from a
/// killed run is never reused.
fn write_whole(path: &Path, keys: &[String]) -> io::Result<()> {
    let temporary = path.with_extension(format!("tmp-{}", std::process::id()));
    // A file of this name can only be a killed run's: no live process shares
    // this pid. Remove it before `create` truncates it.
    let _ = std::fs::remove_file(&temporary);
    let written = (|| {
        let mut out = BufWriter::new(std::fs::File::create(&temporary)?);
        for key in keys {
            writeln!(out, "{key}")?;
        }
        out.flush()?;
        out.get_ref().sync_data()?;
        drop(out);
        std::fs::rename(&temporary, path)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    written
}

/// Appends the containers and creations the files lack, and every drawn key
/// this run (so the drawn history holds each key's last draw). The containers
/// first, so that the list names no shader the store has not. How many
/// creations it wrote and how many the list holds then; `None` with no cache
/// folder or nothing put aside. What a failed write leaves unwritten is put
/// aside again.
pub(crate) fn save() -> Option<std::io::Result<(usize, usize)>> {
    let dir = super::blobs::dir()?;
    // Held over the writes: one save at a time.
    let mut disk = DISK.lock().unwrap_or_else(|e| e.into_inner());
    let disk = match disk.as_mut() {
        Some(disk) => disk,
        None if !waiting() => return None,
        // A metadata checkpoint can beat the first blob writer, and some
        // drivers never return a blob. The history needs its own directory.
        None => match std::fs::create_dir_all(dir).and_then(|()| load_disk(dir)) {
            Ok(index) => disk.insert(index),
            Err(e) => return Some(Err(e)),
        },
    };
    let (fresh, fresh_shaders, fresh_quads, fresh_drawn) = {
        let mut noted = NOTED.lock().unwrap_or_else(|e| e.into_inner());
        let noted = noted.as_mut()?;
        (
            std::mem::take(&mut noted.fresh),
            std::mem::take(&mut noted.fresh_shaders),
            std::mem::take(&mut noted.fresh_quads),
            std::mem::take(&mut noted.fresh_drawn),
        )
    };
    if fresh.is_empty() && fresh_shaders.is_empty() && fresh_quads.is_empty() && fresh_drawn.is_empty() {
        return None;
    }
    let new_shaders: Vec<_> = fresh_shaders.into_iter().filter(|s| !disk.shaders.contains(&s.hash)).collect();
    let new: Vec<_> = fresh.into_iter().filter(|(key, _)| !disk.keys.contains(key)).collect();
    let new_quads: Vec<_> = fresh_quads.into_iter().filter(|key| !disk.quads.contains(key)).collect();
    // A key drawn this run is appended even when an earlier run already
    // wrote it: the file's order is then each key's last draw, which is what
    // `drawn_history` keeps the newest of.
    let new_drawn: Vec<_> = fresh_drawn;
    let put_back = |new_shaders, new, new_quads: Vec<String>, new_drawn: Vec<String>| {
        if let Some(noted) = NOTED.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            noted.fresh_shaders.extend::<Vec<_>>(new_shaders);
            noted.fresh.extend::<Vec<_>>(new);
            noted.fresh_quads.extend(new_quads);
            noted.fresh_drawn.extend(new_drawn);
        }
    };
    if !new_shaders.is_empty() {
        let bodies = new_shaders.iter().map(|s| s.container.as_slice());
        match append(&dir.join(SHADERS_FILE), disk.shaders_whole, SHADERS_TAG, bodies) {
            Ok(whole) => {
                disk.shaders_whole = whole;
                disk.shaders.extend(new_shaders.into_iter().map(|s| s.hash.clone()));
            }
            Err(e) => {
                put_back(new_shaders, new, new_quads, new_drawn);
                return Some(Err(e));
            }
        }
    }
    if !new.is_empty() {
        match append(&dir.join(FILE), disk.whole, TAG, new.iter().map(|(_, body)| body.as_slice())) {
            Ok(whole) => disk.whole = whole,
            Err(e) => {
                put_back(Vec::new(), new, new_quads, new_drawn);
                return Some(Err(e));
            }
        }
    }
    let count = new.len();
    disk.keys.extend(new.into_iter().map(|(key, _)| key));
    if !new_quads.is_empty() {
        match append_keys(&dir.join(QUADS_FILE), &new_quads) {
            Ok(()) => disk.quads.extend(new_quads),
            Err(e) => {
                put_back(Vec::new(), Vec::new(), new_quads, new_drawn);
                return Some(Err(e));
            }
        }
    }
    if !new_drawn.is_empty() {
        match append_keys(&dir.join(DRAWN_FILE), &new_drawn) {
            Ok(()) => disk.drawn.extend(new_drawn),
            Err(e) => {
                put_back(Vec::new(), Vec::new(), Vec::new(), new_drawn);
                return Some(Err(e));
            }
        }
    }
    Some(Ok((count, disk.keys.len())))
}

// Bound both the payload and the number of records awaiting hashing.
// Duplicate containers can be released between batches, even in a long file.
const BATCH_BYTES: usize = 16 * IO_BUFFER;
const BATCH_RECORDS: usize = 4096;

fn parse_shaders(
    input: impl Read,
    needed: Option<&HashSet<&str>>,
) -> io::Result<(HashMap<String, StoredShader>, u64)> {
    let mut stored = HashMap::new();
    let mut batch = Vec::new();
    let mut bytes = 0;
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
    let whole = read_records(input, SHADERS_TAG, |body| {
        // Do not pin spare capacity from incremental growth in a shared shader.
        body.shrink_to_fit();
        bytes += body.len();
        batch.push(std::mem::take(body));
        if batch.len() == BATCH_RECORDS || bytes >= BATCH_BYTES {
            index_shader_batch(&mut stored, &mut batch, bytes, threads, needed);
            bytes = 0;
        }
        true
    })?;
    index_shader_batch(&mut stored, &mut batch, bytes, threads, needed);
    Ok((stored, whole))
}

/// Hash large batches in parallel, then insert in file order. A repeated
/// short key must always select the last complete record, even across batches.
fn index_shader_batch(
    stored: &mut HashMap<String, StoredShader>,
    batch: &mut Vec<Vec<u8>>,
    bytes: usize,
    max_threads: usize,
    needed: Option<&HashSet<&str>>,
) {
    let mut insert = |hash: blake3::Hash, container| {
        let hex = hash.to_hex();
        let key = &hex[..16];
        if needed.is_none_or(|keys| keys.contains(key)) {
            stored.insert(key.to_owned(), StoredShader::Bytes(hash, container));
        }
    };
    let threads = max_threads.min(batch.len() / 64);
    if threads <= 1 || bytes < 256 * 1024 {
        for container in batch.drain(..) {
            insert(blake3::hash(&container), container);
        }
        return;
    }

    let chunk_size = (batch.len() / (threads * 4)).clamp(16, 256);
    let mut hashes: Vec<Vec<blake3::Hash>> = vec![Vec::new(); batch.len().div_ceil(chunk_size)];
    let work = Mutex::new(batch.chunks(chunk_size).zip(&mut hashes));
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| loop {
                let Some((chunk, output)) = work.lock().unwrap_or_else(|e| e.into_inner()).next() else {
                    break;
                };
                output.extend(chunk.iter().map(|container| blake3::hash(container)));
            });
        }
    });
    for (container, hash) in batch.drain(..).zip(hashes.into_iter().flatten()) {
        insert(hash, container);
    }
}

/// A listed shader may be used by thousands of pipelines. The listing thread
/// hands over its bytes once and caches the shared shader for this replay.
/// The short key identifies a record in this file. The shared table still
/// compares full content hashes with shaders supplied by the title.
pub(crate) enum StoredShader {
    Bytes(blake3::Hash, Vec<u8>),
    Shared(Arc<Shader>),
}

impl StoredShader {
    pub(crate) fn resolve(&mut self, stage: &'static str) -> Arc<Shader> {
        match self {
            Self::Shared(shader) => Arc::clone(shader),
            Self::Bytes(hash, bytes) => {
                let shader = super::shared_shader(stage, *hash, Cow::Owned(std::mem::take(bytes)));
                *self = Self::Shared(Arc::clone(&shader));
                shader
            }
        }
    }
}

/// The container of every shader a listed creation names, by its hash as
/// logged; empty with no cache folder or no file.
pub(crate) fn containers() -> HashMap<String, StoredShader> {
    load_containers(None)
}

/// Keep only requested containers between batches. Later records can
/// replace an earlier short hash, so a nonempty request scans to the end.
pub(crate) fn selected_containers(needed: &HashSet<&str>) -> HashMap<String, StoredShader> {
    if needed.is_empty() {
        return HashMap::new();
    }
    load_containers(Some(needed))
}

fn load_containers(needed: Option<&HashSet<&str>>) -> HashMap<String, StoredShader> {
    let Some(dir) = super::blobs::dir() else { return HashMap::new() };
    let Ok(file) = std::fs::File::open(dir.join(SHADERS_FILE)) else { return HashMap::new() };
    parse_shaders(BufReader::with_capacity(IO_BUFFER, file), needed).unwrap_or_default().0
}

#[cfg(test)]
mod replay_tests {
    use super::*;

    fn push(file: &mut Vec<u8>, bytes: &[u8]) {
        file.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        file.extend_from_slice(bytes);
    }

    fn container<'a>(stored: &'a HashMap<String, StoredShader>, bytes: &[u8]) -> &'a [u8] {
        let hash = blake3::hash(bytes);
        let StoredShader::Bytes(full, body) = &stored[&hash.to_hex()[..16]] else {
            panic!("replay should resolve shaders lazily");
        };
        assert_eq!(*full, hash);
        assert_eq!(body, bytes);
        body
    }

    #[test]
    fn replay_stops_at_every_torn_header_length_and_body() {
        let mut file = SHADERS_TAG.to_vec();
        let mut ends = vec![file.len()];
        let records = [b"first".as_slice(), b"", b"second", b"first"];
        for bytes in records {
            push(&mut file, bytes);
            ends.push(file.len());
        }
        for end in 0..=file.len() {
            let (stored, whole) = parse_shaders(&file[..end], None).unwrap();
            let complete = ends.partition_point(|&size| size <= end);
            assert_eq!(whole, ends[..complete].last().copied().unwrap_or(0) as u64);
            let bodies = &records[..complete.saturating_sub(1)];
            assert_eq!(stored.len(), bodies.len().min(3));
            for bytes in bodies {
                container(&stored, bytes);
            }
        }
        file[0] ^= 1;
        let (stored, whole) = parse_shaders(file.as_slice(), None).unwrap();
        assert!(stored.is_empty());
        assert_eq!(whole, 0);
    }

    #[test]
    fn selected_replay_keeps_only_requested_complete_containers() {
        assert!(selected_containers(&HashSet::new()).is_empty());
        let mut file = SHADERS_TAG.to_vec();
        push(&mut file, b"unused");
        push(&mut file, b"wanted");
        let complete = file.len();
        push(&mut file, b"last");
        let wanted = blake3::hash(b"wanted").to_hex();
        let last = blake3::hash(b"last").to_hex();
        let absent = blake3::hash(b"absent").to_hex();
        let needed = HashSet::from([&wanted[..16], &last[..16], &absent[..16]]);
        for end in 0..=file.len() {
            let (selected, whole) = parse_shaders(&file[..end], Some(&needed)).unwrap();
            let (_, unfiltered_whole) = parse_shaders(&file[..end], None).unwrap();
            assert_eq!(whole, unfiltered_whole);
            assert_eq!(selected.len(), usize::from(end >= complete) + usize::from(end == file.len()));
            if end >= complete {
                container(&selected, b"wanted");
            }
            if end == file.len() {
                container(&selected, b"last");
            }
        }
    }

    #[test]
    fn empty_runs_count_every_length_and_keep_their_place_in_file_order() {
        let mut file = SHADERS_TAG.to_vec();
        file.resize(file.len() + 4 * 65536, 0);
        push(&mut file, b"middle");
        push(&mut file, b"");
        push(&mut file, b"");
        let end = file.len();
        file.extend_from_slice(&[0; 3]);

        let mut seen = Vec::new();
        let whole = read_records(file.as_slice(), SHADERS_TAG, |body| {
            seen.push(std::mem::take(body));
            true
        })
        .unwrap();
        assert_eq!(whole, end as u64);
        assert_eq!(seen, [b"".as_slice(), b"middle", b""]);
        let (stored, whole) = parse_shaders(file.as_slice(), None).unwrap();
        assert_eq!(whole, end as u64);
        assert_eq!(stored.len(), 2);
        container(&stored, b"");
        container(&stored, b"middle");

        // An empty pipeline is invalid. Do not skip ahead to a later valid record.
        let mut pipelines = TAG.to_vec();
        push(&mut pipelines, b"");
        push(&mut pipelines, &Record::new(false).body());
        let (keys, saved) = index_records(pipelines.as_slice(), TAG, indexed_key).unwrap();
        assert!(keys.is_empty());
        assert_eq!(saved, TAG.len() as u64);
    }

    #[test]
    fn large_records_cross_buffers_and_read_errors_discard_partial_results() {
        struct Failed(io::ErrorKind);
        impl Read for Failed {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(self.0.into())
            }
        }

        let mut file = SHADERS_TAG.to_vec();
        for _ in 0..BATCH_RECORDS {
            push(&mut file, b"previous");
        }
        let previous = file.len();
        let bytes = vec![42; IO_BUFFER + 3];
        push(&mut file, &bytes);
        let (stored, whole) = parse_shaders(BufReader::with_capacity(31, file.as_slice()), None).unwrap();
        assert_eq!(whole, file.len() as u64);
        assert_eq!(stored.len(), 2);
        container(&stored, b"previous");
        container(&stored, &bytes);
        let hash = blake3::hash(b"previous").to_hex();
        let needed = HashSet::from([&hash[..16]]);
        for kind in [io::ErrorKind::PermissionDenied, io::ErrorKind::UnexpectedEof] {
            for end in [3, previous + 1, file.len() - 1, file.len()] {
                for filter in [None, Some(&needed)] {
                    let error = parse_shaders(file[..end].chain(Failed(kind)), filter).err().unwrap();
                    assert_eq!(error.kind(), kind);
                }
            }
        }
    }

    #[test]
    fn parallel_hashes_keep_the_last_buffer_for_each_key_across_batches() {
        let hash = blake3::hash(&[0; 2048]).to_hex();
        let needed = HashSet::from([&hash[..16]]);
        for (filter, count) in [(None, 128), (Some(&needed), 1)] {
            let mut stored = HashMap::new();
            for _ in 0..2 {
                let mut batch: Vec<_> = (0..257).map(|i| vec![(i % 128) as u8; 2048]).collect();
                // Equal bytes have equal hashes. Track allocations to tell which copy won.
                let last = batch.last().unwrap().as_ptr();
                index_shader_batch(&mut stored, &mut batch, 257 * 2048, 4, filter);
                assert!(batch.is_empty());
                assert_eq!(stored.len(), count);
                assert_eq!(container(&stored, &[0; 2048]).as_ptr(), last);
                for i in 1..count {
                    container(&stored, &[i as u8; 2048]);
                }
            }
        }
    }

    #[test]
    fn replay_hands_off_the_container_once_and_shares_the_result() {
        let bytes = b"stored vertex shader for replay".to_vec();
        let ptr = bytes.as_ptr();
        let mut stored = StoredShader::Bytes(blake3::hash(&bytes), bytes);

        let first = stored.resolve("vertex");
        assert_eq!(first.container.as_ptr(), ptr);
        assert!(matches!(&stored, StoredShader::Shared(shader) if Arc::ptr_eq(shader, &first)));
        let again = stored.resolve("pixel");
        assert!(Arc::ptr_eq(&again, &first));
        assert_eq!(again.stage, "vertex");

        let live = super::super::shader("vertex", b"stored vertex shader for replay");
        assert!(Arc::ptr_eq(&live, &first));
    }

    #[test]
    fn replay_reuses_a_title_shader_and_discards_the_duplicate_bytes() {
        let mut bytes = b"shader already supplied by title".to_vec();
        let live = super::super::shader("pixel", &bytes);
        let mut stored = StoredShader::Bytes(blake3::hash(&bytes), bytes.clone());
        bytes.fill(0);

        let replayed = stored.resolve("compute");
        assert_eq!(replayed.stage, "pixel");
        assert!(Arc::ptr_eq(&live, &replayed));
        assert_eq!(replayed.container, b"shader already supplied by title");
        assert!(matches!(stored, StoredShader::Shared(_)));
    }
}

/// The keys of the pipelines a draw of some run asked a quad mask variant
/// of.
pub(crate) fn quads() -> HashSet<String> {
    let Some(dir) = super::blobs::dir() else { return HashSet::new() };
    read_keys(&dir.join(QUADS_FILE))
}

/// The keys of the graphics pipelines actually drawn in earlier runs: the
/// newest [`DRAWN_MOST`], and a file with older or repeated lines is written
/// anew with those. Held under this process's save lock: [`save`] appends to
/// the same file, and a rewrite that renamed over a key just appended would
/// lose it. Two instances sharing one cache folder are not coordinated;
/// each shortens the file at its start.
pub(crate) fn drawn() -> HashSet<String> {
    let Some(dir) = super::blobs::dir() else { return HashSet::new() };
    let _disk = DISK.lock().unwrap_or_else(|e| e.into_inner());
    drawn_history(&dir.join(DRAWN_FILE))
}

type Shaders = Vec<(&'static str, String)>;

/// One creation read back from the file.
pub(crate) struct Listed {
    /// Stage and container hash, as `Shader` has them.
    pub(crate) shaders: Shaders,
    /// Validated subobjects in file order. An empty stream is distinct from no stream.
    state: Option<Rc<Stream>>,
}

#[cfg(test)]
pub(super) fn replay_record(record: &Record) -> Listed {
    listed(&record.body(), &mut HashMap::new()).unwrap()
}

/// Adapted from @frizzynero's Whiskey v0.1.1. A previous draw predicts
/// alternate state only for the *entire* ordered set of graphics stages.
/// Collect families before selecting so a late draw can seed an earlier
/// creation. Borrow the names and return only bounded, distinct PSO keys.
pub(super) fn sibling_keys(list: &[Listed], drawn: &HashSet<String>, limit: usize) -> HashSet<String> {
    if limit == 0 || drawn.is_empty() {
        return HashSet::new();
    }
    let families: HashSet<_> = list.iter()
        .filter(|r| r.shaders.iter().any(|(stage, _)| *stage == "pixel") && drawn.contains(&r.key()))
        .map(|r| r.shaders.as_slice())
        .collect();
    let mut keys = HashSet::new();
    for record in list {
        if families.contains(record.shaders.as_slice()) {
            let key = record.key();
            if !drawn.contains(&key) && keys.insert(key) && keys.len() == limit {
                break;
            }
        }
    }
    keys
}

/// The reader shares byte-identical streams within one file. A pending
/// pipeline keeps the decoded state alive. The index only needs a weak
/// reference so a key lookup alone never pins a full description.
struct Stream {
    bytes: Box<[u8]>,
    decoded: std::cell::RefCell<Weak<GraphicsState>>,
}

impl Stream {
    fn new(bytes: &[u8]) -> Rc<Self> {
        Rc::new(Self { bytes: Box::from(bytes), decoded: Default::default() })
    }

    fn decode(bytes: &[u8]) -> Option<GraphicsState> {
        let mut at = Reader(bytes);
        let mut graphics = GraphicsState::default();
        while !at.0.is_empty() {
            let (kind, data) = at.subobject()?;
            if kind == INPUT_LAYOUT {
                let Some((names, elements)) = input_layout(data) else { continue };
                let layout =
                    D3D12_INPUT_LAYOUT_DESC { pInputElementDescs: elements.as_ptr(), NumElements: elements.len() as u32 };
                let mut subobject = [0u64; 3];
                subobject[0] = u64::from(kind);
                // SAFETY: the layout fits at +8 of the 24 bytes; the state
                // copies the elements and their names (`names` and
                // `elements` live until after the call).
                unsafe {
                    subobject.as_mut_ptr().cast::<u8>().add(8).cast::<D3D12_INPUT_LAYOUT_DESC>().write_unaligned(layout);
                    graphics.read(kind, subobject.as_ptr().cast());
                }
                drop(names);
            } else {
                // The type, then the data as the title had it at +4; the
                // room of the largest subobject, so a short record reads
                // zeros.
                let mut subobject = [0u8; 4 + 336];
                subobject[..4].copy_from_slice(&kind.to_le_bytes());
                let len = data.len().min(336);
                subobject[4..4 + len].copy_from_slice(&data[..len]);
                // SAFETY: a whole subobject of any type the state reads.
                unsafe { graphics.read(kind, subobject.as_ptr()) };
            }
        }
        Some(graphics)
    }
}

impl Listed {
    pub(crate) fn graphics(&self) -> Option<Arc<GraphicsState>> {
        let stream = self.state.as_ref()?;
        if let Some(state) = stream.decoded.borrow().upgrade() {
            return Some(state);
        }
        let state = Arc::new(Stream::decode(&stream.bytes)?);
        if Rc::strong_count(stream) > 1 {
            stream.decoded.replace(Arc::downgrade(&state));
        }
        Some(state)
    }

    /// The key the title pipeline has across runs (`make::key_of`).
    pub(crate) fn key(&self) -> String {
        // Decode by value so key-only scans leave no Arc allocations behind.
        let graphics = self.state.as_ref().and_then(|stream| Stream::decode(&stream.bytes));
        record_key(&self.shaders, graphics.as_ref())
    }
}

/// An input layout's names and elements from a record's data.
fn input_layout(data: &[u8]) -> Option<(Vec<CString>, Vec<D3D12_INPUT_ELEMENT_DESC>)> {
    let mut at = Reader(data);
    let count = at.u32()?;
    let mut names = Vec::new();
    let mut fields = Vec::new();
    for _ in 0..count {
        let len = at.u32()? as usize;
        names.push(CString::new(at.bytes(len)?).ok()?);
        fields.push([at.u32()?, at.u32()?, at.u32()?, at.u32()?, at.u32()?, at.u32()?]);
    }
    let elements = names
        .iter()
        .zip(fields)
        .map(|(name, f)| D3D12_INPUT_ELEMENT_DESC {
            SemanticName: PCSTR(name.as_ptr().cast()),
            SemanticIndex: f[0],
            Format: DXGI_FORMAT(f[1] as i32),
            InputSlot: f[2],
            AlignedByteOffset: f[3],
            InputSlotClass: D3D12_INPUT_CLASSIFICATION(f[4] as i32),
            InstanceDataStepRate: f[5],
        })
        .collect();
    Some((names, elements))
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn bytes(&mut self, len: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(len)?;
        self.0 = rest;
        Some(taken)
    }

    fn subobject(&mut self) -> Option<(u32, &'a [u8])> {
        let kind = self.u32()?;
        let len = self.u32()?;
        Some((kind, self.bytes(len as usize)?))
    }

    fn u8(&mut self) -> Option<u8> {
        self.bytes(1).map(|b| b[0])
    }

    fn u32(&mut self) -> Option<u32> {
        self.bytes(4).and_then(|b| b.try_into().ok()).map(u32::from_le_bytes)
    }

    /// The record stores the 16 hex digits as a little-endian u64.
    fn shader_hash(&mut self) -> Option<String> {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let bytes = self.bytes(8)?;
        let mut hash = String::with_capacity(16);
        for &byte in bytes.iter().rev() {
            hash.push(HEX[(byte >> 4) as usize] as char);
            hash.push(HEX[(byte & 15) as usize] as char);
        }
        Some(hash)
    }
}

/// Both readers use the same header. The remaining bytes belong to the stream.
fn header(body: &[u8]) -> Option<(Shaders, Option<&[u8]>)> {
    let mut at = Reader(body);
    let count = at.u8()?;
    let mut shaders = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        let stage = *STAGES.get(usize::from(at.u8()?))?;
        shaders.push((stage, at.shader_hash()?));
    }
    Some((shaders, (at.u8()? != 0).then_some(at.0)))
}

fn record_key(shaders: &[(&str, String)], graphics: Option<&GraphicsState>) -> String {
    super::make::key_of(shaders.iter().map(|(stage, hash)| (*stage, hash.as_str())), graphics)
}

/// Reject incomplete subobjects before decoding can probe target formats.
fn validate_stream(bytes: &[u8]) -> Option<()> {
    let mut at = Reader(bytes);
    while !at.0.is_empty() {
        at.subobject()?;
    }
    Some(())
}

/// The save index and Balanced preparation need the key but do not replay
/// the graphics state. Decode from the current record without retaining it.
fn keyed_shaders(body: &[u8]) -> Option<(String, Shaders)> {
    let (shaders, bytes) = header(body)?;
    let graphics = match bytes {
        Some(bytes) => {
            validate_stream(bytes)?;
            Some(Stream::decode(bytes)?)
        }
        None => None,
    };
    Some((record_key(&shaders, graphics.as_ref()), shaders))
}

fn indexed_key(body: &[u8]) -> Option<String> {
    keyed_shaders(body).map(|(key, _)| key)
}

fn history() -> Option<BufReader<std::fs::File>> {
    let file = std::fs::File::open(super::blobs::dir()?.join(FILE)).ok()?;
    Some(BufReader::with_capacity(IO_BUFFER, file))
}

fn read_selected(
    input: impl Read,
    mut include: impl FnMut(&str) -> bool,
) -> io::Result<HashSet<String>> {
    let mut needed = HashSet::new();
    read_records(input, TAG, |body| {
        let Some((key, shaders)) = keyed_shaders(body) else {
            return false;
        };
        if include(&key) {
            needed.extend(shaders.into_iter().map(|(_, hash)| hash));
        }
        true
    })?;
    Ok(needed)
}

/// Shader hashes needed by at least one selected pipeline.
pub(super) fn selected_shaders(include: impl FnMut(&str) -> bool) -> HashSet<String> {
    let Some(input) = history() else {
        return HashSet::new();
    };
    read_selected(input, include).unwrap_or_default()
}

fn listed(body: &[u8], streams: &mut HashMap<u64, Rc<Stream>>) -> Option<Listed> {
    let (shaders, bytes) = header(body)?;
    let state = if let Some(bytes) = bytes {
        use std::hash::BuildHasher;
        // Hash the full stream only once, even on a miss or table resize.
        // A collision may displace an entry, never change a listed stream.
        let hash = streams.hasher().hash_one(bytes);
        if let Some(stream) = streams.get(&hash).filter(|s| s.bytes.as_ref() == bytes) {
            Some(Rc::clone(stream))
        } else {
            // Only complete streams survive reuse of the record buffer.
            validate_stream(bytes)?;
            let stream = Stream::new(bytes);
            streams.insert(hash, Rc::clone(&stream));
            Some(stream)
        }
    } else {
        None
    };
    Some(Listed { shaders, state })
}

/// Replay keeps the creations in file order through the last whole record.
fn read_list(input: impl Read) -> io::Result<(Vec<Listed>, u64)> {
    let mut streams = HashMap::new();
    let mut records = Vec::new();
    let whole = read_records(input, TAG, |body| {
        let Some(record) = listed(body, &mut streams) else {
            return false;
        };
        records.push(record);
        true
    })?;
    Ok((records, whole))
}

#[cfg(test)]
fn parse(bytes: &[u8]) -> (Vec<Listed>, u64) {
    read_list(bytes).unwrap()
}

#[cfg(test)]
mod stream_tests {
    use super::*;

    fn push(file: &mut Vec<u8>, shader: u64, state: Option<&[u8]>) {
        let mut record = Record::new(state.is_some());
        record.count = 1;
        record.shaders.push(0);
        record.shaders.extend_from_slice(&shader.to_le_bytes());
        record.state = state.map(<[u8]>::to_vec);
        let body = record.body();
        file.extend_from_slice(&(body.len() as u32).to_le_bytes());
        file.extend_from_slice(&body);
    }

    fn subobject(kind: u32, data: &[u8]) -> Vec<u8> {
        let mut out = kind.to_le_bytes().to_vec();
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        out
    }

    #[test]
    #[ignore = "run alone with LARP_WARP=1 and a private LARP_TEST_COMPUTE_CONTAINER"]
    fn warp_preparation_keeps_drawn_history_without_opening_hardware() {
        use crate::shader_cache as cache;
        assert_eq!(std::env::var("LARP_WARP").as_deref(), Ok("1"));
        let bytes = std::fs::read(std::env::var_os("LARP_TEST_COMPUTE_CONTAINER").unwrap()).unwrap();
        let root = std::env::temp_dir().join(format!("larp-warp-history-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let mut file = TAG.to_vec();
        push(&mut file, 1, Some(&[]));
        // A torn subobject after a target requiring a format probe must
        // reject the entire record before any hardware lookup.
        let mut targets = [0u8; 36];
        targets[..4].copy_from_slice(&86u32.to_le_bytes());
        targets[32..].copy_from_slice(&1u32.to_le_bytes());
        let mut invalid = subobject(15, &targets);
        invalid.push(0);
        push(&mut file, 2, Some(&invalid));
        let list = parse(&file).0;
        assert_eq!(list.len(), 1);
        std::fs::write(root.join(FILE), file).unwrap();
        std::fs::write(root.join(DRAWN_FILE), list[0].key()).unwrap();
        super::super::use_pipeline_cache(root.clone());
        cache::use_shader_cache(root.join("shaders"));
        crate::shader_replace::open().unwrap();
        let _warp = cache::pipeline_host().unwrap();
        assert!(!crate::host::hardware_host_attempted());
        let needed = super::super::drawn_shaders_to_prepare();
        assert!(needed.contains(&list[0].shaders[0].1));
        let probed_history = crate::host::hardware_host_attempted();
        let cold = cache::warm_container(&bytes).unwrap();
        assert_eq!(cold.dxil, cache::warm_container(&bytes).unwrap().dxil);
        assert_eq!(cache::stats(), (1, 1));
        std::fs::remove_dir_all(root).unwrap();
        assert!(!probed_history, "drawn manifest opened hardware");
        assert!(!crate::host::hardware_host_attempted(), "translation cache opened hardware");
    }

    #[test]
    fn selected_shaders_keep_all_hash_digits_and_stop_at_invalid_records() {
        let mut file = TAG.to_vec();
        push(&mut file, 0x0123_4567_89ab_cdef, None);
        push(&mut file, 0, Some(&[1, 2, 3]));
        push(&mut file, 42, None);
        assert_eq!(
            read_selected(file.as_slice(), |_| true).unwrap(),
            HashSet::from(["0123456789abcdef".to_owned()])
        );
    }

    #[test]
    fn history_selection_matches_replay_at_every_truncation() {
        let mut file = TAG.to_vec();
        push(&mut file, 1, None);
        push(&mut file, 1, Some(&[]));
        push(&mut file, 2, Some(&subobject(9, &42u32.to_le_bytes())));
        push(&mut file, 2, Some(&subobject(9, &42u32.to_le_bytes())));
        push(&mut file, 3, None);
        let records = parse(&file).0;
        let selected = [records[1].key(), records[2].key()];
        for len in 0..=file.len() {
            let bytes = &file[..len];
            let (items, whole) = read_list(BufReader::with_capacity(3, bytes)).unwrap();
            let (_, saved) = index_records(bytes, TAG, indexed_key).unwrap();
            assert_eq!(whole, saved);
            let expected: HashSet<_> = items
                .into_iter()
                .filter(|item| selected.contains(&item.key()))
                .flat_map(|item| item.shaders.into_iter().map(|(_, hash)| hash))
                .collect();
            let got = read_selected(BufReader::with_capacity(3, bytes), |key| {
                selected.iter().any(|s| s == key)
            })
            .unwrap();
            assert_eq!(got, expected, "length {len}");
        }
    }

    #[test]
    fn history_read_errors_discard_partial_results() {
        struct Failed;
        impl Read for Failed {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::ErrorKind::UnexpectedEof.into())
            }
        }
        let mut file = TAG.to_vec();
        push(&mut file, 1, None);
        assert!(read_list(file.as_slice().chain(Failed)).is_err());
        assert!(read_selected(file.as_slice().chain(Failed), |_| true).is_err());
        file.extend_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(parse(&file).0.len(), 1);
        assert_eq!(read_selected(file.as_slice(), |_| true).unwrap().len(), 1);
    }

    #[test]
    fn a_hash_match_never_substitutes_a_different_stream() {
        use std::hash::BuildHasher;
        let mut streams = HashMap::new();
        let stream = subobject(9, &42u32.to_le_bytes());
        let mut record = Record::new(true);
        record.state = Some(stream.clone());
        let hash = streams.hasher().hash_one(stream.as_slice());
        let other = Stream::new(&subobject(9, &17u32.to_le_bytes()));
        streams.insert(hash, Rc::clone(&other));
        let body = record.body();
        let item = listed(&body, &mut streams).unwrap();
        assert_eq!(item.state.as_ref().unwrap().bytes.as_ref(), stream);
        assert!(!Rc::ptr_eq(item.state.as_ref().unwrap(), &other));
        assert_eq!(item.key(), indexed_key(&body).unwrap());
    }

    #[test]
    fn sibling_selection_is_bounded_by_distinct_states_of_a_drawn_pixel_family() {
        let record = |mask: u32, stages: &[(&'static str, &str)]| Listed {
            shaders: stages.iter().map(|&(stage, hash)| (stage, hash.to_owned())).collect(),
            state: Some(Stream::new(&subobject(9, &mask.to_le_bytes()))),
        };
        let mesh = ("mesh", "0123456789abcdef");
        let pixel = ("pixel", "fedcba9876543210");
        let family = [mesh, pixel];
        let list = [
            record(1, &family),
            record(1, &family),
            record(2, &[mesh, ("pixel", "9999999999999999")]),
            record(3, &[("vertex", mesh.1), pixel]),
            record(4, &[pixel, mesh]),
            record(5, &[mesh]),
            record(6, &family),
            record(7, &[mesh]),
            record(8, &family),
        ];
        let drawn = HashSet::from([list[7].key(), list[8].key()]);
        assert!(sibling_keys(&list, &drawn, 0).is_empty());
        assert!(sibling_keys(&list, &HashSet::new(), 2).is_empty());
        assert_eq!(sibling_keys(&list, &drawn, 1), HashSet::from([list[0].key()]));
        assert_eq!(sibling_keys(&list, &drawn, 32), HashSet::from([list[0].key(), list[6].key()]));
    }

    #[test]
    fn only_identical_streams_share_live_graphics_across_shaders() {
        let mut file = TAG.to_vec();
        let mut layout = 1u32.to_le_bytes().to_vec();
        layout.extend_from_slice(&8u32.to_le_bytes());
        layout.extend_from_slice(b"POSITION");
        for field in [0u32, 28, 0, 0, 0, 0] {
            layout.extend_from_slice(&field.to_le_bytes());
        }
        let mut stream = subobject(INPUT_LAYOUT, &layout);
        stream.extend(subobject(9, &42u32.to_le_bytes()));
        push(&mut file, 1, Some(&stream));
        push(&mut file, 2, Some(&stream));
        stream.extend(subobject(9, &73u32.to_le_bytes()));
        push(&mut file, 1, Some(&stream));

        let (records, whole) = parse(&file);
        assert_eq!(whole, file.len() as u64);
        let (keys, saved) = index_records(file.as_slice(), TAG, indexed_key).unwrap();
        assert_eq!(saved, whole);
        assert_eq!(keys, records.iter().map(Listed::key).collect());
        drop(file);
        let key = records[0].key();
        let stream = records[0].state.as_ref().unwrap();
        assert!(stream.decoded.borrow().ptr_eq(&Weak::new()));
        let first = records[0].graphics().unwrap();
        assert!(first.describe().contains("POSITION"));
        assert!(Arc::ptr_eq(&first, &records[1].graphics().unwrap()));
        assert_ne!(records[0].key(), records[1].key());
        assert_ne!(records[0].key(), records[2].key());
        let weak = Arc::downgrade(&first);
        drop(first);
        assert!(weak.upgrade().is_none());
        let rebuilt = records[0].graphics().unwrap();
        let shaders = records[0].shaders.iter().map(|(stage, hash)| (*stage, hash.as_str()));
        assert_eq!(super::super::make::key_of(shaders, Some(&rebuilt)), key);
    }

    #[test]
    fn empty_stream_and_absent_stream_stay_distinct() {
        let mut file = TAG.to_vec();
        push(&mut file, 1, None);
        push(&mut file, 1, Some(&[]));
        let (records, _) = parse(&file);
        assert!(records[0].graphics().is_none());
        assert_eq!(records[1].graphics().unwrap().describe(), GraphicsState::default().describe());
        assert_ne!(records[0].key(), records[1].key());
        let (keys, saved) = index_records(file.as_slice(), TAG, indexed_key).unwrap();
        assert_eq!(saved, file.len() as u64);
        assert_eq!(keys, HashSet::from([records[0].key(), records[1].key()]));
    }

    #[test]
    fn incomplete_subobject_stops_the_file_at_the_last_whole_record() {
        let mask = subobject(9, &42u32.to_le_bytes());
        for len in 1..mask.len() {
            let mut file = TAG.to_vec();
            push(&mut file, 1, Some(&mask));
            let valid = file.len();
            push(&mut file, 2, Some(&mask[..len]));
            push(&mut file, 3, Some(&mask));
            let (records, whole) = parse(&file);
            assert_eq!((records.len(), whole), (1, valid as u64));
            let (keys, saved) = index_records(file.as_slice(), TAG, indexed_key).unwrap();
            assert_eq!(saved, whole);
            assert_eq!(keys, HashSet::from([records[0].key()]));
        }
    }
}

/// Every creation the file holds; empty with no cache
/// folder or no file.
pub(crate) fn list() -> Vec<Listed> {
    let Some(input) = history() else {
        return Vec::new();
    };
    read_list(input).unwrap_or_default().0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_indexes_the_same_complete_shaders_as_replay() {
        for (count, len) in [(2, 8), (256, 2048)] {
            let mut bytes = SHADERS_TAG.to_vec();
            for i in 0..count {
                bytes.extend_from_slice(&(len as u32).to_le_bytes());
                bytes.extend_from_slice(&vec![i as u8; len]);
            }
            let whole = bytes.len() as u64;
            bytes.extend_from_slice(&[255, 255, 255, 255, 1, 2]);
            let (keys, saved) = index_records(bytes.as_slice(), SHADERS_TAG, |body| {
                Some(blake3::hash(body).to_hex()[..16].to_owned())
            }).unwrap();
            let (replay, read) = parse_shaders(bytes.as_slice(), None).unwrap();
            assert_eq!((saved, read), (whole, whole));
            assert_eq!((keys.len(), replay.len()), (count, count));
            for i in 0..count {
                let body = vec![i as u8; len];
                let hash = blake3::hash(&body).to_hex();
                assert!(keys.contains(&hash[..16]));
                let StoredShader::Bytes(full, container) = &replay[&hash[..16]] else {
                    panic!("parsing should leave the container unresolved");
                };
                assert_eq!(*full, blake3::hash(&body));
                assert_eq!(container, &body);
            }
        }
    }

    #[test]
    fn saving_stops_at_the_same_invalid_pipeline_as_replay() {
        let mut bytes = TAG.to_vec();
        for body in [Record::new(false).body(), vec![1, 255], Record::new(true).body()] {
            bytes.extend_from_slice(&(body.len() as u32).to_le_bytes());
            bytes.extend_from_slice(&body);
        }
        let (records, whole) = parse(&bytes);
        let (keys, saved) = index_records(bytes.as_slice(), TAG, indexed_key).unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(keys, HashSet::from([records[0].key()]));
        assert_eq!(saved, whole);
    }

    #[test]
    fn malformed_pipeline_hints_cannot_hide_later_drawn_or_quad_keys() -> io::Result<()> {
        let nonce = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("larp-hints-{}-{nonce}", std::process::id()));
        let a = "0123456789abcdef0123456789abcdef";
        let b = "fedcba9876543210fedcba9876543210";
        let mut bytes = format!("{a}\r\n{a}\nshort\n{}\n", a.to_uppercase()).into_bytes();
        bytes.extend([0xff, b'\n']);
        bytes.extend(std::iter::repeat_n(b'1', 64 * 1024));
        bytes.extend_from_slice(format!("{a}\n{a}{b}\n{b}").as_bytes());
        std::fs::write(&path, &bytes)?;
        let keys = read_keys(&path);
        assert_eq!(std::fs::read(&path)?, bytes);
        std::fs::remove_file(path)?;
        assert!(keys.contains(b), "a valid final line after invalid UTF-8 was lost");
        assert_eq!(keys, HashSet::from([a.to_owned(), b.to_owned()]));
        Ok(())
    }

    #[test]
    fn hint_scan_stops_on_a_read_error_without_accepting_the_incomplete_line() {
        struct Failed;
        impl Read for Failed {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("read stopped"))
            }
        }

        let a = "0123456789abcdef0123456789abcdef";
        let b = "fedcba9876543210fedcba9876543210";
        // The error arrives after 32 bytes but before an actual delimiter or EOF.
        for suffix in [b, &"x".repeat(128)] {
            let input = format!("{a}\n{suffix}");
            let reader = BufReader::with_capacity(3, input.as_bytes().chain(Failed));
            assert_eq!(read_key_lines(reader), HashSet::from([a.to_owned()]));
        }
    }

    #[test]
    fn text_keys_append_once_per_line_and_read_as_a_set() -> io::Result<()> {
        let nonce = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("larp-keys-{}-{nonce}", std::process::id()));
        let one = format!("{:032x}", 1);
        let two = format!("{:032x}", 2);
        append_keys(&path, &[one.clone(), two.clone()])?;
        append_keys(&path, std::slice::from_ref(&one))?;
        assert_eq!(std::fs::read_to_string(&path)?, format!("{one}\n{two}\n{one}\n"));
        assert_eq!(read_keys(&path), HashSet::from([one, two]));
        std::fs::remove_file(path)
    }

    #[test]
    fn a_key_appended_after_a_torn_last_line_is_read_back() -> io::Result<()> {
        let nonce = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("larp-keys-torn-{}-{nonce}", std::process::id()));
        let whole = "0123456789abcdef0123456789abcdef";
        let last = "00112233445566778899aabbccddeeff";
        let next = "fedcba9876543210fedcba9876543210".to_owned();
        // Cut after the first newline, anywhere in the second key, or just before its newline.
        for end in 0..=last.len() {
            let prefix = format!("{whole}\n{}", &last[..end]);
            std::fs::write(&path, &prefix)?;
            append_keys(&path, std::slice::from_ref(&next))?;
            let after = read_keys(&path);
            let bytes = std::fs::read(&path)?;
            std::fs::remove_file(&path)?;
            assert!(after.contains(whole));
            assert!(after.contains(&next), "new key lost after {end} bytes of the last key");
            if end == last.len() {
                assert!(after.contains(last));
            }
            let separator = if end == 0 { "" } else { "\n" };
            assert_eq!(bytes, format!("{prefix}{separator}{next}\n").as_bytes());
        }
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn an_unreadable_cache_is_not_treated_as_empty() -> std::io::Result<()> {
        use std::os::windows::fs::OpenOptionsExt;

        let nonce = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("larp-locked-{}-{nonce}", std::process::id()));
        std::fs::create_dir(&dir)?;
        assert_eq!(load_disk(&dir)?.shaders_whole, 0);
        let shader = dir.join(SHADERS_FILE);
        let pipeline = dir.join(FILE);
        let shaders_whole = append(&shader, 0, SHADERS_TAG, [b"first".as_slice()].into_iter())?;
        let body = Record::new(false).body();
        let whole = append(&pipeline, 0, TAG, [body.as_slice()].into_iter())?;
        for path in [&pipeline, &shader] {
            let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(path)?;
            assert!(load_disk(&dir).is_err());
            drop(lock);
            let disk = load_disk(&dir)?;
            assert_eq!((disk.whole, disk.shaders_whole), (whole, shaders_whole));
            assert_eq!((disk.keys.len(), disk.shaders.len()), (1, 1));
        }
        std::fs::remove_file(shader)?;
        std::fs::remove_file(pipeline)?;
        std::fs::remove_dir(dir)
    }

    #[test]
    fn append_replaces_an_incomplete_tail_and_writes_the_tag_once() -> std::io::Result<()> {
        let nonce = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("larp-created-{}-{nonce}", std::process::id()));
        std::fs::create_dir(&dir)?;
        let path = dir.join(SHADERS_FILE);
        let large = vec![3; 2 * 1024 * 1024];
        let whole = append(&path, 0, SHADERS_TAG, [large.as_slice()].into_iter())?;
        let mut expected = SHADERS_TAG.to_vec();
        expected.extend_from_slice(&(large.len() as u32).to_le_bytes());
        expected.extend_from_slice(&large);
        assert_eq!(whole, expected.len() as u64);
        std::fs::OpenOptions::new().append(true).open(&path)?.write_all(&[20, 0, 0, 0, 1, 2, 3, 4])?;
        let indexed = load_disk(&dir)?;
        assert_eq!(indexed.shaders_whole, whole);
        assert_eq!(indexed.shaders.len(), 1);
        let end = append(&path, indexed.shaders_whole, SHADERS_TAG, [b"ok".as_slice()].into_iter())?;
        expected.extend_from_slice(&[2, 0, 0, 0, b'o', b'k']);
        assert_eq!(end, expected.len() as u64);
        assert_eq!(std::fs::read(&path)?, expected);
        std::fs::remove_file(path)?;
        std::fs::remove_dir(dir)
    }

    #[test]
    fn drawn_history_keeps_the_newest_keys_and_shortens_the_file() -> std::io::Result<()> {
        // 2026-12-13 mutation probe: replacing the cap test with
        // `keys.len() > usize::MAX` made this fail with 4106 vs 4096 and
        // `drawn_history_drops_repeated_lines_before_the_cap` fail with
        // 4097 vs 4096, so both see the cap they claim to.
        let nonce = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("larp-drawn-{}-{nonce}", std::process::id()));
        std::fs::create_dir(&dir)?;
        let path = dir.join(DRAWN_FILE);
        let mut text = String::new();
        for n in 0..(DRAWN_MOST + 10) {
            text.push_str(&format!("{n:032x}\n"));
        }
        std::fs::write(&path, text)?;
        let kept = drawn_history(&path);
        assert_eq!(kept.len(), DRAWN_MOST);
        assert!(kept.contains(&format!("{:032x}", DRAWN_MOST + 9)));
        assert!(!kept.contains(&format!("{:032x}", 0)));
        let shortened = std::fs::read_to_string(&path)?;
        assert_eq!(shortened.lines().count(), DRAWN_MOST);
        assert_eq!(shortened.lines().next(), Some(format!("{:032x}", 10).as_str()));
        assert_eq!(std::fs::read_dir(&dir)?.count(), 1, "no temporary file left");
        std::fs::remove_dir_all(dir)
    }

    #[test]
    fn drawn_history_drops_repeated_lines_before_the_cap() -> std::io::Result<()> {
        // 2026-12-13 mutation probe: `seen.insert(...) || true` disables the
        // duplicate drop and this test fails with 2096 vs 4096, because the
        // repeats of one key crowd older distinct keys out of the cap.
        let nonce = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("larp-drawn-repeat-{}-{nonce}", std::process::id()));
        std::fs::create_dir(&dir)?;
        let path = dir.join(DRAWN_FILE);
        let mut text = String::new();
        for n in 0..DRAWN_MOST {
            text.push_str(&format!("{n:032x}\n"));
        }
        for _ in 0..2_000 {
            text.push_str(&format!("{:032x}\n", DRAWN_MOST - 1));
        }
        text.push_str(&format!("{:032x}\n", DRAWN_MOST));
        std::fs::write(&path, text)?;
        let kept = drawn_history(&path);
        assert_eq!(kept.len(), DRAWN_MOST);
        assert!(kept.contains(&format!("{:032x}", DRAWN_MOST)));
        // Without the duplicate drop, 2,001 repeats of the previous key
        // would push key 1 out of the newest 4,096.
        assert!(kept.contains(&format!("{:032x}", 1)));
        assert!(!kept.contains(&format!("{:032x}", 0)));
        assert_eq!(std::fs::read_to_string(&path)?.lines().count(), DRAWN_MOST);
        std::fs::remove_dir_all(dir)
    }

    #[test]
    fn drawn_history_keeps_a_key_redrawn_last() -> std::io::Result<()> {
        // 2026-12-13 review finding: file order is first-ever appearance
        // unless a re-drawn key is appended again. With last-occurrence
        // order, key 0 (drawn again at the end) survives and key 1, the
        // oldest, is the one the cap evicts. Selecting by first appearance
        // evicts key 0 instead. Probe: iterating `lines` forward made this
        // test fail on "the oldest key goes".
        let nonce = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("larp-drawn-redraw-{}-{nonce}", std::process::id()));
        std::fs::create_dir(&dir)?;
        let path = dir.join(DRAWN_FILE);
        let mut text = String::new();
        for n in 0..(DRAWN_MOST + 1) {
            text.push_str(&format!("{n:032x}\n"));
        }
        let redrawn = format!("{:032x}", 0);
        text.push_str(&redrawn);
        text.push('\n');
        std::fs::write(&path, text)?;
        let kept = drawn_history(&path);
        assert_eq!(kept.len(), DRAWN_MOST);
        assert!(kept.contains(&redrawn), "the key drawn last stays");
        assert!(!kept.contains(&format!("{:032x}", 1)), "the oldest key goes");
        assert_eq!(std::fs::read_to_string(&path)?.lines().last(), Some(redrawn.as_str()));
        std::fs::remove_dir_all(dir)
    }

    #[test]
    fn drawn_history_skips_a_torn_line_and_keeps_reading() -> std::io::Result<()> {
        // 2026-12-13 upstream finding: a killed append can merge two keys
        // into one line, and one unreadable line must not truncate the rest.
        // Keys 0..4094, an invalid-UTF-8 line, then 4095/4096, a torn key
        // and a merged 64-digit line. Only the valid keys may be kept.
        // Probes: `map_while(Result::ok)` failed "the keys after the bad
        // line are read"; `filter(|_| true)` failed "junk must not displace
        // a real key".
        let nonce = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("larp-drawn-torn-{}-{nonce}", std::process::id()));
        std::fs::create_dir(&dir)?;
        let path = dir.join(DRAWN_FILE);
        let mut text = Vec::new();
        for n in 0..(DRAWN_MOST - 1) {
            text.extend_from_slice(format!("{n:032x}\n").as_bytes());
        }
        text.extend_from_slice(b"\xff\xfe\n");
        for n in [DRAWN_MOST - 1, DRAWN_MOST] {
            text.extend_from_slice(format!("{n:032x}\n").as_bytes());
        }
        text.extend_from_slice(b"0123456789abc\n");
        text.extend_from_slice(&[b'a'; 64]);
        text.push(b'\n');
        std::fs::write(&path, text)?;
        let kept = drawn_history(&path);
        assert_eq!(kept.len(), DRAWN_MOST);
        assert!(kept.contains(&format!("{:032x}", DRAWN_MOST)), "the keys after the bad line are read");
        assert!(kept.contains(&format!("{:032x}", 1)), "junk must not displace a real key");
        assert!(!kept.contains(&format!("{:032x}", 0)));
        let shortened = std::fs::read_to_string(&path)?;
        assert!(shortened.lines().all(is_drawn_key), "only 32-hex keys are written back");
        std::fs::remove_dir_all(dir)
    }

    #[test]
    fn a_missing_drawn_history_is_empty() {
        let nonce = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("larp-drawn-missing-{}-{nonce}", std::process::id()));
        assert!(drawn_history(&path).is_empty());
    }
}
