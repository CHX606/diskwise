//! Thin Tauri command layer. All logic lives in the other modules.

use crate::cleaner::{self, Analysis, Report, SystemTrash};
use crate::duplicates::{self, DupGroup};
use crate::journal::{Entry, Journal};
use crate::rules::{self, Env, Rule};
use crate::safety::Guard;
use crate::scan::{self, Progress, ScanErrorEntry};
use crate::tree::{Kind, NodeId, Tree};
use crate::view::{self, View, ViewOptions};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

pub struct AppState {
    pub tree: Arc<RwLock<Option<Arc<Tree>>>>,
    pub scan: Mutex<Option<Arc<Progress>>>,
    pub guard: Arc<Guard>,
    pub rules: Arc<Vec<Rule>>,
    pub journal: Arc<RwLock<Option<Journal>>>,
    pub dup_cancel: Arc<AtomicBool>,
}

impl Default for AppState {
    fn default() -> Self {
        AppState {
            tree: Default::default(),
            scan: Default::default(),
            guard: Arc::new(Guard::for_current_user()),
            rules: Arc::new(rules::builtin()),
            journal: Default::default(),
            dup_cancel: Default::default(),
        }
    }
}

impl AppState {
    pub fn tree(&self) -> Result<Arc<Tree>, String> {
        current_tree(&self.tree).ok_or_else(|| "No scan yet".to_string())
    }
}

