//! Parallel, cancellable directory scanner.
//!
//! * never follows symlinks
//! * counts on-disk size (blocks) on Unix
//! * counts hard-linked files once
//! * records permission errors instead of failing

use crate::tree::{Entry, Tree};
use rayon::prelude::*;
use serde::Serialize;
use std::collections::HashSet;
use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::UNIX_EPOCH;

const MAX_RECORDED_ERRORS: usize = 200;

/// Shared counters, readable from another thread while a scan runs.
#[derive(Default)]
pub struct Progress {
    pub files: AtomicU64,
    pub dirs: AtomicU64,
    pub bytes: AtomicU64,
    pub errors: AtomicU64,
    pub cancel: AtomicBool,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct ProgressSnapshot {
    pub files: u64,
    pub dirs: u64,
    pub bytes: u64,
    pub errors: u64,
}

impl Progress {
    pub fn snapshot(&self) -> ProgressSnapshot {
        ProgressSnapshot {
            files: self.files.load(Ordering::Relaxed),
            dirs: self.dirs.load(Ordering::Relaxed),
            bytes: self.bytes.load(Ordering::Relaxed),
            errors: self.errors.load(Ordering::Relaxed),
        }
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ScanErrorEntry {
    pub path: String,
    pub message: String,
}

#[derive(Debug)]
pub struct ScanResult {
    pub tree: Tree,
    pub errors: Vec<ScanErrorEntry>,
    pub error_count: u64,
    pub cancelled: bool,
}

#[derive(Debug)]
pub enum ScanError {
    NotADirectory(PathBuf),
    Io(PathBuf, std::io::Error),
}

impl std::fmt::Display for ScanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ScanError::NotADirectory(p) => write!(f, "{} is not a folder", p.display()),
            ScanError::Io(p, e) => write!(f, "cannot read {}: {e}", p.display()),
        }
    }
}

struct Ctx<'a> {
    progress: &'a Progress,
    skip: HashSet<PathBuf>,
    // Hard-link detection needs inode numbers, which only Unix exposes.
    #[cfg_attr(not(unix), allow(dead_code))]
    seen_inodes: Mutex<HashSet<(u64, u64)>>,
    errors: Mutex<Vec<ScanErrorEntry>>,
}

impl Ctx<'_> {
    fn record_error(&self, path: &Path, err: &std::io::Error) {
        self.progress.errors.fetch_add(1, Ordering::Relaxed);
        let mut errors = self.errors.lock().unwrap_or_else(|e| e.into_inner());
        if errors.len() < MAX_RECORDED_ERRORS {
            errors.push(ScanErrorEntry {
                path: path.display().to_string(),
                message: err.to_string(),
            });
        }
    }
}

/// Paths that are virtual or would be counted twice when scanning a system root.
pub fn default_skips(root: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = vec![];
    if cfg!(target_os = "linux") {
        for p in ["/proc", "/sys", "/dev", "/run"] {
            v.push(PathBuf::from(p));
        }
    }
    if cfg!(target_os = "macos") {
        // /System/Volumes/Data is firmlinked into `/` — scanning both doubles everything.
        for p in ["/dev", "/System/Volumes", "/Volumes", "/.vol"] {
            v.push(PathBuf::from(p));
        }
    }
    // Never skip the root the user explicitly asked for.
    v.retain(|p| p != root);
    v
}

pub fn scan(root: &Path, progress: &Progress) -> Result<ScanResult, ScanError> {
    // dunce keeps Windows paths as `C:\...` instead of `\\?\C:\...` when it is safe.
    let root = dunce::canonicalize(root).map_err(|e| ScanError::Io(root.to_path_buf(), e))?;
    let meta = fs::symlink_metadata(&root).map_err(|e| ScanError::Io(root.clone(), e))?;
    if !meta.is_dir() {
        return Err(ScanError::NotADirectory(root));
    }
    let ctx = Ctx {
        progress,
        skip: default_skips(&root).into_iter().collect(),
        seen_inodes: Mutex::new(HashSet::new()),
        errors: Mutex::new(vec![]),
    };
    let mut entry = scan_dir(&root, &meta, &ctx);
    entry.name = root.display().to_string();
    let tree = Tree::from_entry(root, entry);
    Ok(ScanResult {
        tree,
        errors: ctx.errors.into_inner().unwrap_or_else(|e| e.into_inner()),
        error_count: progress.errors.load(Ordering::Relaxed),
        cancelled: progress.is_cancelled(),
    })
}

