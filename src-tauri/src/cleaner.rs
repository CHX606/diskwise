//! Turns rules into concrete candidates, and moves chosen items to the Trash.
//!
//! Removal always goes through `safety::Guard::check` and a [`Remover`]. The
//! only real remover moves items to the OS Trash; nothing is ever deleted
//! permanently.

use crate::journal::{self, Journal};
use crate::rules::{self, Env, Mode, Risk, Rule};
use crate::safety::{Guard, within};
use crate::tree::{NodeId, Tree};
use rayon::prelude::*;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const DAY: i64 = 86_400;

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub path: String,
    pub size: u64,
    pub mtime: i64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub rule_id: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub risk: Risk,
    pub info_only: bool,
    /// The rule needs a scan of the home folder and none is available.
    pub needs_scan: bool,
    pub size: u64,
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Analysis {
    pub groups: Vec<Group>,
    pub scanned_tree: bool,
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn mtime_of(p: &Path) -> i64 {
    fs::symlink_metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Bytes on disk below `p`, without following symlinks.
pub fn du(p: &Path) -> u64 {
    let Ok(m) = fs::symlink_metadata(p) else {
        return 0;
    };
    let own = crate::scan::disk_size(&m);
    if !m.is_dir() {
        return own;
    }
    let Ok(rd) = fs::read_dir(p) else {
        return own;
    };
    let children: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    own + children.par_iter().map(|c| du(c)).sum::<u64>()
}

/// Build all groups for this OS.
pub fn analyze(
    rules: &[Rule],
    guard: &Guard,
    env: &Env,
    tree: Option<&Tree>,
    os: &str,
) -> Analysis {
    let rules: Vec<&Rule> = rules.iter().filter(|r| r.applies_to(os)).collect();
    // Roots of every path-based rule, to keep `contents` rules from swallowing
    // folders that another, more specific rule shows separately.
    let roots: Vec<(String, Vec<PathBuf>)> = rules
        .iter()
        .map(|r| (r.id.clone(), rules::expand_all(r, env)))
        .collect();
    let scanned_home = tree.is_some_and(|t| within(guard.home(), &t.root_path));

    let groups: Vec<Group> = rules
        .par_iter()
        .zip(roots.par_iter())
        .map(|(rule, (_, my_roots))| {
            let others: Vec<PathBuf> = roots
                .iter()
                .filter(|(id, _)| id != &rule.id)
                .flat_map(|(_, r)| r.iter().cloned())
                .collect();
            let (items, needs_scan) = match rule.mode {
                Mode::Contents => (contents(my_roots, &others), false),
                Mode::Itself => (itself(my_roots), false),
                Mode::OlderThan => (older_than(my_roots, rule.days.unwrap_or(90)), false),
                Mode::StaleDirs => match tree {
                    Some(t) => (
                        stale_dirs(
                            t,
                            rule.name_match.as_deref().unwrap_or(""),
                            rule.days.unwrap_or(30),
                        ),
                        false,
                    ),
                    None => (vec![], true),
                },
                Mode::LargeUnused => match tree {
                    Some(t) => (
                        large_unused(
                            t,
                            rule.min_size_mb.unwrap_or(500) * 1_000_000,
                            rule.days.unwrap_or(90),
                        ),
                        false,
                    ),
                    None => (vec![], true),
                },
            };
            // Only offer what the guard would allow us to remove.
            let mut items: Vec<Item> = if rule.info_only {
                items
            } else {
                items
                    .into_iter()
                    .filter(|i| guard.check(Path::new(&i.path)).is_ok())
                    .collect()
            };
            items.retain(|i| i.size > 0);
            items.sort_by_key(|i| std::cmp::Reverse(i.size));
            Group {
                rule_id: rule.id.clone(),
                name: rule.name.clone(),
                category: rule.category.clone(),
                description: rule.description.clone(),
                risk: rule.risk,
                info_only: rule.info_only,
                needs_scan,
                size: items.iter().map(|i| i.size).sum(),
                items,
            }
        })
        .collect();

    Analysis {
        groups: groups
            .into_iter()
            .filter(|g| g.size > 0 || g.needs_scan)
            .collect(),
        scanned_tree: scanned_home,
    }
}

fn item(p: &Path) -> Item {
    Item {
        path: p.display().to_string(),
        size: du(p),
        mtime: mtime_of(p),
    }
}

fn contents(roots: &[PathBuf], others: &[PathBuf]) -> Vec<Item> {
    let mut paths = vec![];
    for r in roots {
        let Ok(rd) = fs::read_dir(r) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            // Skip children that are, or contain, another rule's folder.
            if others.iter().any(|o| within(o, &p)) {
                continue;
            }
            paths.push(p);
        }
    }
    paths.par_iter().map(|p| item(p)).collect()
}

fn itself(roots: &[PathBuf]) -> Vec<Item> {
    roots.par_iter().map(|p| item(p)).collect()
}

fn older_than(roots: &[PathBuf], days: u32) -> Vec<Item> {
    let cutoff = now() - days as i64 * DAY;
    let mut paths = vec![];
    for r in roots {
        let Ok(rd) = fs::read_dir(r) else { continue };
        for e in rd.flatten() {
            let name = e.file_name();
            // Hidden files like .DS_Store and desktop.ini are not "downloads".
            if name.to_string_lossy().starts_with('.') || name == "desktop.ini" {
                continue;
            }
            let p = e.path();
            if mtime_of(&p) < cutoff {
                paths.push(p);
            }
        }
    }
    paths.par_iter().map(|p| item(p)).collect()
}

fn stale_dirs(tree: &Tree, name: &str, days: u32) -> Vec<Item> {
    let cutoff = now() - days as i64 * DAY;
    let mut out = vec![];
    for (i, n) in tree.nodes.iter().enumerate() {
        if !n.is_dir() || &*n.name != name || n.size == 0 {
            continue;
        }
        let id = i as NodeId;
        // Skip nested matches (node_modules inside node_modules).
        let chain = tree.ancestry(id);
        if chain[..chain.len() - 1]
            .iter()
            .any(|a| &*tree.nodes[*a as usize].name == name)
        {
            continue;
        }
        // Project activity: newest change among the siblings of the folder.
        let Some(parent) = chain.len().checked_sub(2).map(|k| chain[k]) else {
            continue;
        };
        let activity = tree
            .children(parent)
            .filter(|c| *c != id)
            .map(|c| tree.nodes[c as usize].mtime)
            .max()
            .unwrap_or(0);
        if activity > 0 && activity < cutoff {
            out.push(Item {
                path: tree.path_of(id).display().to_string(),
                size: n.size,
                mtime: activity,
            });
        }
    }
    out
}

fn large_unused(tree: &Tree, min_size: u64, days: u32) -> Vec<Item> {
    let cutoff = now() - days as i64 * DAY;
    tree.nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| !n.is_dir() && n.size >= min_size && n.used > 0 && n.used < cutoff)
        .map(|(i, n)| Item {
            path: tree.path_of(i as NodeId).display().to_string(),
            size: n.size,
            mtime: n.used,
        })
        .collect()
}

