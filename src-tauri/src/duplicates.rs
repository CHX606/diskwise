//! Duplicate finder: group by length, then by a partial hash of the first
//! and last 16 KB, then by a full BLAKE3 hash. Hard links are not duplicates.

use crate::tree::{NodeId, Tree};
use rayon::prelude::*;
use serde::Serialize;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::UNIX_EPOCH;

const EDGE: u64 = 16 * 1024;

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DupFile {
    pub path: String,
    pub mtime: i64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DupGroup {
    /// Size of one copy, in bytes.
    pub size: u64,
    pub hash: String,
    pub files: Vec<DupFile>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DupProgress {
    pub phase: &'static str,
    pub done: u64,
    pub total: u64,
}

struct Cand {
    path: PathBuf,
    len: u64,
    mtime: i64,
    inode: Option<(u64, u64)>,
}

pub fn find(
    tree: &Tree,
    min_size: u64,
    cancel: &AtomicBool,
    progress: impl Fn(DupProgress) + Sync,
) -> Vec<DupGroup> {
    let ids: Vec<NodeId> = tree
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| !n.is_dir() && n.size >= min_size)
        .map(|(i, _)| i as NodeId)
        .collect();
    let paths: Vec<PathBuf> = ids.iter().map(|&id| tree.path_of(id)).collect();
    find_in(paths, min_size, cancel, progress)
}

pub fn find_in(
    paths: Vec<PathBuf>,
    min_size: u64,
    cancel: &AtomicBool,
    progress: impl Fn(DupProgress) + Sync,
) -> Vec<DupGroup> {
    let total = paths.len() as u64;
    progress(DupProgress {
        phase: "grouping",
        done: 0,
        total,
    });

    // 1. stat everything, group by exact length
    let cands: Vec<Cand> = paths
        .into_par_iter()
        .filter_map(|p| {
            let m = fs::symlink_metadata(&p).ok()?;
            if !m.is_file() || m.len() < min_size {
                return None;
            }
            Some(Cand {
                inode: inode(&m),
                mtime: m
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0),
                len: m.len(),
                path: p,
            })
        })
        .collect();
    let mut by_len: HashMap<u64, Vec<Cand>> = HashMap::new();
    for c in cands {
        by_len.entry(c.len).or_default().push(c);
    }
    let groups: Vec<Vec<Cand>> = by_len
        .into_values()
        .map(dedupe_hard_links)
        .filter(|g| g.len() > 1)
        .collect();
    if cancel.load(Ordering::Relaxed) {
        return vec![];
    }

    // 2. partial hash
    let n_partial: u64 = groups.iter().map(|g| g.len() as u64).sum();
    let done = AtomicU64::new(0);
    let tick = |phase: &'static str, total: u64| {
        let d = done.fetch_add(1, Ordering::Relaxed) + 1;
        if d % 64 == 0 || d == total {
            progress(DupProgress {
                phase,
                done: d,
                total,
            });
        }
    };
    let groups: Vec<Vec<Cand>> = groups
        .into_par_iter()
        .flat_map(|g| {
            if cancel.load(Ordering::Relaxed) {
                return vec![];
            }
            split_by(g, |c| {
                tick("partial", n_partial);
                partial_hash(&c.path, c.len)
            })
        })
        .collect();

    // 3. full hash
    let n_full: u64 = groups.iter().map(|g| g.len() as u64).sum();
    done.store(0, Ordering::Relaxed);
    let mut out: Vec<DupGroup> = groups
        .into_par_iter()
        .flat_map(|g| {
            if cancel.load(Ordering::Relaxed) {
                return vec![];
            }
            let len = g[0].len;
            let mut hashed: HashMap<String, Vec<Cand>> = HashMap::new();
            for c in g {
                tick("full", n_full);
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                if let Some(h) = full_hash(&c.path) {
                    hashed.entry(h).or_default().push(c);
                }
            }
            hashed
                .into_iter()
                .filter(|(_, v)| v.len() > 1)
                .map(|(hash, mut v)| {
                    v.sort_by(|a, b| a.mtime.cmp(&b.mtime).then(a.path.cmp(&b.path)));
                    DupGroup {
                        size: len,
                        hash,
                        files: v
                            .into_iter()
                            .map(|c| DupFile {
                                path: c.path.display().to_string(),
                                mtime: c.mtime,
                            })
                            .collect(),
                    }
                })
                .collect::<Vec<_>>()
        })
        .collect();

    out.sort_by_key(|g| std::cmp::Reverse(g.size * (g.files.len() as u64 - 1)));
    progress(DupProgress {
        phase: "done",
        done: n_full,
        total: n_full,
    });
    if cancel.load(Ordering::Relaxed) {
        return vec![];
    }
    out
}

fn split_by<K: std::hash::Hash + Eq>(
    g: Vec<Cand>,
    key: impl Fn(&Cand) -> Option<K>,
) -> Vec<Vec<Cand>> {
    let mut m: HashMap<K, Vec<Cand>> = HashMap::new();
    for c in g {
        if let Some(k) = key(&c) {
            m.entry(k).or_default().push(c);
        }
    }
    m.into_values().filter(|v| v.len() > 1).collect()
}

