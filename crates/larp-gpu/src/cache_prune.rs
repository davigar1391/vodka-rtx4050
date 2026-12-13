//! Automatic pruning of unreachable precompiled shader cache entries when the
//! shader translator changes across VODKA versions.
//!
//! `shader_cache` keys every translated shader by a BLAKE3 hash that includes
//! the normalized sources of `larp-shader` and `shader_cache.rs`. When a VODKA
//! update changes the translator, every entry produced by the previous
//! translator becomes permanently unreachable on disk while unaffected updates
//! (0% invalidation) keep reusing all existing entries.
//!
//! Keeping this module separate from `shader_cache.rs` avoids invalidating
//! existing shader caches on its own introduction.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;
use std::sync::OnceLock;

const MARKER_FILE: &str = "translator-build.txt";

#[derive(Debug, Default, PartialEq, Eq)]
struct PruneReport {
    removed_files: u64,
    removed_bytes: u64,
}

/// Whether automatic pruning of stale shader caches and superseded pipeline
/// blobs is enabled (`LARP_PRUNE_CACHE`; on by default, `0`/`off`/`false`/`no`
/// disables it).
pub(crate) fn pruning_enabled() -> bool {
    parse_prune_flag(std::env::var_os("LARP_PRUNE_CACHE").as_deref())
}

fn parse_prune_flag(value: Option<&std::ffi::OsStr>) -> bool {
    let Some(raw) = value else {
        return true;
    };
    let lossy = raw.to_string_lossy();
    let trimmed = lossy.trim();
    if trimmed.is_empty() {
        return true;
    }
    !matches!(
        trimmed.to_ascii_lowercase().as_str(),
        "0" | "off" | "false" | "no"
    )
}

/// Removes unreachable `larp-pipeline` shader cache entries in `dir` if `dir`
/// was populated by a different translator build, and records the current
/// translator build ID.
pub fn prune_stale_shaders(dir: &Path) {
    if !pruning_enabled() {
        tracing::debug!("shader cache: stale entry pruning disabled (LARP_PRUNE_CACHE)");
        return;
    }
    let report = prune_stale_shaders_for(dir, translator_build_id());
    if report.removed_files > 0 {
        tracing::info!(
            removed_files = report.removed_files,
            removed_mb = report.removed_bytes >> 20,
            "shader cache: pruned entries from previous translator build"
        );
    }
}

/// Stable 64-hex-char identifier of the compiled shader translator sources
/// (`larp-shader` + `shader_cache.rs`, ignoring comments and whitespace to
/// match `shader_cache::build`).
pub(crate) fn translator_build_id() -> &'static str {
    static ID: OnceLock<String> = OnceLock::new();
    ID.get_or_init(|| {
        let mut hash = blake3::Hasher::new();
        for source in larp_shader::sources()
            .iter()
            .copied()
            .chain([include_str!("shader_cache.rs")])
        {
            hash_source_normalized(&mut hash, source);
        }
        hash.finalize().to_hex().to_string()
    })
}

fn prune_stale_shaders_for(dir: &Path, current_id: &str) -> PruneReport {
    let marker = dir.join(MARKER_FILE);
    match fs::read_to_string(&marker) {
        Ok(previous) => {
            let previous = previous.trim();
            if previous == current_id {
                return PruneReport::default();
            }
            // Only prune when the marker holds a valid 64-hex build ID so a
            // corrupt or hand-edited file cannot trigger accidental deletion.
            let report = if is_lower_hex(previous, 64) {
                remove_cache_buckets(dir)
            } else {
                PruneReport::default()
            };
            if let Err(e) = write_marker(&marker, current_id) {
                tracing::warn!(error = %e, path = %marker.display(), "shader cache: could not update translator build marker");
            }
            report
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            // First run on a build that writes the marker: preserve existing
            // entries (they may still be valid if the translator did not change)
            // and record the current build for future updates.
            if dir.is_dir()
                && let Err(err) = write_marker(&marker, current_id)
            {
                tracing::warn!(error = %err, path = %marker.display(), "shader cache: could not write translator build marker");
            }
            PruneReport::default()
        }
        Err(e) => {
            tracing::warn!(error = %e, path = %marker.display(), "shader cache: could not read translator build marker");
            PruneReport::default()
        }
    }
}