// ── removal ──────────────────────────────────────────────────────────────

pub trait Remover: Sync {
    fn remove_all(&self, paths: &[PathBuf]) -> Result<(), String>;
}

/// The only real remover: the OS Trash / Recycle Bin.
pub struct SystemTrash;

impl Remover for SystemTrash {
    fn remove_all(&self, paths: &[PathBuf]) -> Result<(), String> {
        trash::delete_all(paths).map_err(|e| e.to_string())
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub path: String,
    pub size: u64,
    pub ok: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub dry_run: bool,
    pub freed: u64,
    pub moved: u64,
    pub failed: u64,
    pub outcomes: Vec<Outcome>,
}

/// Validate every path, then move the allowed ones to the Trash (or only
/// pretend to, with `dry_run`). Every result is written to the journal.
pub fn remove(
    guard: &Guard,
    remover: &dyn Remover,
    journal: Option<&Journal>,
    paths: &[String],
    source: &str,
    dry_run: bool,
) -> Report {
    let mut requested: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
    requested.sort();
    requested.dedup();

    let mut outcomes = vec![];
    let mut checked: Vec<(PathBuf, String)> = vec![];
    for p in &requested {
        match guard.check(p) {
            Ok(resolved) => checked.push((resolved, p.display().to_string())),
            Err(denied) => outcomes.push(Outcome {
                path: p.display().to_string(),
                size: 0,
                ok: false,
                error: Some(format!("Not removed: {denied}")),
            }),
        }
    }
    // Among allowed items, drop those inside another allowed item: trashing
    // the parent already takes them along.
    let allowed: Vec<(PathBuf, String, u64)> = checked
        .iter()
        .filter(|(p, _)| !checked.iter().any(|(o, _)| o != p && within(p, o)))
        .map(|(p, shown)| (p.clone(), shown.clone(), du(p)))
        .collect();

    if dry_run {
        for (_, shown, size) in &allowed {
            outcomes.push(Outcome {
                path: shown.clone(),
                size: *size,
                ok: true,
                error: None,
            });
        }
    } else {
        // Batches are much faster on macOS (one Finder call), but if a batch
        // fails we retry item by item to report exactly what went wrong.
        for chunk in allowed.chunks(64) {
            let batch: Vec<PathBuf> = chunk.iter().map(|(p, _, _)| p.clone()).collect();
            if remover.remove_all(&batch).is_ok() {
                for (_, shown, size) in chunk {
                    outcomes.push(Outcome {
                        path: shown.clone(),
                        size: *size,
                        ok: true,
                        error: None,
                    });
                }
                continue;
            }
            for (resolved, shown, size) in chunk {
                // Part of a failed batch may already be in the Trash.
                if fs::symlink_metadata(resolved).is_err() {
                    outcomes.push(Outcome {
                        path: shown.clone(),
                        size: *size,
                        ok: true,
                        error: None,
                    });
                    continue;
                }
                let res = remover.remove_all(std::slice::from_ref(resolved));
                outcomes.push(Outcome {
                    path: shown.clone(),
                    size: if res.is_ok() { *size } else { 0 },
                    ok: res.is_ok(),
                    error: res.err(),
                });
            }
        }
    }

    if let Some(j) = journal {
        let t = now();
        let entries: Vec<journal::Entry> = outcomes
            .iter()
            .map(|o| journal::Entry {
                time: t,
                action: if dry_run { "dry-run" } else { "trash" }.into(),
                path: o.path.clone(),
                size: o.size,
                ok: o.ok,
                error: o.error.clone(),
                source: source.into(),
            })
            .collect();
        let _ = j.append(&entries);
    }

    let ok: Vec<&Outcome> = outcomes.iter().filter(|o| o.ok).collect();
    Report {
        dry_run,
        freed: if dry_run {
            0
        } else {
            ok.iter().map(|o| o.size).sum()
        },
        moved: ok.len() as u64,
        failed: (outcomes.len() - ok.len()) as u64,
        outcomes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::{Progress, scan};
    use std::sync::Mutex;

    /// Records what it was asked to remove and moves it into a sandbox
    /// "trash" folder — never the real Trash.
    struct FakeTrash {
        bin: PathBuf,
        calls: Mutex<Vec<PathBuf>>,
        fail_on: Option<String>,
    }

    impl Remover for FakeTrash {
        fn remove_all(&self, paths: &[PathBuf]) -> Result<(), String> {
            for p in paths {
                if self
                    .fail_on
                    .as_ref()
                    .is_some_and(|f| p.to_string_lossy().contains(f.as_str()))
                {
                    return Err("locked".into());
                }
            }
            for p in paths {
                self.calls.lock().unwrap().push(p.clone());
                let dest = self.bin.join(p.file_name().unwrap());
                fs::rename(p, dest).map_err(|e| e.to_string())?;
            }
            Ok(())
        }
    }

    struct Fx {
        _tmp: tempfile::TempDir,
        home: PathBuf,
        sys: PathBuf,
        guard: Guard,
        trash: FakeTrash,
        journal: Journal,
    }

    fn write(p: &Path, n: usize) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, vec![1u8; n]).unwrap();
    }

