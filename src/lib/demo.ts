// Sample data used when the UI runs in a plain browser (no Tauri backend).
// Powers the browser demo, README screenshots and UI tests.

import type {
  CleanAnalysis,
  DupGroup,
  JournalEntry,
  Kind,
  NodeInfo,
  View,
  ViewNode,
} from "./types";

interface DNode {
  id: number;
  name: string;
  parent: number;
  size: number;
  items: number;
  mtime: number;
  kind: Kind;
  dominant: Kind;
  children: number[];
}

const NOW = Math.floor(Date.now() / 1000);
const DAY = 86400;
const GB = 1e9;
const MB = 1e6;

function rng(seed: number) {
  return () => {
    seed |= 0;
    seed = (seed + 0x6d2b79f5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const KIND_BY_EXT: Record<string, Kind> = {
  mp4: "video",
  mov: "video",
  mkv: "video",
  jpg: "image",
  heic: "image",
  png: "image",
  psd: "image",
  mp3: "audio",
  flac: "audio",
  wav: "audio",
  js: "code",
  ts: "code",
  rs: "code",
  rlib: "code",
  o: "code",
  json: "code",
  py: "code",
  zip: "archive",
  dmg: "archive",
  raw: "archive",
  iso: "archive",
  tar: "archive",
  gz: "archive",
  vmdk: "archive",
  pdf: "document",
  docx: "document",
  key: "document",
  xlsx: "document",
  md: "document",
  app: "app",
  dylib: "app",
  so: "app",
};

function kindOf(name: string): Kind {
  const ext = name.split(".").pop()?.toLowerCase() ?? "";
  return name.includes(".") ? (KIND_BY_EXT[ext] ?? "other") : "other";
}

type Spec = [string, number | Spec[], number?]; // [name, size | children, age in days]

export const DEMO_HOME = "/Users/demo";

function buildSpec(): Spec {
  const r = rng(42);
  const files = (prefix: string, ext: string, n: number, avg: number, age = 200): Spec[] =>
    Array.from({ length: n }, (_, i): Spec => [
      `${prefix}-${String(i + 1).padStart(3, "0")}.${ext}`,
      Math.round(avg * (0.3 + r() * 1.4)),
      Math.round(age * (0.75 + r() * 0.5)),
    ]);
  const project = (name: string, nm: number, age: number): Spec => [
    name,
    [
      [
        "node_modules",
        [
          ...files("pkg", "js", 40, nm / 60, age),
          [".cache", files("chunk", "json", 12, nm / 80, age)],
          ["@esbuild", [["esbuild", nm / 8, age]]],
        ],
        age,
      ],
      ["src", files("module", "ts", 30, 18_000, age), age],
      ["dist", files("bundle", "js", 6, 2 * MB, age), age],
      ["package.json", 2_000, age],
    ],
    age,
  ];
  return [
    DEMO_HOME,
    [
      [
        "Movies",
        [
          [
            "Final Cut Projects",
            [
              ["Wedding 2025.fcpbundle", files("render", "mov", 14, 2.4 * GB, 300)],
              ["Trip to Đà Lạt", files("clip", "mp4", 26, 640 * MB, 120)],
            ],
          ],
          ...files("screen-recording", "mov", 9, 1.1 * GB, 400),
        ],
      ],
      [
        "Pictures",
        [
          [
            "Photos Library.photoslibrary",
            [
              ["originals", files("IMG", "heic", 160, 4.2 * MB, 700)],
              ["resources", files("derivative", "jpg", 90, 1.6 * MB, 600)],
            ],
          ],
          ["Exports", files("export", "png", 40, 7 * MB, 90)],
          ["Design", files("poster", "psd", 12, 180 * MB, 500)],
        ],
      ],
      [
        "Projects",
        [
          project("shop-frontend", 1.1 * GB, 12),
          project("old-portfolio", 860 * MB, 420),
          project("hackathon-2024", 1.4 * GB, 610),
          project("api-server", 640 * MB, 3),
          [
            "rust-playground",
            [
              [
                "target",
                [
                  ["debug", files("dep", "rlib", 60, 38 * MB, 40)],
                  ["release", files("dep", "o", 30, 22 * MB, 40)],
                ],
              ],
            ],
          ],
        ],
      ],
      [
        "Downloads",
        [
          ...files("installer", "dmg", 7, 900 * MB, 300),
          ...files("ubuntu-24.04-desktop", "iso", 2, 5.8 * GB, 380),
          ...files("invoice", "pdf", 40, 240_000, 200),
          ...files("archive", "zip", 12, 300 * MB, 260),
        ],
      ],
      [
        "Music",
        [
          ["Logic", files("bounce", "wav", 30, 90 * MB, 500)],
          ...files("track", "flac", 120, 32 * MB, 900),
        ],
      ],
      [
        "Documents",
        [
          ...files("report", "docx", 60, 1.4 * MB, 300),
          ...files("deck", "key", 14, 120 * MB, 200),
          ["VMs", [["windows-11.vmdk", 38 * GB, 160]]],
        ],
      ],
      [
        "Library",
        [
          [
            "Caches",
            [
              ["com.google.Chrome", files("cache", "other", 30, 70 * MB, 2)],
              ["com.spotify.client", files("storage", "other", 20, 55 * MB, 1)],
              ["Homebrew", files("bottle", "gz", 25, 48 * MB, 40)],
            ],
          ],
          ["Developer", [["Xcode", [["DerivedData", files("Build", "o", 50, 120 * MB, 30)]]]]],
          ["Application Support", files("app-data", "other", 40, 60 * MB, 10)],
          ["Containers", [["com.docker.docker", [["Docker.raw", 31 * GB, 5]]]]],
        ],
      ],
      [".npm", [["_cacache", files("content", "other", 80, 18 * MB, 50)]]],
      [".cargo", [["registry", files("crate", "gz", 90, 9 * MB, 80)]]],
      [".Trash", files("old", "zip", 8, 400 * MB, 60)],
    ],
  ];
}

class DemoTree {
  nodes: DNode[] = [];
  constructor() {
    this.add(buildSpec(), -1);
    this.nodes.forEach((n) => n.children.sort((a, b) => this.nodes[b].size - this.nodes[a].size));
  }
  private add(spec: Spec, parent: number): number {
    const [name, body, age = 30] = spec;
    const id = this.nodes.length;
    const node: DNode = {
      id,
      name,
      parent,
      size: 0,
      items: 0,
      mtime: NOW - age * DAY,
      kind: Array.isArray(body) ? "dir" : kindOf(name),
      dominant: "other",
      children: [],
    };
    this.nodes.push(node);
    if (Array.isArray(body)) {
      for (const c of body) {
        const cid = this.add(c, id);
        const child = this.nodes[cid];
        node.children.push(cid);
        node.size += child.size;
        node.items += child.items;
        node.mtime = Math.max(node.mtime, child.mtime);
      }
      const byKind = new Map<Kind, number>();
      const walk = (x: DNode) => {
        if (x.kind !== "dir") byKind.set(x.kind, (byKind.get(x.kind) ?? 0) + x.size);
        else x.children.forEach((c) => walk(this.nodes[c]));
      };
      walk(node);
      node.dominant = [...byKind.entries()].sort((a, b) => b[1] - a[1])[0]?.[0] ?? "other";
    } else {
      node.size = Math.round(body);
      node.items = 1;
      node.dominant = node.kind;
    }
    return id;
  }
  path(id: number): string {
    const parts: string[] = [];
    for (let cur = id; cur > 0; cur = this.nodes[cur].parent) parts.unshift(this.nodes[cur].name);
    return [DEMO_HOME, ...parts].join("/");
  }
  view(id: number, depth = 3): View {
    const root = this.nodes[id];
    const min = root.size * 0.0008;
    const build = (n: DNode, d: number): ViewNode => {
      const out: ViewNode = {
        id: n.id,
        name: n.name,
        size: n.size,
        items: n.items,
        kind: n.kind,
        dominant: n.dominant,
        mtime: n.mtime,
        merged: 0,
        truncated: false,
        children: [],
      };
      if (!n.children.length) return out;
      if (d === 0) return { ...out, truncated: true };
      let restSize = 0,
        restItems = 0,
        restCount = 0;
      for (const cid of n.children) {
        const c = this.nodes[cid];
        if (c.size >= Math.max(min, 1) && out.children.length < 300)
          out.children.push(build(c, d - 1));
        else {
          restSize += c.size;
          restItems += c.items;
          restCount++;
        }
      }
      if (restCount && restSize)
        out.children.push({
          id: null,
          name: `${restCount} smaller items`,
          size: restSize,
          items: restItems,
          kind: "other",
          dominant: "other",
          mtime: 0,
          merged: restCount,
          truncated: false,
          children: [],
        });
      return out;
    };
    const crumbs = [];
    for (let cur = id; cur >= 0; cur = this.nodes[cur].parent)
      crumbs.unshift({ id: cur, name: cur === 0 ? DEMO_HOME : this.nodes[cur].name });
    return { root: build(root, depth), path: this.path(id), crumbs, totalSize: this.nodes[0].size };
  }
  info(id: number): NodeInfo {
    const n = this.nodes[id];
    return {
      id,
      path: this.path(id),
      name: n.name,
      size: n.size,
      items: n.items,
      mtime: n.mtime,
      used: n.mtime,
      kind: n.kind,
      share: n.size / this.nodes[0].size,
    };
  }
  findDir(name: string): DNode[] {
    return this.nodes.filter((n) => n.name === name && n.kind === "dir");
  }
  childrenOf(path: string): DNode[] {
    const n = this.nodes.find((x) => this.path(x.id) === path);
    return n ? n.children.map((c) => this.nodes[c]) : [];
  }
}

let tree: DemoTree | null = null;
export function demoTree(): DemoTree {
  tree ??= new DemoTree();
  return tree;
}

export function demoClean(): CleanAnalysis {
  const t = demoTree();
  const items = (path: string) =>
    t.childrenOf(path).map((c) => ({ path: t.path(c.id), size: c.size, mtime: c.mtime }));
  const group = (
    ruleId: string,
    name: string,
    category: string,
    description: string,
    list: { path: string; size: number; mtime: number }[],
    risk: "safe" | "review" = "safe",
    infoOnly = false,
  ) => ({
    ruleId,
    name,
    category,
    description,
    risk,
    infoOnly,
    needsScan: false,
    size: list.reduce((s, i) => s + i.size, 0),
    items: list,
  });
  const activity = (n: DNode) =>
    Math.max(
      0,
      ...t.nodes[n.parent].children.filter((c) => c !== n.id).map((c) => t.nodes[c].mtime),
    );
  const nm = t
    .findDir("node_modules")
    .filter((n) => NOW - activity(n) > 30 * DAY)
    .map((n) => ({ path: t.path(n.id), size: n.size, mtime: activity(n) }));
  const large = t.nodes
    .filter((n) => n.kind !== "dir" && n.size > 500 * MB && NOW - n.mtime > 90 * DAY)
    // app data is protected by the safety guard, so it is never offered
    .filter((n) => !t.path(n.id).includes("/Library/"))
    .map((n) => ({ path: t.path(n.id), size: n.size, mtime: n.mtime }));
  const downloads = t
    .childrenOf(`${DEMO_HOME}/Downloads`)
    .filter((n) => NOW - n.mtime > 90 * DAY)
    .map((n) => ({ path: t.path(n.id), size: n.size, mtime: n.mtime }));
  return {
    scannedTree: true,
    groups: [
      group(
        "system.trash",
        "Trash",
        "System",
        "Files you already deleted. Empty the Trash from Finder to free this space.",
        items(`${DEMO_HOME}/.Trash`),
        "safe",
        true,
      ),
      group(
        "system.user-caches",
        "App caches",
        "System",
        "Data apps re-create automatically.",
        items(`${DEMO_HOME}/Library/Caches`),
      ),
      group(
        "dev.xcode-derived-data",
        "Xcode DerivedData",
        "Developer",
        "Build products Xcode rebuilds on demand.",
        items(`${DEMO_HOME}/Library/Developer/Xcode/DerivedData`),
      ),
      group(
        "dev.npm-cache",
        "npm cache",
        "Developer",
        "Downloaded packages npm can fetch again.",
        items(`${DEMO_HOME}/.npm/_cacache`),
      ),
      group(
        "dev.cargo-registry",
        "Cargo registry cache",
        "Developer",
        "Downloaded crates cargo can fetch again.",
        items(`${DEMO_HOME}/.cargo/registry`),
      ),
      group(
        "dev.stale-node-modules",
        "Stale node_modules",
        "Developer",
        "Dependencies of projects untouched for 30+ days. Run npm install to restore.",
        nm,
      ),
      group(
        "files.large-old",
        "Large files not used in 90+ days",
        "Files",
        "Review before removing — these are your files.",
        large,
        "review",
      ),
      group(
        "files.old-downloads",
        "Old downloads",
        "Files",
        "Files in Downloads older than 90 days.",
        downloads,
        "review",
      ),
    ].filter((g) => g.size > 0),
  };
}

export function demoDuplicates(): DupGroup[] {
  return [
    {
      size: 5.8 * GB,
      hash: "a1",
      files: [
        { path: `${DEMO_HOME}/Downloads/ubuntu-24.04-desktop-001.iso`, mtime: NOW - 380 * DAY },
        { path: `${DEMO_HOME}/Documents/VMs/ubuntu.iso`, mtime: NOW - 200 * DAY },
      ],
    },
    {
      size: 1.1 * GB,
      hash: "b2",
      files: [
        { path: `${DEMO_HOME}/Movies/screen-recording-003.mov`, mtime: NOW - 300 * DAY },
        { path: `${DEMO_HOME}/Desktop/demo final.mov`, mtime: NOW - 290 * DAY },
        { path: `${DEMO_HOME}/Desktop/demo final (1).mov`, mtime: NOW - 289 * DAY },
      ],
    },
    {
      size: 180 * MB,
      hash: "c3",
      files: [
        { path: `${DEMO_HOME}/Pictures/Design/poster-004.psd`, mtime: NOW - 500 * DAY },
        { path: `${DEMO_HOME}/Downloads/poster-004 copy.psd`, mtime: NOW - 420 * DAY },
      ],
    },
  ];
}

export const demoJournal: JournalEntry[] = [];