fn current_tree(slot: &RwLock<Option<Arc<Tree>>>) -> Option<Arc<Tree>> {
    slot.read().ok().and_then(|t| t.clone())
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanDone {
    pub root_path: String,
    pub total_size: u64,
    pub items: u64,
    pub error_count: u64,
    pub errors: Vec<ScanErrorEntry>,
    pub cancelled: bool,
    pub elapsed_ms: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    pub label: String,
    pub path: String,
}

#[tauri::command]
pub fn home_dir() -> Option<String> {
    dirs::home_dir().map(|p| p.display().to_string())
}

#[tauri::command]
pub fn scan_targets() -> Vec<Target> {
    let mut v = vec![];
    if let Some(home) = dirs::home_dir() {
        v.push(Target {
            label: "Home".into(),
            path: home.display().to_string(),
        });
    }
    if cfg!(windows) {
        for letter in b'C'..=b'Z' {
            let p = format!("{}:\\", letter as char);
            if Path::new(&p).exists() {
                v.push(Target {
                    label: format!("Drive {}:", letter as char),
                    path: p,
                });
            }
        }
    } else {
        v.push(Target {
            label: "Whole disk".into(),
            path: "/".into(),
        });
    }
    v
}

#[tauri::command]
pub fn start_scan(app: AppHandle, state: State<'_, AppState>, path: String) -> Result<(), String> {
    let root = PathBuf::from(&path);
    if !root.is_dir() {
        return Err(format!("{path} is not a folder"));
    }
    let progress = Arc::new(Progress::default());
    {
        let mut slot = state.scan.lock().map_err(|e| e.to_string())?;
        if let Some(old) = slot.take() {
            old.cancel();
        }
        *slot = Some(progress.clone());
    }

    let done = Arc::new(AtomicBool::new(false));
    {
        let app = app.clone();
        let progress = progress.clone();
        let done = done.clone();
        std::thread::spawn(move || {
            while !done.load(Ordering::Relaxed) {
                let _ = app.emit("scan-progress", progress.snapshot());
                std::thread::sleep(Duration::from_millis(100));
            }
        });
    }
    std::thread::spawn(move || {
        let started = Instant::now();
        let result = scan::scan(&root, &progress);
        done.store(true, Ordering::Relaxed);
        let state = app.state::<AppState>();
        // A newer scan replaced this one: drop the result silently.
        let current = state
            .scan
            .lock()
            .ok()
            .and_then(|s| s.clone())
            .is_some_and(|p| Arc::ptr_eq(&p, &progress));
        if !current {
            return;
        }
        match result {
            Ok(res) => {
                let summary = ScanDone {
                    root_path: res.tree.root_path.display().to_string(),
                    total_size: res.tree.root().size,
                    items: res.tree.root().items,
                    error_count: res.error_count,
                    errors: res.errors,
                    cancelled: res.cancelled,
                    elapsed_ms: started.elapsed().as_millis() as u64,
                };
                if !res.cancelled {
                    if let Ok(mut t) = state.tree.write() {
                        *t = Some(Arc::new(res.tree));
                    }
                }
                let _ = app.emit("scan-done", summary);
            }
            Err(e) => {
                let _ = app.emit("scan-error", e.to_string());
            }
        }
    });
    Ok(())
}

#[tauri::command]
pub fn cancel_scan(state: State<'_, AppState>) {
    if let Ok(slot) = state.scan.lock() {
        if let Some(p) = slot.as_ref() {
            p.cancel();
        }
    }
}

#[tauri::command]
pub fn get_view(state: State<'_, AppState>, id: NodeId, depth: Option<u8>) -> Result<View, String> {
    let tree = state.tree()?;
    let mut opts = ViewOptions::default();
    if let Some(d) = depth {
        opts.depth = d.clamp(1, 6);
    }
    view::build_view(&tree, id, opts).ok_or_else(|| "Unknown item".to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeInfo {
    pub id: NodeId,
    pub path: String,
    pub name: String,
    pub size: u64,
    pub items: u64,
    pub mtime: i64,
    pub used: i64,
    pub kind: Kind,
    pub share: f64,
}

#[tauri::command]
pub fn node_info(state: State<'_, AppState>, id: NodeId) -> Result<NodeInfo, String> {
    let tree = state.tree()?;
    let n = tree.get(id).ok_or("Unknown item")?;
    Ok(NodeInfo {
        id,
        path: tree.path_of(id).display().to_string(),
        name: n.name.to_string(),
        size: n.size,
        items: n.items,
        mtime: n.mtime,
        used: n.used,
        kind: n.kind,
        share: if tree.root().size == 0 {
            0.0
        } else {
            n.size as f64 / tree.root().size as f64
        },
    })
}

// ── cleaning ─────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn analyze_clean(state: State<'_, AppState>) -> Result<Analysis, String> {
    let tree = current_tree(&state.tree);
    let guard = state.guard.clone();
    let rules = state.rules.clone();
    tauri::async_runtime::spawn_blocking(move || {
        cleaner::analyze(
            &rules,
            &guard,
            &Env::current(),
            tree.as_deref(),
            rules::current_os(),
        )
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn trash_paths(
    state: State<'_, AppState>,
    paths: Vec<String>,
    source: String,
    dry_run: bool,
) -> Result<Report, String> {
    let guard = state.guard.clone();
    let journal = state.journal.read().ok().and_then(|j| j.clone());
    let tree_slot = state.tree.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let report = cleaner::remove(
            &guard,
            &SystemTrash,
            journal.as_ref(),
            &paths,
            &source,
            dry_run,
        );
        if !report.dry_run {
            forget_removed(&tree_slot, &report);
        }
        report
    })
    .await
    .map_err(|e| e.to_string())
}

/// Keep the treemap honest after items went to the Trash.
fn forget_removed(slot: &RwLock<Option<Arc<Tree>>>, report: &Report) {
    let Ok(mut guard) = slot.write() else { return };
    let Some(tree) = guard.as_mut() else { return };
    let tree = Arc::make_mut(tree);
    for o in report.outcomes.iter().filter(|o| o.ok) {
        if let Some(id) = tree.find(Path::new(&o.path)) {
            tree.mark_removed(id);
        }
    }
}

#[tauri::command]
pub fn read_journal(state: State<'_, AppState>) -> Vec<Entry> {
    state
        .journal
        .read()
        .ok()
        .and_then(|j| j.as_ref().map(|j| j.read(500)))
        .unwrap_or_default()
}

#[tauri::command]
pub fn open_journal_folder(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let path = {
        let j = state.journal.read().map_err(|e| e.to_string())?;
        j.as_ref()
            .map(|j| j.path().to_path_buf())
            .ok_or("No journal yet")?
    };
    if path.exists() {
        app.opener()
            .reveal_item_in_dir(&path)
            .map_err(|e| e.to_string())
    } else {
        Err("Nothing has been cleaned yet".into())
    }
}

#[tauri::command]
pub fn save_png(path: String, data: Vec<u8>) -> Result<(), String> {
    const SIG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let p = PathBuf::from(&path);
    let is_png = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png"));
    if !p.is_absolute() || !is_png || !data.starts_with(SIG) {
        return Err("Only PNG images can be saved".into());
    }
    std::fs::write(&p, data).map_err(|e| e.to_string())
}

// ── duplicates ───────────────────────────────────────────────────────────

#[tauri::command]
pub async fn find_duplicates(
    app: AppHandle,
    state: State<'_, AppState>,
    min_size: u64,
) -> Result<Vec<DupGroup>, String> {
    let tree = state.tree()?;
    let cancel = state.dup_cancel.clone();
    cancel.store(false, Ordering::Relaxed);
    tauri::async_runtime::spawn_blocking(move || {
        duplicates::find(&tree, min_size.max(1), &cancel, |p| {
            let _ = app.emit("dup-progress", p);
        })
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn cancel_duplicates(state: State<'_, AppState>) {
    state.dup_cancel.store(true, Ordering::Relaxed);
}