    fn set_old(p: &Path, days: u64) {
        let t = SystemTime::now() - std::time::Duration::from_secs(days * 86_400);
        let f = fs::File::options().write(true).open(p).unwrap();
        f.set_times(fs::FileTimes::new().set_modified(t).set_accessed(t))
            .unwrap();
    }

    fn fx() -> Fx {
        let tmp = tempfile::tempdir().unwrap();
        let base = fs::canonicalize(tmp.path()).unwrap();
        let home = base.join("home");
        let sys = base.join("system");
        write(&sys.join("bin/sh"), 10);
        write(&home.join(".ssh/id_rsa"), 10);
        write(&home.join("cache/app-a/blob"), 50_000);
        write(&home.join("cache/app-b/blob"), 20_000);
        write(&home.join("cache/pip/wheel"), 10_000);
        write(&home.join("Downloads/new.zip"), 1_000);
        write(&home.join("Downloads/old.iso"), 9_000);
        set_old(&home.join("Downloads/old.iso"), 200);
        write(&home.join("Projects/old/node_modules/lib/index.js"), 30_000);
        write(&home.join("Projects/old/package.json"), 10);
        set_old(&home.join("Projects/old/package.json"), 100);
        write(&home.join("Projects/new/node_modules/lib/index.js"), 30_000);
        write(&home.join("Projects/new/package.json"), 10);
        write(&home.join("Videos/huge.mkv"), 2_000_000);
        set_old(&home.join("Videos/huge.mkv"), 400);
        let bin = base.join("fake-trash");
        fs::create_dir_all(&bin).unwrap();
        Fx {
            guard: Guard::new(&home, vec![sys.clone()], false),
            trash: FakeTrash {
                bin,
                calls: Mutex::new(vec![]),
                fail_on: None,
            },
            journal: Journal::new(&base.join("journal")),
            home,
            sys,
            _tmp: tmp,
        }
    }

