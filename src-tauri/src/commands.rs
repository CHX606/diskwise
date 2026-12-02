//! Thin Tauri command layer. All logic lives in the other modules.

use crate::scan::{self, Progress, ScanErrorEntry};
use crate::tree::{Kind, NodeId, Tree};
use crate::view::{self, View, ViewOptions};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Default)]
pub struct AppState {
    pub tree: RwLock<Option<Arc<Tree>>>,
    pub scan: Mutex<Option<Arc<Progress>>>,
}

impl AppState {
    pub fn tree(&self) -> Result<Arc<Tree>, String> {
        self.tree
            .read()
            .map_err(|_| "state poisoned".to_string())?
            .clone()
            .ok_or_else(|| "No scan yet".to_string())
    }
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
            if std::path::Path::new(&p).exists() {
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
    // progress ticker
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
                if !current {
                    return;
                }
                if !res.cancelled {
                    if let Ok(mut t) = state.tree.write() {
                        *t = Some(Arc::new(res.tree));
                    }
                }
                let _ = app.emit("scan-done", summary);
            }
            Err(e) => {
                if current {
                    let _ = app.emit("scan-error", e.to_string());
                }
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
