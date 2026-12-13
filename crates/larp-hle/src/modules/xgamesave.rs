//! XGameSave: the user's game saves, kept on the host under the title's
//! data directory, next to persistent local storage (`runtime::Title::
//! saves`), never in the cache. A provider is a folder per user and
//! service configuration, a container a folder in it.
//!
//! An update is all or nothing, as documented: each one writes a complete
//! new version of the container (`v<N>.new/`, unchanged blobs hard-linked
//! from the previous version), flushed to disk, and one directory rename
//! commits it (`v<N>`); the highest committed version is the container.
//! A crash leaves the old version or the new one, never a mix; leftovers
//! are removed on sight. Deleting a container renames it away first.
//!
//! Names are exact: a version's `manifest` holds the container's name, its
//! display name and the blob names (blob `i` is the file `i`), so case,
//! characters the host forbids, reserved device names and length never
//! reach a file name. A container's folder is its name made safe (and
//! shortened) plus a hash of the exact name, so names differing only in
//! case get different folders. Offline there is no cloud copy, so nothing
//! ever needs a sync.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::ffi::{CString, c_char, c_void};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

use super::xasync::{self, AsyncBlock, E_INVALIDARG};
use super::xgameruntime::{
    Guid, HRESULT, Interface, Methods, Object, S_OK, add_ref, missing, put, text,
};
use super::{storage, xuser};
use crate::runtime;

mod layout;
mod order;
#[cfg(test)]
mod async_tests;
use layout::{BLOB_COUNT, MANIFEST, QUOTA, container_dir, file_name, legacy_name, linked, manifest, version_number};

pub const PROVIDER: Guid = Guid::new(
    0x704c_3f58,
    0xe629,
    0x4cc2,
    [0xb1, 0x97, 0x30, 0x51, 0x1b, 0x99, 0x6f, 0xe2],
);
/// As the title (2026) asks for it; every slot it calls takes
/// the public API's arguments in the same order as under the provider's
/// own id (older titles).
pub const IID_2026: Guid = Guid::new(
    0x1bff_f3af,
    0xf14a,
    0x40a3,
    [0x8e, 0x35, 0x9a, 0xda, 0x90, 0x65, 0x93, 0xf9],
);

pub static OBJECT: Object = Object::new("game save", &VTABLE);
pub const INTERFACES: &[Interface] =
    &[(PROVIDER, PROVIDER, &OBJECT), (PROVIDER, IID_2026, &OBJECT)];

// The public API's error codes.
pub const INVALID_CONTAINER_NAME: HRESULT = 0x8083_0001_u32 as i32;
pub const NO_ACCESS: HRESULT = 0x8083_0002_u32 as i32;
pub const OUT_OF_LOCAL_STORAGE: HRESULT = 0x8083_0003_u32 as i32;
pub const UPDATE_TOO_BIG: HRESULT = 0x8083_0005_u32 as i32;
pub const QUOTA_EXCEEDED: HRESULT = 0x8083_0006_u32 as i32;
pub const BUFFER_TOO_SMALL: HRESULT = 0x8083_0007_u32 as i32;
pub const BLOB_NOT_FOUND: HRESULT = 0x8083_0008_u32 as i32;

/// What one update may write in all, as documented.
const MAX_UPDATE: usize = 16 << 20;
static SAVES: LazyLock<Arc<order::Order>> = LazyLock::new(Arc::default);

fn saves_lock() -> order::Turn<'static> {
    SAVES.enter()
}

pub(super) fn flush_on_console_event() {
    if !SAVES.flush(std::time::Duration::from_secs(3)) {
        tracing::warn!("game save: console close timed out waiting for pending updates");
    }
}

/// Allow accepted commits a shared grace period across orderly exit paths.
/// A stalled writer can leave a .new directory. The previous committed
/// version stays readable until the atomic rename publishes its replacement.
pub(crate) fn shutdown() {
    const GRACE: std::time::Duration = std::time::Duration::from_secs(3);
    if !SAVES.shutdown(GRACE) {
        tracing::warn!(
            operation = "shutdown",
            category = "commit_timeout",
            "game save: shutdown grace expired, pending updates may be lost"
        );
    }
}

// Discovery and quota checks can revisit the same bad slot on every poll.
// Warn once per failure site. Only log fixed labels, ErrorKind and public codes.
macro_rules! save_warning {
    ($operation:literal, $category:expr $(, $hr:expr)?) => {{
        use std::sync::atomic::{AtomicBool, Ordering};
        static REPORTED: AtomicBool = AtomicBool::new(false);
        if !REPORTED.swap(true, Ordering::Relaxed) {
            tracing::warn!(
                operation = $operation,
                category = %$category,
                $(hresult = format_args!("0x{:08X}", $hr as u32),)?
                "game save: operation failed"
            );
        }
    }};
}

/// Documented: the path part (up to the last `/`) letters, digits, `_` and
/// `/`; the file part letters, digits, `_`, `.` and `-`, not empty, not
/// ending in `.`, no `..`; 256 characters at most.
fn valid_container(name: &str) -> bool {
    let (path, file) = name.rsplit_once('/').unwrap_or(("", name));
    name.len() <= 256
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'/')
        && !file.is_empty()
        && !file.ends_with('.')
        && !file.contains("..")
        && file
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

/// A committed version of a container.
struct Version {
    dir: PathBuf,
    /// Includes occupied newer numbers whose version could not be read.
    highest: u64,
    name: String,
    display: String,
    /// Blob names; blob `i` is the file `i`.
    blobs: Vec<String>,
    blob_sizes: Vec<u64>,
}

impl Version {
    fn blob(&self, i: usize) -> PathBuf {
        self.dir.join(i.to_string())
    }

    fn summary(self) -> Summary {
        Summary {
            dir: self.dir,
            name: self.name,
            display: self.display,
            count: self.blobs.len() as u32,
            bytes: self.blob_sizes.iter().sum(),
        }
    }

    fn replaced_bytes(&self, changes: &[(String, Option<Vec<u8>>)]) -> u64 {
        self.blobs.iter().zip(&self.blob_sizes)
            .filter(|(n, _)| changes.iter().any(|(c, _)| c == *n))
            .map(|(_, size)| size)
            .sum()
    }
}

// Only the current container's blob list needs to be resident during a scan.
struct Summary {
    dir: PathBuf,
    name: String,
    display: String,
    count: u32,
    bytes: u64,
}

/// VIctory's recovery rule: establish a readable version before pruning
/// any older one. A broken newer directory keeps its number, not its priority.
fn current(dir: &Path) -> std::io::Result<Option<Version>> {
    let mut committed = Vec::new();
    let mut highest = 0;
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let file = entry.file_name();
        let file = file.to_string_lossy();
        if let Some(n) = version_number(&file) {
            highest = highest.max(n);
            if entry.file_type()?.is_dir() { committed.push(n); }
        } else if file.strip_suffix(".new").and_then(version_number).is_some() {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
    committed.sort_unstable_by(|a, b| b.cmp(a));
    for (i, number) in committed.iter().enumerate() {
        let path = dir.join(format!("v{number}"));
        let Some(layout::Manifest { name, display, blobs, blob_sizes }) = layout::complete_manifest(&path)? else {
            continue;
        };
        for old in &committed[i + 1..] {
            let _ = std::fs::remove_dir_all(dir.join(format!("v{old}")));
        }
        return Ok(Some(Version { dir: path, highest, name, display, blobs, blob_sizes }));
    }
    if highest == 0 { Ok(None) } else {
        Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "no complete committed save version"))
    }
}