fn remove_cache_buckets(dir: &Path) -> PruneReport {
    let mut report = PruneReport::default();
    let Ok(entries) = fs::read_dir(dir) else {
        return report;
    };
    for bucket in entries.flatten() {
        let name = bucket.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if !is_lower_hex(name_str, 2) {
            continue;
        }
        let bucket_path = bucket.path();
        let Ok(bucket_meta) = fs::symlink_metadata(&bucket_path) else {
            continue;
        };
        if !bucket_meta.is_dir() || is_linked(&bucket_meta) {
            continue;
        }
        let Ok(files) = fs::read_dir(&bucket_path) else {
            continue;
        };
        for file in files.flatten() {
            let fname = file.file_name();
            let Some(fname_str) = fname.to_str() else {
                continue;
            };
            if !is_lower_hex(fname_str, 62) {
                continue;
            }
            let file_path = file.path();
            let Ok(meta) = fs::symlink_metadata(&file_path) else {
                continue;
            };
            if !meta.is_file() || is_linked(&meta) {
                continue;
            }
            if fs::remove_file(&file_path).is_ok() {
                report.removed_files += 1;
                report.removed_bytes += meta.len();
            }
        }
        let _ = fs::remove_dir(&bucket_path);
    }
    report
}

fn write_marker(path: &Path, id: &str) -> io::Result<()> {
    let tmp = path.with_file_name(format!("translator-build.{}.tmp", std::process::id()));
    let result = File::create(&tmp)
        .and_then(|mut file| {
            file.write_all(id.as_bytes())?;
            file.write_all(b"\n")?;
            file.sync_data()
        })
        .and_then(|()| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

fn is_lower_hex(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub(crate) fn is_linked(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    meta.is_symlink()
}

/// Same comment/whitespace normalization as `shader_cache::hash_source_normalized`
/// so comment-only edits never change `translator_build_id`.
fn hash_source_normalized(hash: &mut blake3::Hasher, source: &str) {
    let bytes = source.as_bytes();
    let mut norm = Vec::with_capacity(bytes.len());
    let mut i = 0;
    let mut in_str = false;
    let mut in_char = false;
    let mut block_depth = 0usize;
    let mut last_ws = true;
    while i < bytes.len() {
        let b = bytes[i];
        if block_depth > 0 {
            if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
                block_depth += 1;
                i += 2;
            } else if b == b'*' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                block_depth -= 1;
                i += 2;
                if block_depth == 0 && !last_ws {
                    norm.push(b' ');
                    last_ws = true;
                }
            } else {
                i += 1;
            }
            continue;
        }
        if in_str {
            norm.push(b);
            if b == b'\\' && i + 1 < bytes.len() {
                norm.push(bytes[i + 1]);
                i += 2;
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
            last_ws = false;
            i += 1;
            continue;
        }
        if in_char {
            norm.push(b);
            if b == b'\\' && i + 1 < bytes.len() {
                norm.push(bytes[i + 1]);
                i += 2;
                continue;
            }
            if b == b'\'' {
                in_char = false;
            }
            last_ws = false;
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            block_depth = 1;
            i += 2;
            continue;
        }
        if b.is_ascii_whitespace() {
            if !last_ws {
                norm.push(b' ');
                last_ws = true;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_str = true;
        } else if b == b'\'' && i + 2 < bytes.len() && (bytes[i + 1] == b'\\' || bytes[i + 2] == b'\'') {
            in_char = true;
        }
        norm.push(b);
        last_ws = false;
        i += 1;
    }
    while norm.last() == Some(&b' ') {
        norm.pop();
    }
    hash.update(&(norm.len() as u64).to_le_bytes());
    hash.update(&norm);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "larp-cache-prune-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn hex_id(digit: char) -> String {
        std::iter::repeat_n(digit, 64).collect()
    }

    fn entry_path(dir: &Path, bucket: &str, digit: char) -> std::path::PathBuf {
        let name: String = std::iter::repeat_n(digit, 62).collect();
        dir.join(bucket).join(name)
    }

    #[test]
    fn first_run_writes_marker_without_deleting_existing_entries() {
        let dir = scratch("first-run");
        let entry = entry_path(&dir, "ab", '1');
        fs::create_dir_all(entry.parent().unwrap()).unwrap();
        fs::write(&entry, b"cached-dxil").unwrap();

        let id = hex_id('a');
        let report = prune_stale_shaders_for(&dir, &id);
        assert_eq!(report, PruneReport::default());
        assert!(entry.is_file());
        assert_eq!(fs::read_to_string(dir.join(MARKER_FILE)).unwrap().trim(), id);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn same_build_leaves_entries_untouched() {
        let dir = scratch("same-build");
        let entry = entry_path(&dir, "cd", '2');
        fs::create_dir_all(entry.parent().unwrap()).unwrap();
        fs::write(&entry, b"cached-dxil").unwrap();
        let id = hex_id('b');
        fs::write(dir.join(MARKER_FILE), format!("{id}\n")).unwrap();

        let report = prune_stale_shaders_for(&dir, &id);
        assert_eq!(report, PruneReport::default());
        assert!(entry.is_file());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn changed_build_prunes_stale_entries_and_preserves_unrelated_files() {
        let dir = scratch("changed-build");
        let stale1 = entry_path(&dir, "0a", '3');
        let stale2 = entry_path(&dir, "ff", '4');
        let user_in_bucket = dir.join("0a").join("notes.txt");
        let user_dir = dir.join("custom");
        let user_file = user_dir.join("keep.bin");

        fs::create_dir_all(stale1.parent().unwrap()).unwrap();
        fs::create_dir_all(stale2.parent().unwrap()).unwrap();
        fs::create_dir_all(&user_dir).unwrap();
        fs::write(&stale1, b"old-shader-1").unwrap();
        fs::write(&stale2, b"old-shader-22").unwrap();
        fs::write(&user_in_bucket, b"keep-me").unwrap();
        fs::write(&user_file, b"keep-me-too").unwrap();

        let old_id = hex_id('1');
        let new_id = hex_id('2');
        fs::write(dir.join(MARKER_FILE), format!("{old_id}\n")).unwrap();

        let report = prune_stale_shaders_for(&dir, &new_id);
        assert_eq!(report.removed_files, 2);
        assert_eq!(report.removed_bytes, (b"old-shader-1".len() + b"old-shader-22".len()) as u64);
        assert!(!stale1.exists());
        assert!(!stale2.exists());
        assert!(!dir.join("ff").exists(), "empty bucket directory should be removed");
        assert!(user_in_bucket.is_file(), "unrelated file inside bucket must be preserved");
        assert!(user_file.is_file(), "unrelated directory must be preserved");
        assert_eq!(fs::read_to_string(dir.join(MARKER_FILE)).unwrap().trim(), new_id);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_marker_does_not_delete_entries() {
        let dir = scratch("corrupt-marker");
        let entry = entry_path(&dir, "ab", '5');
        fs::create_dir_all(entry.parent().unwrap()).unwrap();
        fs::write(&entry, b"keep").unwrap();
        fs::write(dir.join(MARKER_FILE), "not-a-valid-hash\n").unwrap();

        let new_id = hex_id('c');
        let report = prune_stale_shaders_for(&dir, &new_id);
        assert_eq!(report, PruneReport::default());
        assert!(entry.is_file());
        assert_eq!(fs::read_to_string(dir.join(MARKER_FILE)).unwrap().trim(), new_id);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn comment_only_changes_do_not_change_normalized_hash() {
        let hash = |s: &str| {
            let mut h = blake3::Hasher::new();
            hash_source_normalized(&mut h, s);
            *h.finalize().as_bytes()
        };
        assert_eq!(
            hash("fn f() { let x = 1; }"),
            hash("// leading\nfn  f() {\n  /* block */ let x = 1;\n}")
        );
        assert_ne!(hash("fn f() { let x = 1; }"), hash("fn f() { let x = 2; }"));
    }

    #[test]
    fn parse_prune_flag_respects_off_and_on_values() {
        use std::ffi::OsStr;
        for off in ["0", "off", "OFF", " false ", "no", "No"] {
            assert!(!parse_prune_flag(Some(OsStr::new(off))), "{off:?}");
        }
        assert!(parse_prune_flag(None));
        for on in ["", " ", "1", "on", "true", "yes"] {
            assert!(parse_prune_flag(Some(OsStr::new(on))), "{on:?}");
        }
    }
}