#[cfg(unix)]
fn inode(m: &fs::Metadata) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    Some((m.dev(), m.ino()))
}

#[cfg(not(unix))]
fn inode(_m: &fs::Metadata) -> Option<(u64, u64)> {
    None
}

/// Two names for the same inode are one file, not a duplicate.
fn dedupe_hard_links(mut g: Vec<Cand>) -> Vec<Cand> {
    let mut seen = std::collections::HashSet::new();
    g.retain(|c| c.inode.is_none_or(|i| seen.insert(i)));
    g
}

fn partial_hash(p: &Path, len: u64) -> Option<[u8; 32]> {
    let mut f = File::open(p).ok()?;
    let mut h = blake3::Hasher::new();
    let mut buf = vec![0u8; EDGE as usize];
    let n = read_up_to(&mut f, &mut buf)?;
    h.update(&buf[..n]);
    if len > EDGE * 2 {
        f.seek(SeekFrom::Start(len - EDGE)).ok()?;
        let n = read_up_to(&mut f, &mut buf)?;
        h.update(&buf[..n]);
    }
    Some(*h.finalize().as_bytes())
}

fn read_up_to(f: &mut File, buf: &mut [u8]) -> Option<usize> {
    let mut total = 0;
    while total < buf.len() {
        match f.read(&mut buf[total..]) {
            Ok(0) => break,
            Ok(n) => total += n,
            Err(_) => return None,
        }
    }
    Some(total)
}

fn full_hash(p: &Path) -> Option<String> {
    let f = File::open(p).ok()?;
    let mut h = blake3::Hasher::new();
    h.update_reader(f).ok()?;
    Some(h.finalize().to_hex().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::{Progress, scan};

    fn write(p: &Path, data: &[u8]) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, data).unwrap();
    }

    #[test]
    fn finds_true_duplicates_only() {
        let tmp = tempfile::tempdir().unwrap();
        let r = tmp.path();
        let big: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let mut near = big.clone();
        *near.last_mut().unwrap() ^= 1; // same size, same start, different end
        let mut middle = big.clone();
        middle[100_000] ^= 1; // differs only in the middle
        write(&r.join("a/original.bin"), &big);
        write(&r.join("b/copy.bin"), &big);
        write(&r.join("c/copy (1).bin"), &big);
        write(&r.join("near.bin"), &near);
        write(&r.join("middle.bin"), &middle);
        write(&r.join("small1.txt"), b"same");
        write(&r.join("small2.txt"), b"same");

        let tree = scan(r, &Progress::default()).unwrap().tree;
        let cancel = AtomicBool::new(false);
        let groups = find(&tree, 1_000, &cancel, |_| {});
        assert_eq!(groups.len(), 1, "{groups:#?}");
        let g = &groups[0];
        assert_eq!(g.size, 200_000);
        assert_eq!(g.files.len(), 3);
        assert!(
            g.files
                .iter()
                .all(|f| !f.path.contains("near") && !f.path.contains("middle"))
        );

        // min size filters the small pair out; lowering it includes them
        let all = find(&tree, 1, &cancel, |_| {});
        assert_eq!(all.len(), 2);
    }

    #[cfg(unix)]
    #[test]
    fn hard_links_are_not_duplicates() {
        let tmp = tempfile::tempdir().unwrap();
        let data = vec![9u8; 50_000];
        write(&tmp.path().join("one.bin"), &data);
        fs::hard_link(tmp.path().join("one.bin"), tmp.path().join("two.bin")).unwrap();
        let paths = vec![tmp.path().join("one.bin"), tmp.path().join("two.bin")];
        let groups = find_in(paths, 1, &AtomicBool::new(false), |_| {});
        assert!(groups.is_empty());
    }

    #[test]
    fn cancel_returns_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let data = vec![1u8; 10_000];
        write(&tmp.path().join("x1"), &data);
        write(&tmp.path().join("x2"), &data);
        let paths = vec![tmp.path().join("x1"), tmp.path().join("x2")];
        let cancel = AtomicBool::new(true);
        assert!(find_in(paths, 1, &cancel, |_| {}).is_empty());
    }

    #[test]
    fn groups_sorted_by_wasted_space() {
        let tmp = tempfile::tempdir().unwrap();
        let r = tmp.path();
        write(&r.join("s1"), &[1u8; 5_000]);
        write(&r.join("s2"), &[1u8; 5_000]);
        write(&r.join("s3"), &[1u8; 5_000]);
        write(&r.join("b1"), &[2u8; 12_000]);
        write(&r.join("b2"), &[2u8; 12_000]);
        let paths = ["s1", "s2", "s3", "b1", "b2"].map(|n| r.join(n)).to_vec();
        let g = find_in(paths, 1, &AtomicBool::new(false), |_| {});
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].size, 12_000); // 12k wasted vs 10k
    }
}