/// The version of container `name` in `dir`; none for a missing container
/// or another name that hashes alike.
fn current_named(dir: &Path, name: &str) -> std::io::Result<Option<Version>> {
    match current(dir) {
        Ok(v) => Ok(v.filter(|v| v.name == name)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// A blob of a new version: new data, or the previous version's file.
enum Source<'a> {
    Data(&'a [u8]),
    Kept(PathBuf),
}

/// Writes version `number` of the container in `dir` and commits it.
fn commit(
    dir: &Path,
    number: u64,
    name: &str,
    display: &str,
    blobs: &[(&str, Source<'_>)],
) -> std::io::Result<()> {
    let staged = dir.join(format!("v{number}.new"));
    if staged.exists() {
        std::fs::remove_dir_all(&staged)?;
    }
    std::fs::create_dir_all(&staged)?;
    let write = |path: PathBuf, data: &[u8]| -> std::io::Result<()> {
        let mut file = std::fs::File::create(path)?;
        file.write_all(data)?;
        file.sync_all()
    };
    for (i, (_, source)) in blobs.iter().enumerate() {
        let path = staged.join(i.to_string());
        match source {
            Source::Data(data) => write(path, data)?,
            // Files are never changed in place, so sharing one is safe.
            Source::Kept(from) => std::fs::hard_link(from, &path)
                .or_else(|_| copy_flushed(from, &path))?,
        }
    }
    let names: Vec<&str> = blobs.iter().map(|(n, _)| *n).collect();
    write(staged.join(BLOB_COUNT), &(names.len() as u32).to_le_bytes())?;
    write(staged.join(MANIFEST), &manifest(name, display, &names))?;
    std::fs::rename(&staged, dir.join(format!("v{number}")))?;
    Ok(())
}

// As with a new blob, flush an independent copy before committing it: the
// previous version may be removed immediately on a volume without hard links.
fn copy_flushed(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut source = std::fs::File::open(from)?;
    let mut target = std::fs::File::create_new(to)?;
    std::io::copy(&mut source, &mut target)?;
    target.sync_all()
}

fn versioned_folder(file: &str) -> bool {
    file.rsplit_once('~').is_some_and(|(_, suffix)| {
        suffix.len() == 16 && suffix.bytes().all(|b| b.is_ascii_hexdigit())
    })
}

/// The containers under a provider's root, by exact name; containers in
/// the old one-file-per-blob layout are converted first.
/// Keep the validated totals for this locked operation. Reopening every
/// manifest and blob for quota calculations can hold up a waiting frame.
fn summaries(root: &Path) -> Vec<Summary> {
    let mut out = Vec::new();
    let entries = match std::fs::read_dir(root) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return out,
        Err(e) => {
            save_warning!("scan_provider", e.kind());
            return out;
        }
    };
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => {
                save_warning!("scan_provider_entry", e.kind());
                continue;
            }
        };
        let path = entry.path();
        let file = entry.file_name().to_string_lossy().into_owned();
        if !std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_dir() && !linked(&m)) {
            continue;
        }
        if file.strip_suffix(".gone").is_some_and(versioned_folder) {
            let _ = std::fs::remove_dir_all(&path);
        } else if versioned_folder(&file) {
            match current(&path) {
                Ok(Some(v)) => out.push(v.summary()),
                Ok(None) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => save_warning!("discover_container", e.kind()),
            }
        } else if let Some(name) = legacy_name(&file) {
            match migrate(root, &name, &path) {
                Ok(Some(dir)) => match current_named(&dir, &name) {
                    Ok(Some(v)) => out.push(v.summary()),
                    Ok(None) => {}
                    Err(e) => save_warning!("recheck_container", e.kind()),
                },
                Ok(None) => {}
                Err(e) => save_warning!("migrate_legacy", e.kind()),
            }
        }
    }
    // A directory created during migration can also appear in read_dir.
    out.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.dir.parent().cmp(&b.dir.parent())));
    out.dedup_by(|a, b| a.name == b.name && a.dir.parent() == b.dir.parent());
    out
}

/// Convert an old save only if every blob and its optional display name are
/// readable. An existing committed save is not proof that these are its files.
fn migrate(root: &Path, name: &str, old: &Path) -> std::io::Result<Option<PathBuf>> {
    use std::fs;
    use std::io::{Error, ErrorKind};

    let dir = container_dir(root, name);
    if dir.try_exists()? && (linked(&fs::symlink_metadata(&dir)?) || current(&dir)?.is_some()) {
        return Ok(None);
    }
    let legacy = layout::legacy_contents(old)?;
    if legacy.blobs.is_empty() {
        return Ok(None); // Leftover files like save.bak must not recreate a deleted slot.
    }
    let display = legacy.display;
    let display_path = old.join(".display");
    let mut blobs = Vec::with_capacity(legacy.blobs.len());
    for (blob, path, size) in legacy.blobs {
        let data = fs::read(&path)?;
        if data.len() as u64 != size {
            return Err(Error::new(ErrorKind::InvalidData, "legacy blob changed while reading"));
        }
        blobs.push((blob, path, data));
    }
    let sources: Vec<_> = blobs.iter().map(|(n, _, data)| (n.as_str(), Source::Data(data))).collect();
    commit(&dir, 1, name, display.as_deref().unwrap_or(""), &sources)?;

    // Never recursively remove a legacy folder. Leave unrelated files and any
    // input that changed while writing the new version in the original place.
    for (_, path, data) in blobs {
        if fs::read(&path).is_ok_and(|bytes| bytes == data) {
            let _ = fs::remove_file(path);
        }
    }
    if let Some(display) = display
        && fs::read_to_string(&display_path).is_ok_and(|s| s == display)
    {
        let _ = fs::remove_file(display_path);
    }
    let _ = fs::remove_dir(old);
    Ok(Some(dir))
}

fn used_bytes(root: &Path) -> u64 {
    summaries(root).iter().map(|v| v.bytes).sum()
}

struct Provider {
    root: PathBuf,
}
struct Container {
    name: String,
    dir: PathBuf,
}
// An opaque update handle owns an Arc. Submit retains an immutable snapshot
// in O(1); only changing a still-in-flight update needs a private copy.
#[derive(Clone)]
struct Update {
    name: String,
    dir: PathBuf,
    display: Option<String>,
    /// Blob writes (`Some`) and deletions (`None`), in order.
    changes: Vec<(String, Option<Vec<u8>>)>,
}

/// A handle we gave out.
fn get<'a, T>(handle: *const T) -> Option<&'a T> {
    // SAFETY: handles are boxes we created and the title has not closed.
    unsafe { handle.as_ref() }
}
fn give<T>(value: T) -> *mut T {
    Box::into_raw(Box::new(value))
}
fn take<T>(handle: *mut T) {
    if !handle.is_null() {
        // SAFETY: as in `get`; closing ends the handle.
        drop(unsafe { Box::from_raw(handle) });
    }
}

impl Provider {
    /// The provider for the only user and `config` (the service
    /// configuration id), under `saves`. An empty id names no
    /// configuration, like none: as a folder name it would be the user's
    /// folder itself, where the other configurations' folders are.
    fn open(saves: &Path, config: Option<&str>) -> Result<Provider, HRESULT> {
        let config = config.filter(|c| !c.is_empty()).unwrap_or("default");
        let root = saves
            .join(format!("{:016X}", xuser::XUID))
            .join(file_name(config));
        std::fs::create_dir_all(&root).map_err(|e| {
            save_warning!("create_provider", e.kind(), NO_ACCESS);
            NO_ACCESS
        })?;
        let _saves = saves_lock();
        summaries(&root); // converts old containers now
        Ok(Provider { root })
    }

    fn remaining(&self) -> u64 {
        let _saves = saves_lock();
        remaining(&self.root)
    }

    fn container(&self, name: &str) -> Container {
        Container {
            name: name.to_owned(),
            dir: container_dir(&self.root, name),
        }
    }
}

fn disk_free(root: &Path) -> u64 {
    let free = storage::disk_free(root);
    if free == u64::MAX {
        save_warning!("query_disk_space", "unknown");
    }
    free
}

/// Quota left under a provider's root, or less if the host disk is fuller.
fn remaining(root: &Path) -> u64 {
    QUOTA
        .saturating_sub(used_bytes(root))
        .min(disk_free(root))
}

/// Why an update writing `written` bytes, `replaced` of them over blobs it
/// replaces, does not fit: past the per-user quota (`used` bytes kept), or
/// past the host disk's `free` bytes, which is not the user's quota (the
/// new version is written before the old one goes, so nothing it replaces
/// counts there).
fn no_room(written: u64, replaced: u64, used: u64, free: u64) -> Option<HRESULT> {
    if written > QUOTA.saturating_sub(used) + replaced {
        save_warning!("submit_update", "quota_exceeded", QUOTA_EXCEEDED);
        Some(QUOTA_EXCEEDED)
    } else if written > free {
        save_warning!("submit_update", "insufficient_disk_space", OUT_OF_LOCAL_STORAGE);
        Some(OUT_OF_LOCAL_STORAGE)
    } else {
        None
    }
}

