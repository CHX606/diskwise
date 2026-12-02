// Single entry point to the backend. Inside Tauri it calls Rust; in a plain
// browser it serves the sample data from demo.ts so the UI can be previewed.

import type {
  CleanAnalysis,
  DupGroup,
  DupProgress,
  JournalEntry,
  NodeInfo,
  ScanDone,
  ScanProgress,
  Target,
  TrashReport,
  View,
} from "./types";
import { DEMO_HOME, demoClean, demoDuplicates, demoJournal, demoTree } from "./demo";

export const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<T>(cmd, args);
}

async function listen<T>(event: string, cb: (payload: T) => void): Promise<() => void> {
  const { listen } = await import("@tauri-apps/api/event");
  return listen<T>(event, (e) => cb(e.payload));
}

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

export interface Api {
  demo: boolean;
  home(): Promise<string | null>;
  targets(): Promise<Target[]>;
  pickFolder(): Promise<string | null>;
  scan(path: string, onProgress: (p: ScanProgress) => void): Promise<ScanDone>;
  cancelScan(): Promise<void>;
  view(id: number, depth?: number): Promise<View>;
  nodeInfo(id: number): Promise<NodeInfo>;
  reveal(path: string): Promise<void>;
  analyzeClean(): Promise<CleanAnalysis>;
  trash(paths: string[], source: string, dryRun: boolean): Promise<TrashReport>;
  duplicates(minSize: number, onProgress: (p: DupProgress) => void): Promise<DupGroup[]>;
  cancelDuplicates(): Promise<void>;
  journal(): Promise<JournalEntry[]>;
  openJournal(): Promise<void>;
  saveImage(data: Uint8Array, name: string): Promise<string | null>;
}

const tauriApi: Api = {
  demo: false,
  home: () => invoke("home_dir"),
  targets: () => invoke("scan_targets"),
  async pickFolder() {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const res = await open({ directory: true, multiple: false, title: "Choose a folder to scan" });
    return typeof res === "string" ? res : null;
  },
  async scan(path, onProgress) {
    const unlisten: (() => void)[] = [];
    try {
      return await new Promise<ScanDone>((resolve, reject) => {
        (async () => {
          unlisten.push(await listen<ScanProgress>("scan-progress", onProgress));
          unlisten.push(await listen<ScanDone>("scan-done", resolve));
          unlisten.push(await listen<string>("scan-error", (m) => reject(new Error(m))));
          await invoke("start_scan", { path });
        })().catch(reject);
      });
    } finally {
      unlisten.forEach((u) => u());
    }
  },
  cancelScan: () => invoke("cancel_scan"),
  view: (id, depth) => invoke("get_view", { id, depth }),
  nodeInfo: (id) => invoke("node_info", { id }),
  async reveal(path) {
    const { revealItemInDir } = await import("@tauri-apps/plugin-opener");
    await revealItemInDir(path);
  },
  analyzeClean: () => invoke("analyze_clean"),
  trash: (paths, source, dryRun) => invoke("trash_paths", { paths, source, dryRun }),
  async duplicates(minSize, onProgress) {
    const un = await listen<DupProgress>("dup-progress", onProgress);
    try {
      return await invoke<DupGroup[]>("find_duplicates", { minSize });
    } finally {
      un();
    }
  },
  cancelDuplicates: () => invoke("cancel_duplicates"),
  journal: () => invoke("read_journal"),
  openJournal: () => invoke("open_journal_folder"),
  async saveImage(data, name) {
    const { save } = await import("@tauri-apps/plugin-dialog");
    const path = await save({
      defaultPath: name,
      filters: [{ name: "PNG image", extensions: ["png"] }],
    });
    if (!path) return null;
    await invoke("save_png", { path, data: Array.from(data) });
    return path;
  },
};

let demoCancelled = false;
const demoApi: Api = {
  demo: true,
  home: async () => DEMO_HOME,
  targets: async () => [
    { label: "Home", path: DEMO_HOME },
    { label: "Whole disk", path: "/" },
  ],
  pickFolder: async () => DEMO_HOME,
  async scan(_path, onProgress) {
    demoCancelled = false;
    const t = demoTree();
    const total = t.nodes[0];
    const steps = 24;
    for (let i = 1; i <= steps; i++) {
      if (demoCancelled) break;
      const f = i / steps;
      onProgress({
        files: Math.round(total.items * 310 * f),
        dirs: Math.round(41_000 * f),
        bytes: Math.round(total.size * f),
        errors: i > 18 ? 3 : 0,
      });
      await sleep(70);
    }
    return {
      rootPath: DEMO_HOME,
      totalSize: total.size,
      items: total.items * 310,
      errorCount: 3,
      errors: [
        { path: `${DEMO_HOME}/Library/Mail`, message: "Permission denied (os error 13)" },
        { path: `${DEMO_HOME}/Library/Safari`, message: "Permission denied (os error 13)" },
        { path: `${DEMO_HOME}/Library/Messages`, message: "Permission denied (os error 13)" },
      ],
      cancelled: demoCancelled,
      elapsedMs: 8_400,
    };
  },
  async cancelScan() {
    demoCancelled = true;
  },
  view: async (id, depth) => demoTree().view(id, depth),
  nodeInfo: async (id) => demoTree().info(id),
  reveal: async () => {},
  analyzeClean: async () => {
    await sleep(500);
    return demoClean();
  },
  async trash(paths, source, dryRun) {
    await sleep(400);
    const sizes = new Map<string, number>();
    for (const g of demoClean().groups) for (const i of g.items) sizes.set(i.path, i.size);
    for (const g of demoDuplicates()) for (const f of g.files) sizes.set(f.path, g.size);
    const t = demoTree();
    for (const n of t.nodes) sizes.set(t.path(n.id), n.size);
    const outcomes = paths.map((path) => ({
      path,
      size: sizes.get(path) ?? 0,
      ok: true,
      error: null,
    }));
    const time = Math.floor(Date.now() / 1000);
    for (const o of outcomes)
      demoJournal.unshift({
        time,
        action: dryRun ? "dry-run" : "trash",
        path: o.path,
        size: o.size,
        ok: true,
        error: null,
        source,
      });
    return {
      dryRun,
      freed: dryRun ? 0 : outcomes.reduce((s, o) => s + o.size, 0),
      moved: outcomes.length,
      failed: 0,
      outcomes,
    };
  },
  async duplicates(_min, onProgress) {
    for (const phase of ["grouping", "partial", "full"] as const) {
      for (let i = 0; i <= 10; i++) {
        onProgress({ phase, done: i * 40, total: 400 });
        await sleep(35);
      }
    }
    return demoDuplicates();
  },
  cancelDuplicates: async () => {},
  journal: async () => demoJournal,
  openJournal: async () => {},
  async saveImage(data, name) {
    const blob = new Blob([data as BlobPart], { type: "image/png" });
    const a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = name;
    a.click();
    URL.revokeObjectURL(a.href);
    return name;
  },
};

export const api: Api = isTauri ? tauriApi : demoApi;