fn scan_dir(path: &Path, meta: &Metadata, ctx: &Ctx) -> Entry {
    ctx.progress.dirs.fetch_add(1, Ordering::Relaxed);
    let own = disk_size(meta);
    let mut entry = Entry {
        name: file_name(path),
        size: own,
        items: 0,
        mtime: 0,
        used: 0,
        is_dir: true,
        children: vec![],
    };
    if ctx.progress.is_cancelled() {
        return entry;
    }
    let read = match fs::read_dir(path) {
        Ok(r) => r,
        Err(e) => {
            ctx.record_error(path, &e);
            return entry;
        }
    };

    let mut subdirs: Vec<(PathBuf, Metadata)> = vec![];
    for item in read {
        let item = match item {
            Ok(i) => i,
            Err(e) => {
                ctx.record_error(path, &e);
                continue;
            }
        };
        let child_path = item.path();
        // DirEntry::metadata does not follow symlinks.
        let m = match item.metadata() {
            Ok(m) => m,
            Err(e) => {
                ctx.record_error(&child_path, &e);
                continue;
            }
        };
        let ft = m.file_type();
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            if !ctx.skip.contains(&child_path) {
                subdirs.push((child_path, m));
            }
            continue;
        }
        if !ft.is_file() {
            continue; // sockets, fifos, devices
        }
        let size = if counted_before(&m, ctx) {
            0
        } else {
            disk_size(&m)
        };
        ctx.progress.files.fetch_add(1, Ordering::Relaxed);
        ctx.progress.bytes.fetch_add(size, Ordering::Relaxed);
        let mtime = secs(m.modified().ok());
        let used = mtime.max(secs(m.accessed().ok()));
        entry.children.push(Entry {
            name: item.file_name().to_string_lossy().into_owned(),
            size,
            items: 1,
            mtime,
            used,
            is_dir: false,
            children: vec![],
        });
    }

    let dirs: Vec<Entry> = subdirs
        .into_par_iter()
        .map(|(p, m)| scan_dir(&p, &m, ctx))
        .collect();
    entry.children.extend(dirs);

    for c in &entry.children {
        entry.size += c.size;
        entry.items += c.items;
        entry.mtime = entry.mtime.max(c.mtime);
        entry.used = entry.used.max(c.used);
    }
    if entry.mtime == 0 {
        entry.mtime = secs(meta.modified().ok());
        entry.used = entry.mtime;
    }
    entry
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

fn secs(t: Option<std::time::SystemTime>) -> i64 {
    t.and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(unix)]
pub(crate) fn disk_size(m: &Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    m.blocks() * 512
}

#[cfg(not(unix))]
pub(crate) fn disk_size(m: &Metadata) -> u64 {
    m.len()
}

#[cfg(unix)]
fn counted_before(m: &Metadata, ctx: &Ctx) -> bool {
    use std::os::unix::fs::MetadataExt;
    if m.nlink() <= 1 {
        return false;
    }
    let mut seen = ctx.seen_inodes.lock().unwrap_or_else(|e| e.into_inner());
    !seen.insert((m.dev(), m.ino()))
}