macro_rules! io_error {
    ($operation:literal, $e:ident) => {{
        let hr = if $e.kind() == std::io::ErrorKind::StorageFull {
            OUT_OF_LOCAL_STORAGE
        } else {
            NO_ACCESS
        };
        save_warning!($operation, $e.kind(), hr);
        hr
    }};
}

impl Update {
    #[cfg(test)]
    fn submit(&self) -> HRESULT {
        self.apply(saves_lock())
    }

    /// Apply as one new version. Returning releases the turn before
    /// publishing status, which can run title code immediately.
    fn apply(&self, _turn: order::Turn<'_>) -> HRESULT {
        let mut current = match current(&self.dir) {
            Ok(v) => v,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return io_error!("load_update_base", e),
        };
        // A temporary failure at provider open must not let a partial update
        // establish a new, empty base that shadows the unresolved legacy save.
        if current.is_none() && let Some(root) = self.dir.parent() {
            let legacy = match legacy_dir(root, &self.name) {
                Ok(path) => path,
                Err(e) => return io_error!("find_legacy", e),
            };
            if let Some(old) = legacy {
                match migrate(root, &self.name, &old) {
                    Ok(Some(dir)) => match current_named(&dir, &self.name) {
                        Ok(Some(v)) => current = Some(v),
                        _ => return NO_ACCESS,
                    },
                    Ok(None) => {}
                    Err(e) => return io_error!("migrate_update_base", e),
                }
            }
        }
        if current.as_ref().is_some_and(|v| v.name != self.name) {
            // Another container's name hashes alike: never mix the two.
            return NO_ACCESS;
        }
        // The blobs after the update: name → new data or the kept file.
        let mut blobs: Vec<(&str, Source<'_>)> = current
            .iter()
            .flat_map(|v| {
                let kept = v.blobs.iter().enumerate();
                kept.map(|(i, n)| (n.as_str(), Source::Kept(v.blob(i))))
            })
            .collect();
        for (name, data) in &self.changes {
            blobs.retain(|(n, _)| n != name);
            if let Some(data) = data {
                blobs.push((name, Source::Data(data)));
            }
        }
        blobs.sort_by(|a, b| a.0.cmp(b.0));
        let written: usize = blobs
            .iter()
            .map(|(_, s)| match s {
                Source::Data(d) => d.len(),
                Source::Kept(_) => 0,
            })
            .sum();
        if written > MAX_UPDATE {
            save_warning!("submit_update", "update_too_big", UPDATE_TOO_BIG);
            return UPDATE_TOO_BIG;
        }
        let replaced = current.as_ref().map_or(0, |v| v.replaced_bytes(&self.changes));
        let root = self.dir.parent().unwrap_or(&self.dir);
        let free = disk_free(root);
        if let Some(hr) = no_room(written as u64, replaced, used_bytes(root), free) {
            return hr;
        }
        let display = self.display.as_deref();
        let display = display.or(current.as_ref().map(|v| v.display.as_str()));
        let Some(number) = current.as_ref().map_or(Some(1), |v| v.highest.checked_add(1)) else { return NO_ACCESS };
        if let Err(e) = commit(&self.dir, number, &self.name, display.unwrap_or(""), &blobs) {
            return io_error!("commit_update", e);
        }
        // The old version is garbage now; a crash here leaves it for later.
        if let Some(old) = &current {
            let _ = std::fs::remove_dir_all(&old.dir);
        }
        S_OK
    }
}

#[cfg(test)]
#[test]
fn a_bad_newer_version_does_not_displace_the_last_complete_save() {
    let unique = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let root = std::env::temp_dir().join(format!("larp-recover-{}-{unique}", std::process::id()));
    let dir = container_dir(&root, "test");
    commit(&dir, 1, "test", "", &[("checkpoint", Source::Data(b"last good"))]).unwrap();
    std::fs::create_dir(dir.join("v2")).unwrap();
    std::fs::write(dir.join("v2/manifest"), b"torn").unwrap();
    std::fs::create_dir(dir.join("v3")).unwrap();
    std::fs::write(dir.join("v3/manifest"), manifest("test", "", &["missing"])).unwrap();
    commit(&dir, 4, "another slot", "", &[("checkpoint", Source::Data(b"wrong slot"))]).unwrap();
    std::fs::create_dir(dir.join("v09")).unwrap();
    let c = Container { dir: dir.clone(), name: "test".into() };
    assert_eq!(read(&c, None).unwrap()[0].1, b"last good");
    let update = Update { dir: dir.clone(), name: "test".into(), display: None,
        changes: vec![("checkpoint".into(), Some(b"next".to_vec()))] };
    assert_eq!(update.submit(), S_OK);
    assert!(dir.join("v5/manifest").is_file());
    assert_eq!(read(&c, None).unwrap()[0].1, b"next");
    assert!(dir.join("v09").is_dir());
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(test)]
mod legacy_tests {
    use super::*;
    use std::fs;
    use std::sync::Mutex;

    fn containers(root: &Path) -> Vec<(String, PathBuf)> {
        summaries(root).into_iter().map(|v| (v.name, v.dir.parent().unwrap().to_owned())).collect()
    }

    #[test]
    fn blob_sizes_cannot_wrap_at_four_gib() {
        let max = u64::from(u32::MAX);
        assert_eq!(blob_size(0), Ok(0));
        assert_eq!(blob_size(max), Ok(u32::MAX));
        for len in [max + 1, max + 2, u64::MAX] {
            assert_eq!(blob_size(len), Err(NO_ACCESS));
        }
    }

    #[test]
    fn read_requires_the_size_seen_during_discovery() {
        let fixture = Fixture::new();
        let path = fixture.0.join("payload");
        fs::write(&path, b"abc").unwrap();
        assert_eq!(read_payload(&path, 3).unwrap(), b"abc");
        assert_eq!(read_payload(&path, 2), Err(NO_ACCESS));
        assert_eq!(read_payload(&path, 4), Err(NO_ACCESS));
        fs::write(&path, b"").unwrap();
        assert_eq!(read_payload(&path, 0).unwrap(), b"");
        assert_eq!(read_payload(&path, 1 << 32), Err(NO_ACCESS));
    }

    #[test]
    fn read_layout_keeps_relative_and_absolute_pointers() {
        let blobs = [("a".to_owned(), vec![1, 2, 3]), ("b".to_owned(), vec![])];
        for base in [0usize, 0x1000] {
            let bytes = layout(&blobs, base).unwrap();
            assert_eq!(&bytes[48..], b"a\0\x01\x02\x03b\0");
            for (i, name, len, data) in [(0, 48, 3u32, 50), (1, 53, 0, 55)] {
                let record = &bytes[i * BLOB..][..BLOB];
                assert_eq!(record[..8], (base + name).to_le_bytes());
                assert_eq!(record[8..12], len.to_le_bytes());
                assert_eq!(record[16..], (base + data).to_le_bytes());
            }
        }
    }

    #[test]
    fn quota_uses_only_complete_versions_and_refreshes_between_operations() {
        let fixture = Fixture::new();
        let root = &fixture.0;
        let first = container_dir(root, "first");
        let second = container_dir(root, "second");
        commit(&first, 1, "first", "", &[("one", Source::Data(b"123")), ("two", Source::Data(b"45"))]).unwrap();
        commit(&second, 1, "second", "", &[("three", Source::Data(b"abc"))]).unwrap();
        fs::create_dir(first.join("v2")).unwrap();
        fs::write(first.join("v2/manifest"), manifest("first", "", &["torn"])).unwrap();
        assert_eq!(used_bytes(root), 8);
        let update = Update {
            dir: first.clone(), name: "first".into(), display: None,
            changes: vec![("one".into(), Some(b"6".to_vec()))],
        };
        let old = current(&first).unwrap().unwrap();
        let credit = old.replaced_bytes(&update.changes);
        assert_eq!(credit, 3);
        assert_eq!(no_room(3, credit, QUOTA, 3), None);
        assert_eq!(update.submit(), S_OK);
        assert_eq!(used_bytes(root), 6);
        let reported: Vec<_> = summaries(root).into_iter().map(|v| (v.name, v.count, v.bytes)).collect();
        assert_eq!(reported, [("first".to_owned(), 2, 3), ("second".to_owned(), 1, 3)]);
        assert_eq!(current(&first).unwrap().unwrap().blob_sizes, [1, 2]);
        fs::write(second.join("v1/0"), b"abcd").unwrap();
        assert_eq!(used_bytes(root), 7);
    }

