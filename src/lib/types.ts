export type Kind =
  "dir" | "video" | "image" | "audio" | "code" | "archive" | "document" | "app" | "other";

export interface ViewNode {
  id: number | null;
  name: string;
  size: number;
  items: number;
  kind: Kind;
  /** Main file kind inside a folder (same as kind for files). */
  dominant: Kind;
  mtime: number;
  merged: number;
  truncated: boolean;
  children: ViewNode[];
}

export interface Crumb {
  id: number;
  name: string;
}

export interface View {
  root: ViewNode;
  path: string;
  crumbs: Crumb[];
  totalSize: number;
}

export interface NodeInfo {
  id: number;
  path: string;
  name: string;
  size: number;
  items: number;
  mtime: number;
  used: number;
  kind: Kind;
  share: number;
}

export interface Target {
  label: string;
  path: string;
}

export interface ScanProgress {
  files: number;
  dirs: number;
  bytes: number;
  errors: number;
}

export interface ScanDone {
  rootPath: string;
  totalSize: number;
  items: number;
  errorCount: number;
  errors: { path: string; message: string }[];
  cancelled: boolean;
  elapsedMs: number;
}

export type Risk = "safe" | "review";

export interface CleanItem {
  path: string;
  size: number;
  /** Unix seconds; 0 when unknown. */
  mtime: number;
}

export interface CleanGroup {
  ruleId: string;
  name: string;
  category: string;
  description: string;
  risk: Risk;
  /** Shown but never removable by diskwise (e.g. the OS Trash itself). */
  infoOnly: boolean;
  /** Needs a scan of the home folder first. */
  needsScan: boolean;
  size: number;
  items: CleanItem[];
}

export interface CleanAnalysis {
  groups: CleanGroup[];
  scannedTree: boolean;
}

export interface TrashOutcome {
  path: string;
  size: number;
  ok: boolean;
  error: string | null;
}

export interface TrashReport {
  dryRun: boolean;
  freed: number;
  moved: number;
  failed: number;
  outcomes: TrashOutcome[];
}

export interface DupFile {
  path: string;
  mtime: number;
}

export interface DupGroup {
  size: number;
  hash: string;
  files: DupFile[];
}

export interface DupProgress {
  phase: "grouping" | "partial" | "full" | "done";
  done: number;
  total: number;
}

export interface JournalEntry {
  time: number;
  action: "trash" | "dry-run";
  path: string;
  size: number;
  ok: boolean;
  error: string | null;
  source: string;
}

export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface TrashRequest {
  items: { path: string; size: number }[];
  /** Where the request came from, recorded in the journal. */
  source: "explorer" | "clean" | "duplicates";
}