#[cfg(not(unix))]
fn counted_before(_m: &Metadata, _ctx: &Ctx) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn write(path: &Path, bytes: usize) {
        if let Some(p) = path.parent() {
            fs::create_dir_all(p).unwrap();
        }
        let mut f = fs::File::create(path).unwrap();
        f.write_all(&vec![7u8; bytes]).unwrap();
    }

    #[test]
    fn scans_sizes_and_counts() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(&root.join("a/one.bin"), 100_000);
        write(&root.join("a/b/two.bin"), 50_000);
        write(&root.join("three.txt"), 10);
        fs::create_dir_all(root.join("empty")).unwrap();

        let progress = Progress::default();
        let res = scan(root, &progress).unwrap();
        let t = &res.tree;
        assert_eq!(t.root().items, 3);
        assert!(!res.cancelled);
        assert_eq!(res.error_count, 0);
        assert!(t.root().size >= 150_010, "size {}", t.root().size);
        let a = t.find(&t.root_path.join("a")).unwrap();
        assert_eq!(t.nodes[a as usize].items, 2);
        // the largest child comes first
        let first = t.children(0).next().unwrap();
        assert_eq!(&*t.nodes[first as usize].name, "a");
        let snap = progress.snapshot();
        assert_eq!(snap.files, 3);
        assert_eq!(snap.dirs, 4);
    }

    #[test]
    fn rejects_files_as_root() {
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join("f.txt");
        write(&f, 1);
        assert!(matches!(
            scan(&f, &Progress::default()),
            Err(ScanError::NotADirectory(_))
        ));
    }

    #[test]
    fn missing_root_is_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(scan(&tmp.path().join("nope"), &Progress::default()).is_err());
    }

    #[test]
    fn cancel_stops_early() {
        let tmp = tempfile::tempdir().unwrap();
        for i in 0..20 {
            write(&tmp.path().join(format!("d{i}/f.bin")), 10);
        }
        let progress = Progress::default();
        progress.cancel();
        let res = scan(tmp.path(), &progress).unwrap();
        assert!(res.cancelled);
        assert_eq!(res.tree.root().items, 0);
    }

    #[cfg(unix)]
    #[test]
    fn does_not_follow_symlinks() {
        let tmp = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        write(&outside.path().join("huge.bin"), 200_000);
        write(&tmp.path().join("real.bin"), 1_000);
        std::os::unix::fs::symlink(outside.path(), tmp.path().join("link-dir")).unwrap();
        std::os::unix::fs::symlink(
            outside.path().join("huge.bin"),
            tmp.path().join("link-file"),
        )
        .unwrap();
        let res = scan(tmp.path(), &Progress::default()).unwrap();
        assert_eq!(res.tree.root().items, 1);
        assert!(res.tree.root().size < 100_000);
    }

    #[cfg(unix)]
    #[test]
    fn hard_links_are_counted_once() {
        let tmp = tempfile::tempdir().unwrap();
        write(&tmp.path().join("orig.bin"), 400_000);
        fs::hard_link(tmp.path().join("orig.bin"), tmp.path().join("copy.bin")).unwrap();
        let res = scan(tmp.path(), &Progress::default()).unwrap();
        assert_eq!(res.tree.root().items, 2);
        assert!(res.tree.root().size < 800_000, "{}", res.tree.root().size);
    }

    #[cfg(unix)]
    #[test]
    fn unreadable_dirs_are_recorded_not_fatal() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let locked = tmp.path().join("locked");
        write(&locked.join("secret.bin"), 10);
        write(&tmp.path().join("ok.bin"), 10);
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        let res = scan(tmp.path(), &Progress::default());
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        let res = res.unwrap();
        // root ignores permissions, so only assert when we really were denied.
        if res.error_count > 0 {
            assert_eq!(res.errors.len() as u64, res.error_count);
            assert!(res.errors[0].path.ends_with("locked"));
        }
        assert!(res.tree.root().items >= 1);
    }

    /// `cargo test --release -- --ignored scan_perf --nocapture`
    #[test]
    #[ignore]
    fn scan_perf_300k_files() {
        let tmp = tempfile::tempdir().unwrap();
        for d in 0..600 {
            let dir = tmp.path().join(format!("d{}/e{}", d % 30, d));
            fs::create_dir_all(&dir).unwrap();
            for f in 0..500 {
                fs::File::create(dir.join(format!("f{f}.txt"))).unwrap();
            }
        }
        let start = std::time::Instant::now();
        let res = scan(tmp.path(), &Progress::default()).unwrap();
        let took = start.elapsed();
        println!("scanned {} files in {took:?}", res.tree.root().items);
        assert_eq!(res.tree.root().items, 300_000);
    }
}