    fn env(home: &Path) -> Env {
        Env {
            home: home.to_path_buf(),
            cache: Some(home.join("cache")),
            downloads: Some(home.join("Downloads")),
            ..Default::default()
        }
    }

    const TEST_RULES: &str = r#"
        [[rule]]
        id = "system.caches"
        name = "Caches"
        category = "System"
        description = "d"
        risk = "safe"
        mode = "contents"
        paths = ["{cache}"]

        [[rule]]
        id = "dev.pip"
        name = "pip"
        category = "Developer"
        description = "d"
        risk = "safe"
        mode = "contents"
        paths = ["{cache}/pip"]

        [[rule]]
        id = "dev.nm"
        name = "nm"
        category = "Developer"
        description = "d"
        risk = "safe"
        mode = "stale-dirs"
        name_match = "node_modules"
        days = 30

        [[rule]]
        id = "files.big"
        name = "big"
        category = "Files"
        description = "d"
        risk = "review"
        mode = "large-unused"
        min_size_mb = 1
        days = 90

        [[rule]]
        id = "files.dl"
        name = "dl"
        category = "Files"
        description = "d"
        risk = "review"
        mode = "older-than"
        days = 90
        paths = ["{downloads}"]

        [[rule]]
        id = "system.mac-only"
        name = "mac"
        category = "System"
        description = "d"
        risk = "safe"
        os = ["macos"]
        mode = "contents"
        paths = ["~/Downloads"]
    "#;