    pub(super) struct Fixture(pub(super) PathBuf);

    impl Fixture {
        pub(super) fn new() -> Self {
            use std::sync::atomic::{AtomicUsize, Ordering};
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let unique = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
            let path = std::env::temp_dir().join(format!("larp-legacy-{}-{unique}-{id}", std::process::id()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    // Capture the actual fields on this test thread without installing a global logger.
    #[derive(Clone, Default)]
    struct Warnings(std::sync::Arc<Mutex<Vec<String>>>);

    impl tracing::Subscriber for Warnings {
        fn enabled(&self, _: &tracing::Metadata<'_>) -> bool { true }
        fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
            tracing::span::Id::from_u64(1)
        }
        fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
        fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
        fn enter(&self, _: &tracing::span::Id) {}
        fn exit(&self, _: &tracing::span::Id) {}
        fn event(&self, event: &tracing::Event<'_>) {
            let mut line = event.metadata().level().to_string();
            event.record(&mut |field: &tracing::field::Field, value: &dyn std::fmt::Debug| {
                line.push_str(&format!(" {}={value:?}", field.name()));
            });
            self.0.lock().unwrap().push(line);
        }
    }

    #[test]
    fn discovery_warns_only_when_no_committed_version_is_readable() {
        extern "system" fn count(_: *const BlobInfo, context: *mut c_void) -> bool {
            // SAFETY: enumerate passes a live, exclusive counter for this call.
            unsafe { *context.cast::<usize>() += 1 };
            true
        }
        let fixture = Fixture::new();
        let root = &fixture.0;
        let name = "private_slot";
        let dir = container_dir(root, name);
        let c = Container { dir: dir.clone(), name: name.into() };
        let enumerate = || {
            let mut calls = 0_usize;
            let null = std::ptr::null();
            let context = (&raw mut calls).cast();
            assert_eq!(enumerate_blobs(null, &c, null.cast(), context, Some(count)), S_OK);
            calls
        };
        let log = Warnings::default();
        let _guard = tracing::subscriber::set_default(log.clone());
        assert_eq!(enumerate(), 0);
        fs::create_dir(&dir).unwrap();
        assert!(containers(root).is_empty());
        assert_eq!(enumerate(), 0);
        commit(&dir, 1, name, "private_display", &[]).unwrap();
        assert_eq!(enumerate(), 0);
        commit(&dir, 2, name, "", &[("private_blob", Source::Data(b"kept"))]).unwrap();
        fs::create_dir(dir.join("v3")).unwrap();
        assert_eq!(containers(root).len(), 1);
        assert_eq!(enumerate(), 1);
        assert!(log.0.lock().unwrap().is_empty());

        fs::remove_file(dir.join("v2/0")).unwrap();
        for _ in 0..3 {
            assert!(containers(root).is_empty());
            assert_eq!(enumerate(), 0);
        }
        assert!(dir.join("v2/manifest").exists());
        let lines = log.0.lock().unwrap();
        assert_eq!(lines.len(), 2, "{lines:?}");
        for (line, op) in lines.iter().zip(["discover_container", "enumerate_blobs"]) {
            assert!(line.starts_with("WARN") && line.contains(op) && line.contains("category="));
            assert!(!line.contains("private") && !line.contains("larp-legacy-"));
            assert!(!line.contains("no complete committed") && !line.contains("hresult"));
        }
    }

    #[test]
    fn provider_and_update_failures_keep_their_codes_and_hide_private_data() {
        let fixture = Fixture::new();
        let root = &fixture.0;
        let blocked = root.join("private.file");
        fs::write(&blocked, b"keep").unwrap();
        let log = Warnings::default();
        let _guard = tracing::subscriber::set_default(log.clone());
        assert!(matches!(Provider::open(&blocked, Some("private_config")), Err(NO_ACCESS)));
        assert_eq!(fs::read(blocked).unwrap(), b"keep");
        assert_eq!(no_room(1, 1, QUOTA, 1), None);
        assert_eq!(no_room(1, 0, QUOTA, 0), Some(QUOTA_EXCEEDED));
        assert_eq!(no_room(1, 1, QUOTA, 0), Some(OUT_OF_LOCAL_STORAGE));

        let mut update = Arc::new(Update {
            name: "private_slot".into(), dir: container_dir(root, "private_slot"),
            display: None, changes: Vec::new(),
        });
        let mut bytes = vec![0; MAX_UPDATE + 1];
        let hr = write_blob(
            std::ptr::null(), &mut update, c"private_blob".as_ptr(), bytes.as_ptr(), bytes.len(),
        );
        assert_eq!(hr, UPDATE_TOO_BIG);
        let update = Arc::make_mut(&mut update);
        assert!(update.changes.is_empty());
        bytes.pop();
        update.changes.push(("private_blob".into(), Some(bytes)));
        update.changes.push(("extra".into(), Some(vec![0])));
        assert_eq!(update.submit(), UPDATE_TOO_BIG);
        assert!(!update.dir.exists());

        let lines = log.0.lock().unwrap();
        assert_eq!(lines.len(), 5, "{lines:?}");
        for (line, (label, hr)) in lines.iter().zip([
            ("create_provider", NO_ACCESS), ("quota_exceeded", QUOTA_EXCEEDED),
            ("insufficient_disk_space", OUT_OF_LOCAL_STORAGE), ("write_blob", UPDATE_TOO_BIG),
            ("submit_update", UPDATE_TOO_BIG),
        ]) {
            assert!(line.starts_with("WARN") && line.contains("operation=") && line.contains("category="));
            assert!(line.contains(label) && line.contains(&format!("hresult=0x{:08X}", hr as u32)));
            assert!(!line.contains("private") && !line.contains("larp-legacy-"));
        }
    }

    #[test]
    fn migration_waits_for_every_blob_and_preserves_unrelated_files() {
        let fixture = Fixture::new();
        let root = &fixture.0;
        let old = root.join("SARC0001");
        let dir = container_dir(root, "SARC0001");
        fs::create_dir(&old).unwrap();
        fs::write(old.join("save"), b"story").unwrap();
        fs::write(old.join("save.bak"), b"personal backup").unwrap();
        fs::write(old.join("my notes"), b"personal notes").unwrap();
        fs::create_dir(root.join("notes.gone")).unwrap();
        fs::write(old.join(".display"), b"Slot 1").unwrap();
        fs::create_dir(old.join("checkpoint")).unwrap();
        fs::write(old.join("checkpoint/inside"), b"more").unwrap();
        assert!(containers(root).is_empty());
        let update = Update { dir: dir.clone(), name: "SARC0001".into(), display: None,
            changes: vec![("note".into(), Some(b"new".to_vec()))] };
        assert_eq!(update.submit(), NO_ACCESS);
        assert!(!dir.exists());
        assert_eq!(fs::read(old.join("save")).unwrap(), b"story");
        assert_eq!(fs::read(old.join("checkpoint/inside")).unwrap(), b"more");

        fs::rename(old.join("checkpoint"), old.join("kept.folder")).unwrap();
        fs::write(old.join("checkpoint"), b"more").unwrap();
        for _ in 0..2 {
            assert_eq!(containers(root), [("SARC0001".to_string(), dir.clone())]);
        }
        let c = Container { name: "SARC0001".into(), dir };
        assert_eq!(read(&c, None).unwrap(), [
            ("checkpoint".to_string(), b"more".to_vec()),
            ("save".to_string(), b"story".to_vec()),
        ]);
        assert_eq!(current(&c.dir).unwrap().unwrap().display, "Slot 1");
        assert!(!old.join("save").exists());
        assert_eq!(delete(root, "SARC0001"), S_OK);
        assert!(containers(root).is_empty());
        assert_eq!(fs::read(old.join("save.bak")).unwrap(), b"personal backup");
        assert_eq!(fs::read(old.join("my notes")).unwrap(), b"personal notes");
        assert!(root.join("notes.gone").is_dir());
        assert_eq!(fs::read(old.join("kept.folder/inside")).unwrap(), b"more");
    }

    #[test]
    fn coexistence_and_invalid_display_do_not_erase_legacy_data() {
        let fixture = Fixture::new();
        let root = &fixture.0;
        let old = root.join("slot");
        let dir = container_dir(root, "slot");
        fs::create_dir(&old).unwrap();
        fs::write(old.join("save"), b"legacy").unwrap();
        fs::write(old.join(".display"), b"\xff\xfe").unwrap();
        assert!(containers(root).is_empty());
        assert!(!dir.exists());
        fs::write(old.join(".display"), "Slot").unwrap();
        commit(&dir, 1, "slot", "", &[("save", Source::Data(b"current"))]).unwrap();
        assert_eq!(containers(root), [("slot".to_owned(), dir.clone())]);
        assert_eq!(fs::read(old.join("save")).unwrap(), b"legacy");
        assert_eq!(fs::read(dir.join("v1/0")).unwrap(), b"current");
        assert_eq!(delete(root, "slot"), S_OK);
        for _ in 0..2 {
            assert!(containers(root).is_empty());
        }
        let backup = dir.with_extension("legacy");
        assert_eq!(fs::read(backup.join("save")).unwrap(), b"legacy");
        assert_eq!(fs::read(backup.join(".display")).unwrap(), b"Slot");
        assert!(!old.exists());
    }

    #[test]
    fn deleting_a_slot_with_partial_cleanup_keeps_prior_backups_and_starts_fresh() {
        let fixture = Fixture::new();
        let root = &fixture.0;
        let dir = container_dir(root, "slot");
        let old = root.join("slot");
        fs::create_dir(&old).unwrap();
        fs::write(old.join("checkpoint"), b"leftover").unwrap();
        fs::write(old.join("save.bak"), b"personal backup").unwrap();
        let backup = dir.with_extension("legacy");
        fs::create_dir(&backup).unwrap();
        fs::write(backup.join("save"), b"previous backup").unwrap();
        commit(&dir, 1, "slot", "", &[
            ("checkpoint", Source::Data(b"leftover")),
            ("save", Source::Data(b"complete")),
        ]).unwrap();
        assert_eq!(delete(root, "slot"), S_OK);
        assert!(containers(root).is_empty());
        assert_eq!(fs::read(backup.join("save")).unwrap(), b"previous backup");
        let retained = dir.with_extension("legacy.1");
        assert_eq!(fs::read(retained.join("checkpoint")).unwrap(), b"leftover");
        assert_eq!(fs::read(retained.join("save.bak")).unwrap(), b"personal backup");

        // A subsequent update also probes the old name without enumeration.
        let update = Update { dir: dir.clone(), name: "slot".into(), display: None,
            changes: vec![("save".into(), Some(b"new".to_vec()))] };
        assert_eq!(update.submit(), S_OK);
        assert_eq!(read(&Container { name: "slot".into(), dir }, None).unwrap(),
            [("save".to_string(), b"new".to_vec())]);
        assert_eq!(delete(root, "slot"), S_OK);
        assert!(containers(root).is_empty());
        assert_eq!(fs::read(retained.join("checkpoint")).unwrap(), b"leftover");
    }

    #[test]
    fn deleting_an_unmigrated_slot_keeps_it_out_of_later_enumerations() {
        let fixture = Fixture::new();
        let root = &fixture.0;
        let old = root.join("slot");
        fs::create_dir(&old).unwrap();
        fs::write(old.join("save"), b"recoverable").unwrap();
        fs::write(old.join(".display"), b"\xff\xfe").unwrap();
        assert!(containers(root).is_empty());
        let dir = container_dir(root, "slot");
        assert!(!dir.exists());
        assert_eq!(delete(root, "slot"), S_OK);
        let backup = dir.with_extension("legacy");
        assert_eq!(fs::read(backup.join("save")).unwrap(), b"recoverable");
        fs::write(backup.join(".display"), "Readable again").unwrap();
        assert!(containers(root).is_empty());
        assert_eq!(delete(root, "slot"), S_OK);
        assert!(!old.exists());
        let missing = root.join("missing");
        assert_eq!(delete(&missing, "slot"), S_OK);
        assert!(!missing.exists());
    }

    #[test]
    fn new_slots_never_probe_overlong_or_case_folded_legacy_paths() {
        let fixture = Fixture::new();
        let root = &fixture.0;
        let old = root.join("Slot");
        fs::create_dir(&old).unwrap();
        fs::write(old.join("save"), b"other case").unwrap();
        // Keep provider-wide quota accounting from migrating this slot.
        fs::write(old.join(".display"), b"\xff\xfe").unwrap();
        let long = format!("{}x", "a.".repeat(127));
        assert!(valid_container(&long) && file_name(&long).len() > 255);
        for name in ["slot", long.as_str()] {
            assert!(legacy_dir(root, name).unwrap().is_none());
            let dir = container_dir(root, name);
            let update = Update { dir: dir.clone(), name: name.into(), display: None,
                changes: vec![("new".into(), Some(b"fresh".to_vec()))] };
            assert_eq!(update.submit(), S_OK);
            assert_eq!(read(&Container { name: name.into(), dir }, None).unwrap(),
                [("new".to_string(), b"fresh".to_vec())]);
            assert_eq!(delete(root, name), S_OK);
            assert_eq!(fs::read(old.join("save")).unwrap(), b"other case");
        }
        assert_eq!(legacy_dir(root, "Slot").unwrap(), Some(old));
    }

    #[test]
    fn a_conflicting_legacy_path_does_not_count_as_a_missing_save() {
        let fixture = Fixture::new();
        let old = fixture.0.join("slot");
        fs::write(&old, b"personal file").unwrap();
        let dir = container_dir(&fixture.0, "slot");
        let update = Update { dir: dir.clone(), name: "slot".into(), display: None,
            changes: vec![("save".into(), Some(b"new".to_vec()))] };
        assert_eq!(update.submit(), NO_ACCESS);
        assert!(!dir.exists());
        assert_eq!(delete(&fixture.0, "slot"), NO_ACCESS);
        assert_eq!(fs::read(old).unwrap(), b"personal file");
    }

    #[cfg(windows)]
    #[test]
    fn a_failed_quarantine_leaves_the_current_version_live() {
        use std::os::windows::fs::OpenOptionsExt;
        let fixture = Fixture::new();
        let root = &fixture.0;
        let old = root.join("slot");
        let dir = container_dir(root, "slot");
        fs::create_dir(&old).unwrap();
        fs::write(old.join("save"), b"old").unwrap();
        commit(&dir, 1, "slot", "", &[("save", Source::Data(b"active"))]).unwrap();
        // Open a directory without FILE_SHARE_DELETE to exercise a real rename failure.
        let lock = fs::OpenOptions::new().read(true).share_mode(3)
            .custom_flags(0x0200_0000).open(&old).unwrap();
        assert_eq!(delete(root, "slot"), NO_ACCESS);
        assert_eq!(fs::read(dir.join("v1/0")).unwrap(), b"active");
        assert_eq!(fs::read(old.join("save")).unwrap(), b"old");
        drop(lock);
        assert_eq!(delete(root, "slot"), S_OK);
        assert!(containers(root).is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn a_locked_blob_is_retryable_without_shadowing_the_old_save() {
        use std::os::windows::fs::OpenOptionsExt;
        let fixture = Fixture::new();
        let old = fixture.0.join("slot");
        fs::create_dir(&old).unwrap();
        let save = old.join("save");
        fs::write(&save, b"locked").unwrap();
        let lock = fs::OpenOptions::new().read(true).share_mode(0).open(&save).unwrap();
        assert!(containers(&fixture.0).is_empty());
        assert!(!container_dir(&fixture.0, "slot").exists());
        drop(lock);
        assert_eq!(fs::read(&save).unwrap(), b"locked");
        let dir = container_dir(&fixture.0, "slot");
        let update = Update { dir: dir.clone(), name: "slot".into(), display: None,
            changes: vec![("note".into(), Some(b"new".to_vec()))] };
        assert_eq!(update.submit(), S_OK);
        assert_eq!(read(&Container { name: "slot".into(), dir }, None).unwrap(), [
            ("note".to_string(), b"new".to_vec()), ("save".to_string(), b"locked".to_vec())
        ]);
        assert!(!old.exists());
    }

    #[test]
    fn copied_blob_survives_removal_of_its_source() {
        let fixture = Fixture::new();
        let source = fixture.0.join("source");
        let target = fixture.0.join("target");
        fs::write(&source, b"kept").unwrap();
        copy_flushed(&source, &target).unwrap();
        fs::remove_file(&source).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"kept");
        assert!(copy_flushed(&source, &target).is_err());
    }
}

/// Do not construct root.join(file_name(name)): a valid new name may exceed
/// the old filesystem component limit, and a case-insensitive lookup could
/// consume a different slot. Only a missing provider or no exact match is absent.
fn legacy_dir(root: &Path, name: &str) -> std::io::Result<Option<PathBuf>> {
    use std::io::{Error, ErrorKind};
    let entries = match std::fs::read_dir(root) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let mut matched = None;
    for entry in entries {
        let entry = entry?;
        if entry.file_name().to_str().and_then(legacy_name).as_deref() != Some(name) {
            continue;
        }
        let meta = entry.metadata()?;
        if linked(&meta) || !meta.is_dir() || matched.is_some() {
            return Err(Error::new(ErrorKind::InvalidData, "invalid or ambiguous legacy save folder"));
        }
        matched = Some(entry.path());
    }
    Ok(matched)
}

/// A conflicting old slot or a blob left after incomplete cleanup must not
/// become the live save again when the versioned slot is deleted. Keep the
/// whole old folder recoverable under a name ignored by both save scanners.
/// This happens first: a failed rename cannot lose the committed version.
fn quarantine_legacy(root: &Path, name: &str, dir: &Path) -> std::io::Result<()> {
    use std::fs;
    use std::io::ErrorKind;

    let Some(old) = legacy_dir(root, name)? else {
        return Ok(());
    };
    let mut has_blob = false;
    for child in fs::read_dir(&old)? {
        if child?.file_name().to_str().and_then(legacy_name).is_some() {
            has_blob = true;
            break;
        }
    }
    if !has_blob {
        return Ok(()); // Leave a folder with only unrelated files in place.
    }
    let mut backup = dir.with_extension("legacy");
    let mut suffix = 0_u64;
    loop {
        match fs::symlink_metadata(&backup) {
            Err(e) if e.kind() == ErrorKind::NotFound => break,
            Err(e) => return Err(e),
            Ok(_) => {
                suffix += 1;
                backup = dir.with_extension(format!("legacy.{suffix}"));
            }
        }
    }
    fs::rename(&old, &backup)?;
    Ok(())
}

/// Deletes a container: renamed away (one step), then removed.
fn delete(root: &Path, name: &str) -> HRESULT {
    let _saves = saves_lock();
    let dir = container_dir(root, name);
    let committed = match current_named(&dir, name) {
        Ok(version) => version.is_some(),
        Err(e) => return io_error!("load_delete_base", e),
    };
    // A legacy-only slot may have failed to migrate at provider open.
    if let Err(e) = quarantine_legacy(root, name, &dir) {
        return io_error!("quarantine_legacy", e);
    }
    if !committed {
        return S_OK;
    }
    let gone = dir.with_extension("gone");
    let _ = std::fs::remove_dir_all(&gone);
    if let Err(e) = std::fs::rename(&dir, &gone) {
        return io_error!("delete_container", e);
    }
    let _ = std::fs::remove_dir_all(&gone);
    S_OK
}

/// The title's blob records have a 32-bit size even on a 64-bit host.
fn blob_size(bytes: u64) -> Result<u32, HRESULT> {
    u32::try_from(bytes).map_err(|_| {
        save_warning!("blob_size", "size_out_of_range", NO_ACCESS);
        NO_ACCESS
    })
}

fn read_payload(path: &Path, expected: u64) -> Result<Vec<u8>, HRESULT> {
    use std::io::Read;

    let size = blob_size(expected)?;
    let file = std::fs::File::open(path).map_err(|e| io_error!("read_blob", e))?;
    // A file can change after the manifest scan. Probe one byte past the
    // recorded length so growth cannot silently produce a truncated save.
    let mut data = Vec::new();
    data.try_reserve_exact(size as usize + 1).map_err(|_| NO_ACCESS)?;
    file.take(expected + 1).read_to_end(&mut data).map_err(|e| io_error!("read_blob", e))?;
    if data.len() != size as usize {
        save_warning!("read_blob", "size_changed", NO_ACCESS);
        return Err(NO_ACCESS);
    }
    Ok(data)
}

/// Reads the named blobs (all of them for `None`) of a container.
fn read(c: &Container, names: Option<Vec<String>>) -> Result<Vec<(String, Vec<u8>)>, HRESULT> {
    let _saves = saves_lock();
    let version = current_named(&c.dir, &c.name)
        .map_err(|e| io_error!("load_read_base", e))?
        .ok_or(BLOB_NOT_FOUND)?;
    let names = names.unwrap_or_else(|| version.blobs.clone());
    names
        .into_iter()
        .map(|name| {
            let i = version.blobs.iter().position(|b| *b == name).ok_or(BLOB_NOT_FOUND)?;
            let data = read_payload(&version.blob(i), version.blob_sizes[i])?;
            Ok((name, data))
        })
        .collect()
}

/// One blob as the public API lays it out: name, size, data.
const BLOB: usize = 24;

/// Blobs laid out as the title reads them: the blob array, then each name
/// (NUL-terminated) and its data, with pointers `base` plus offset.
fn layout(blobs: &[(String, Vec<u8>)], base: usize) -> Result<Vec<u8>, HRESULT> {
    let mut out = vec![0u8; blobs.len() * BLOB];
    for (i, (name, data)) in blobs.iter().enumerate() {
        let size = blob_size(data.len() as u64)?;
        let name_at = base + out.len();
        out.extend_from_slice(name.as_bytes());
        out.push(0);
        let data_at = base + out.len();
        out.extend_from_slice(data);
        let entry = &mut out[i * BLOB..(i + 1) * BLOB];
        entry[..8].copy_from_slice(&name_at.to_le_bytes());
        entry[8..12].copy_from_slice(&size.to_le_bytes());
        entry[16..].copy_from_slice(&data_at.to_le_bytes());
    }
    Ok(out)
}

/// The names a title passes (`count` strings, or all blobs if null).
fn names(names: *const *const c_char, count: u32) -> Option<Vec<String>> {
    if names.is_null() {
        return None;
    }
    // SAFETY: the title passes `count` strings.
    let names = unsafe { std::slice::from_raw_parts(names, count as usize) };
    Some(names.iter().map(|&n| text(n).unwrap_or_default()).collect())
}

type This = *const Object;
type ContainerCallback = extern "system" fn(*const ContainerInfo, *mut c_void) -> bool;
type BlobCallback = extern "system" fn(*const BlobInfo, *mut c_void) -> bool;

#[repr(C)]
pub struct ContainerInfo {
    pub name: *const c_char,
    pub display_name: *const c_char,
    pub blob_count: u32,
    pub total_size: u64,
    pub last_modified: i64,
    pub needs_sync: bool,
}

#[repr(C)]
pub struct BlobInfo {
    pub name: *const c_char,
    pub size: u32,
}

/// Calls `callback` with the information of each container that passes
/// `keep` until it returns false; never under our lock (it may call us).
fn report(root: &Path, keep: impl Fn(&str) -> bool, context: *mut c_void, callback: ContainerCallback) {
    let infos: Vec<(CString, CString, u32, u64, i64)> = {
        let _saves = saves_lock();
        summaries(root)
            .into_iter()
            .filter(|v| keep(&v.name))
            .map(|v| {
                let modified = std::fs::metadata(v.dir.join(MANIFEST))
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs() as i64);
                (cstring(&v.name), cstring(&v.display), v.count, v.bytes, modified)
            })
            .collect()
    };
    for (name, display, blob_count, total_size, last_modified) in &infos {
        let info = ContainerInfo {
            name: name.as_ptr(),
            display_name: display.as_ptr(),
            blob_count: *blob_count,
            total_size: *total_size,
            last_modified: *last_modified,
            needs_sync: false,
        };
        if !callback(&info, context) {
            break;
        }
    }
}

fn cstring(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}

static INIT: u8 = 0;
static QUOTA_CALL: u8 = 0;
static DELETE: u8 = 0;
static READ: u8 = 0;
static SUBMIT: u8 = 0;

extern "system" fn initialize_async(
    _: This,
    _user: *const c_void,
    config: *const c_char,
    _sync_on_demand: bool,
    block: *mut AsyncBlock,
) -> HRESULT {
    let saves = runtime::title().saves();
    let result = if saves.parent().is_none_or(|p| p.as_os_str().is_empty()) {
        save_warning!("open_provider", "missing_save_root", NO_ACCESS);
        Err(NO_ACCESS)
    } else {
        Provider::open(&saves, text(config).as_deref()).map(|p| xasync::bytes(give(p)))
    };
    xasync::finished_with(block, (&raw const INIT).cast(), result)
}
extern "system" fn initialize_result(
    _: This,
    block: *mut AsyncBlock,
    out: *mut *mut Provider,
) -> HRESULT {
    xasync::result(block, (&raw const INIT).cast(), out)
}
extern "system" fn close_provider(_: This, provider: *mut Provider) {
    take(provider);
}

extern "system" fn quota_async(
    _: This,
    provider: *const Provider,
    block: *mut AsyncBlock,
) -> HRESULT {
    let result = get(provider)
        .ok_or(E_INVALIDARG)
        .map(|p| xasync::bytes(p.remaining() as i64));
    xasync::finished_with(block, (&raw const QUOTA_CALL).cast(), result)
}
extern "system" fn quota_result(_: This, block: *mut AsyncBlock, out: *mut i64) -> HRESULT {
    xasync::result(block, (&raw const QUOTA_CALL).cast(), out)
}

extern "system" fn delete_async(
    _: This,
    provider: *const Provider,
    name: *const c_char,
    block: *mut AsyncBlock,
) -> HRESULT {
    let hr = match (get(provider), text(name)) {
        (Some(p), Some(name)) if valid_container(&name) => delete(&p.root, &name),
        (Some(_), Some(_)) => INVALID_CONTAINER_NAME,
        _ => E_INVALIDARG,
    };
    xasync::finished(block, (&raw const DELETE).cast(), hr)
}
extern "system" fn delete_result(_: This, block: *mut AsyncBlock) -> HRESULT {
    let none = std::ptr::null_mut();
    xasync::XAsyncGetResult(block, (&raw const DELETE).cast(), 0, none, none.cast())
}

/// Reports the container if it exists; a missing one is no error, the
/// callback just does not run.
extern "system" fn container_info(
    _: This,
    provider: *const Provider,
    name: *const c_char,
    context: *mut c_void,
    callback: Option<ContainerCallback>,
) -> HRESULT {
    let (Some(p), Some(name), Some(callback)) = (get(provider), text(name), callback) else {
        return E_INVALIDARG;
    };
    if !valid_container(&name) {
        return INVALID_CONTAINER_NAME;
    }
    report(&p.root, |n| n == name, context, callback);
    S_OK
}

extern "system" fn enumerate_containers(
    _: This,
    provider: *const Provider,
    context: *mut c_void,
    callback: Option<ContainerCallback>,
) -> HRESULT {
    let (Some(p), Some(callback)) = (get(provider), callback) else {
        return E_INVALIDARG;
    };
    report(&p.root, |_| true, context, callback);
    S_OK
}

/// The container exists once an update to it is submitted.
extern "system" fn create_container(
    _: This,
    provider: *const Provider,
    name: *const c_char,
    out: *mut *mut Container,
) -> HRESULT {
    let (Some(p), Some(name)) = (get(provider), text(name)) else {
        return E_INVALIDARG;
    };
    if !valid_container(&name) {
        return INVALID_CONTAINER_NAME;
    }
    put(out, give(p.container(&name)))
}
extern "system" fn close_container(_: This, container: *mut Container) {
    take(container);
}

extern "system" fn enumerate_blobs(
    _: This,
    container: *const Container,
    prefix: *const c_char,
    context: *mut c_void,
    callback: Option<BlobCallback>,
) -> HRESULT {
    let (Some(c), Some(callback)) = (get(container), callback) else {
        return E_INVALIDARG;
    };
    let prefix = text(prefix).unwrap_or_default();
    let blobs = {
        let _saves = saves_lock();
        match current_named(&c.dir, &c.name) {
            Ok(Some(v)) => v.blobs.into_iter().zip(v.blob_sizes).collect(),
            Ok(None) => Vec::new(),
            Err(e) => {
                save_warning!("enumerate_blobs", e.kind());
                Vec::new()
            }
        }
    };
    for (name, size) in blobs.into_iter().filter(|(n, _)| n.starts_with(&prefix)) {
        let Ok(size) = blob_size(size) else { continue };
        let name = cstring(&name);
        let info = BlobInfo {
            name: name.as_ptr(),
            size,
        };
        if !callback(&info, context) {
            break;
        }
    }
    S_OK
}

extern "system" fn read_blobs(
    _: This,
    container: *const Container,
    blob_names: *const *const c_char,
    count: *mut u32,
    size: usize,
    out: *mut u8,
) -> HRESULT {
    let Some(c) = get(container) else {
        return E_INVALIDARG;
    };
    // SAFETY: the title passes its count.
    let wanted = unsafe { count.as_ref() }.copied().unwrap_or(0);
    let blobs = match read(c, names(blob_names, wanted)) {
        Ok(blobs) => blobs,
        Err(hr) => return hr,
    };
    let bytes = match layout(&blobs, out as usize) {
        Ok(bytes) => bytes,
        Err(hr) => return hr,
    };
    if out.is_null() || size < bytes.len() {
        return BUFFER_TOO_SMALL;
    }
    // SAFETY: the buffer holds `size` bytes, checked above.
    unsafe { out.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len()) };
    put(count, blobs.len() as u32)
}

/// Read at once; the result holds the layout with pointers relative to the
/// title's buffer, fixed up when the title takes it.
extern "system" fn read_async(
    _: This,
    container: *const Container,
    blob_names: *const *const c_char,
    count: u32,
    block: *mut AsyncBlock,
) -> HRESULT {
    let result = match get(container) {
        Some(c) => read(c, names(blob_names, count)).and_then(|blobs| layout(&blobs, 0)),
        None => Err(E_INVALIDARG),
    };
    xasync::finished_with(block, (&raw const READ).cast(), result)
}
extern "system" fn read_result(
    _: This,
    block: *mut AsyncBlock,
    size: usize,
    out: *mut u8,
    count: *mut u32,
) -> HRESULT {
    let mut used = 0;
    let hr = xasync::XAsyncGetResult(block, (&raw const READ).cast(), size, out.cast(), &mut used);
    // The documented error for a small buffer; the result stays for a
    // retry with a larger one.
    if hr == xasync::E_NOT_SUFFICIENT_BUFFER {
        return BUFFER_TOO_SMALL;
    }
    if hr < 0 {
        return hr;
    }
    // The first name follows the blob array, so its offset gives the count.
    let blobs = if used == 0 {
        0
    } else {
        // SAFETY: the result holds at least one blob entry.
        unsafe { out.cast::<usize>().read_unaligned() / BLOB }
    };
    for i in 0..blobs {
        for field in [0, 16] {
            // SAFETY: within the blob array just written.
            unsafe {
                let p = out.add(i * BLOB + field).cast::<usize>();
                p.write_unaligned(p.read_unaligned() + out as usize);
            }
        }
    }
    put(count, blobs as u32)
}

extern "system" fn create_update(
    _: This,
    container: *const Container,
    display: *const c_char,
    out: *mut *mut Arc<Update>,
) -> HRESULT {
    let Some(c) = get(container) else {
        return E_INVALIDARG;
    };
    put(
        out,
        give(Arc::new(Update {
            name: c.name.clone(),
            dir: c.dir.clone(),
            display: text(display),
            changes: Vec::new(),
        })),
    )
}
extern "system" fn close_update(_: This, update: *mut Arc<Update>) {
    take(update);
}

extern "system" fn write_blob(
    _: This,
    update: *mut Arc<Update>,
    name: *const c_char,
    data: *const u8,
    size: usize,
) -> HRESULT {
    // SAFETY: a handle we gave out; the title does not use it concurrently.
    let (Some(update), Some(name)) = (unsafe { update.as_mut() }, text(name)) else {
        return E_INVALIDARG;
    };
    if name.is_empty() || (data.is_null() && size > 0) {
        return E_INVALIDARG;
    }
    if size > MAX_UPDATE {
        save_warning!("write_blob", "update_too_big", UPDATE_TOO_BIG);
        return UPDATE_TOO_BIG;
    }
    let data = if size == 0 {
        Vec::new()
    } else {
        // SAFETY: the title passes `size` bytes.
        unsafe { std::slice::from_raw_parts(data, size) }.to_vec()
    };
    Arc::make_mut(update).changes.push((name, Some(data)));
    S_OK
}

extern "system" fn delete_blob(_: This, update: *mut Arc<Update>, name: *const c_char) -> HRESULT {
    // SAFETY: as in `write_blob`.
    match (unsafe { update.as_mut() }, text(name)) {
        (Some(update), Some(name)) if !name.is_empty() => {
            Arc::make_mut(update).changes.push((name, None));
            S_OK
        }
        _ => E_INVALIDARG,
    }
}

extern "system" fn submit_async(
    _: This,
    update: *const Arc<Update>,
    block: *mut AsyncBlock,
) -> HRESULT {
    let identity = (&raw const SUBMIT).cast();
    let Some(snapshot) = get(update).cloned() else {
        return xasync::finished(block, identity, E_INVALIDARG);
    };
    // Cancellation ends the wait, not the accepted commit. A callback
    // entering the FIFO must already be behind this snapshot.
    SAVES.schedule(
        || xasync::pending_status(block, identity),
        move |turn| snapshot.apply(turn),
    )
}
extern "system" fn submit_result(_: This, block: *mut AsyncBlock) -> HRESULT {
    let none = std::ptr::null_mut();
    xasync::XAsyncGetResult(block, (&raw const SUBMIT).cast(), 0, none, none.cast())
}

static VTABLE: Methods<30> = Methods([
    missing::<0> as *const (),
    add_ref as *const (),
    add_ref as *const (),
    missing::<3> as *const (),         // 0x18 initialize (blocking)
    initialize_async as *const (),     // 0x20
    initialize_result as *const (),    // 0x28
    close_provider as *const (),       // 0x30
    missing::<7> as *const (),         // 0x38 remaining quota (blocking)
    quota_async as *const (),          // 0x40
    quota_result as *const (),         // 0x48
    missing::<10> as *const (),        // 0x50 delete (blocking)
    delete_async as *const (),         // 0x58
    delete_result as *const (),        // 0x60
    container_info as *const (),       // 0x68
    enumerate_containers as *const (), // 0x70
    missing::<15> as *const (),        // 0x78 by name prefix
    create_container as *const (),     // 0x80
    close_container as *const (),      // 0x88
    missing::<18> as *const (),        // 0x90 all blob info
    enumerate_blobs as *const (),      // 0x98 by name prefix
    read_blobs as *const (),           // 0xa0
    read_async as *const (),           // 0xa8
    read_result as *const (),          // 0xb0
    create_update as *const (),        // 0xb8
    close_update as *const (),         // 0xc0
    write_blob as *const (),           // 0xc8
    delete_blob as *const (),          // 0xd0
    missing::<27> as *const (),        // 0xd8 submit (blocking)
    submit_async as *const (),         // 0xe0
    submit_result as *const (),        // 0xe8
]);

/// A newer version whose manifest lost its tail (#5210) does not displace
/// the last complete save. Cut at a string boundary, the manifest still
/// parses, with fewer blob names (or none) whose files the version holds,
/// and before the count it was read as the whole save, pruning the older one.
#[cfg(test)]
#[test]
fn a_newer_version_with_a_torn_manifest_does_not_displace_the_last_complete_save() {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let base = std::env::temp_dir().join(format!("larp-torn-{}-{unique}", std::process::id()));
    let full = manifest("slot", "Slot", &["a", "b", "c"]);
    let mut displaced = Vec::new();
    for cut in 0..full.len() {
        let root = base.join(cut.to_string());
        let dir = container_dir(&root, "slot");
        let old = [
            ("a", Source::Data(b"old a")),
            ("b", Source::Data(b"old b")),
            ("c", Source::Data(b"old c")),
        ];
        commit(&dir, 1, "slot", "Slot", &old).unwrap();
        let new = [
            ("a", Source::Data(b"new a")),
            ("b", Source::Data(b"new b")),
            ("c", Source::Data(b"new c")),
        ];
        commit(&dir, 2, "slot", "Slot", &new).unwrap();
        std::fs::write(dir.join("v2").join(MANIFEST), &full[..cut]).unwrap();
        let c = Container {
            dir: dir.clone(),
            name: "slot".into(),
        };
        let read = read(&c, None);
        if !dir.join("v1").is_dir()
            || read
                .as_ref()
                .map_or(true, |b| b.len() != 3 || b[0].1 != b"old a")
        {
            displaced.push(cut);
        }
    }
    let _ = std::fs::remove_dir_all(&base);
    assert_eq!(
        displaced,
        [0_usize; 0],
        "cuts of {} bytes that displaced v1",
        full.len()
    );
}

/// The count sits beside the manifest, which keeps its bytes, so a build
/// without the count still reads the saves this one writes. A version from
/// before the count (no `blobs` file) and an empty save still load; a count
/// that does not match, or was itself cut short, is skipped.
#[cfg(test)]
#[test]
fn the_blob_count_keeps_old_and_empty_saves_readable() {
    assert_eq!(
        manifest("s", "", &["ab"]),
        b"\x01\0\0\0s\0\0\0\0\x02\0\0\0ab"
    );
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("larp-count-{}-{unique}", std::process::id()));
    let names = |dir: &Path, name: &str| {
        let c = Container {
            dir: dir.to_owned(),
            name: name.into(),
        };
        read(&c, None)
            .unwrap()
            .into_iter()
            .map(|(n, d)| (n, String::from_utf8(d).unwrap()))
            .collect::<Vec<_>>()
    };

    // Written before the count.
    let dir = container_dir(&root, "old");
    commit(&dir, 1, "old", "", &[("a", Source::Data(b"kept"))]).unwrap();
    assert_eq!(
        std::fs::read(dir.join("v1").join(BLOB_COUNT)).unwrap(),
        1_u32.to_le_bytes()
    );
    std::fs::remove_file(dir.join("v1").join(BLOB_COUNT)).unwrap();
    assert_eq!(names(&dir, "old"), [("a".to_owned(), "kept".to_owned())]);

    // An empty save is a whole one.
    let dir = container_dir(&root, "empty");
    commit(&dir, 1, "empty", "", &[("a", Source::Data(b"first"))]).unwrap();
    commit(&dir, 2, "empty", "", &[]).unwrap();
    assert!(names(&dir, "empty").is_empty());
    assert!(!dir.join("v1").exists());

    // A count that does not match the manifest, or is cut short.
    for count in [&2_u32.to_le_bytes()[..], &[1, 0][..], &[][..]] {
        let dir = container_dir(&root.join(count.len().to_string()), "bad");
        commit(&dir, 1, "bad", "", &[("a", Source::Data(b"good"))]).unwrap();
        commit(&dir, 2, "bad", "", &[("a", Source::Data(b"newer"))]).unwrap();
        std::fs::write(dir.join("v2").join(BLOB_COUNT), count).unwrap();
        assert_eq!(
            names(&dir, "bad"),
            [("a".to_owned(), "good".to_owned())],
            "count {count:?}"
        );
        assert!(dir.join("v1").is_dir());
    }
    std::fs::remove_dir_all(root).unwrap();
}