    fn group<'a>(a: &'a Analysis, id: &str) -> &'a Group {
        a.groups
            .iter()
            .find(|g| g.rule_id == id)
            .unwrap_or_else(|| panic!("group {id} missing"))
    }

    #[test]
    fn analysis_finds_candidates_without_overlap() {
        let f = fx();
        let rules = rules::parse(TEST_RULES).unwrap();
        let tree = scan(&f.home, &Progress::default()).unwrap().tree;
        let a = analyze(&rules, &f.guard, &env(&f.home), Some(&tree), "linux");
        assert!(a.scanned_tree);

        let caches = group(&a, "system.caches");
        let names: Vec<String> = caches
            .items
            .iter()
            .map(|i| {
                Path::new(&i.path)
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert!(names.contains(&"app-a".to_string()));
        assert!(!names.contains(&"pip".to_string()), "pip is its own rule");
        assert_eq!(group(&a, "dev.pip").items.len(), 1);

        let nm = group(&a, "dev.nm");
        assert_eq!(nm.items.len(), 1);
        assert!(Path::new(&nm.items[0].path).ends_with("Projects/old/node_modules"));

        let big = group(&a, "files.big");
        assert_eq!(big.items.len(), 1);
        assert!(big.items[0].path.ends_with("huge.mkv"));

        let dl = group(&a, "files.dl");
        assert_eq!(dl.items.len(), 1);
        assert!(dl.items[0].path.ends_with("old.iso"));

        assert!(a.groups.iter().all(|g| g.rule_id != "system.mac-only"));
    }

    #[test]
    fn tree_rules_ask_for_a_scan_when_there_is_none() {
        let f = fx();
        let rules = rules::parse(TEST_RULES).unwrap();
        let a = analyze(&rules, &f.guard, &env(&f.home), None, "linux");
        assert!(group(&a, "dev.nm").needs_scan);
        assert!(!a.scanned_tree);
    }

    #[test]
    fn removal_moves_allowed_items_and_journals_them() {
        let f = fx();
        let target = f.home.join("cache/app-a");
        let r = remove(
            &f.guard,
            &f.trash,
            Some(&f.journal),
            &[target.display().to_string()],
            "clean",
            false,
        );
        assert_eq!((r.moved, r.failed), (1, 0));
        assert!(r.freed >= 50_000);
        assert!(!target.exists());
        assert!(
            f.trash.bin.join("app-a/blob").exists(),
            "moved, not deleted"
        );
        let log = f.journal.read(10);
        assert_eq!(log.len(), 1);
        assert_eq!(log[0].action, "trash");
        assert!(log[0].ok);
    }

    #[test]
    fn protected_paths_never_reach_the_remover() {
        let f = fx();
        let attempts: Vec<String> = [
            f.home.clone(),
            f.home.join(".ssh"),
            f.home.join(".ssh/id_rsa"),
            PathBuf::from(format!(
                "{}{s}Downloads{s}..{s}.ssh",
                f.home.display(),
                s = std::path::MAIN_SEPARATOR
            )),
            f.sys.clone(),
            f.sys.join("bin/sh"),
            PathBuf::from("/"),
            PathBuf::from("relative/path"),
            f.home.join("does-not-exist"),
        ]
        .iter()
        .map(|p| p.display().to_string())
        .collect();
        let r = remove(
            &f.guard,
            &f.trash,
            Some(&f.journal),
            &attempts,
            "explorer",
            false,
        );
        assert_eq!(r.moved, 0);
        assert_eq!(r.failed as usize, attempts.len());
        assert!(f.trash.calls.lock().unwrap().is_empty());
        assert!(f.home.join(".ssh/id_rsa").exists());
        assert!(f.sys.join("bin/sh").exists());
        assert!(
            r.outcomes
                .iter()
                .all(|o| o.error.as_deref().unwrap().starts_with("Not removed"))
        );
        assert_eq!(
            f.journal.read(100).len(),
            attempts.len(),
            "denials are journaled too"
        );
    }

    #[test]
    fn dry_run_changes_nothing() {
        let f = fx();
        let target = f.home.join("Downloads/old.iso");
        let r = remove(
            &f.guard,
            &f.trash,
            Some(&f.journal),
            &[target.display().to_string()],
            "clean",
            true,
        );
        assert!(r.dry_run);
        assert_eq!(r.moved, 1);
        assert_eq!(r.freed, 0);
        assert!(target.exists());
        assert!(f.trash.calls.lock().unwrap().is_empty());
        assert_eq!(f.journal.read(1)[0].action, "dry-run");
    }

    #[test]
    fn nested_requests_are_collapsed_and_failures_reported() {
        let mut f = fx();
        f.trash.fail_on = Some("app-b".into());
        let paths = [
            f.home.join("cache/app-a"),
            f.home.join("cache/app-a/blob"),
            f.home.join("cache/app-b"),
        ]
        .map(|p| p.display().to_string());
        let r = remove(&f.guard, &f.trash, None, &paths, "clean", false);
        assert_eq!(
            r.outcomes.len(),
            2,
            "child of a requested folder is dropped"
        );
        assert_eq!((r.moved, r.failed), (1, 1));
        let failed = r.outcomes.iter().find(|o| !o.ok).unwrap();
        assert!(failed.path.ends_with("app-b"));
        assert_eq!(failed.error.as_deref(), Some("locked"));
        assert!(f.home.join("cache/app-b").exists());
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_candidates_trash_the_link_not_the_target() {
        let f = fx();
        let link = f.home.join("cache/link-to-ssh");
        std::os::unix::fs::symlink(f.home.join(".ssh"), &link).unwrap();
        let r = remove(
            &f.guard,
            &f.trash,
            None,
            &[link.display().to_string()],
            "clean",
            false,
        );
        assert_eq!(r.moved, 1);
        assert!(f.home.join(".ssh/id_rsa").exists(), "target untouched");
        assert!(fs::symlink_metadata(&link).is_err());
    }
}
