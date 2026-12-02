import type { Kind } from "./types";

export const KIND_LABEL: Record<Kind, string> = {
  video: "Video",
  archive: "Archives & disk images",
  image: "Images",
  document: "Documents",
  audio: "Audio",
  code: "Code & build output",
  app: "Apps & libraries",
  other: "Other",
  dir: "Folder",
};

/** Legend order = categorical palette order. */
export const LEGEND: Kind[] = [
  "video",
  "archive",
  "image",
  "document",
  "audio",
  "code",
  "app",
  "other",
];

export function kindVar(kind: Kind): string {
  return `--k-${kind}`;
}

export function readKindColors(el: Element): Record<Kind, string> {
  const s = getComputedStyle(el);
  const out = {} as Record<Kind, string>;
  for (const k of [...LEGEND, "dir"] as Kind[]) out[k] = s.getPropertyValue(kindVar(k)).trim();
  return out;
}

/** Parse #rgb, #rrggbb or rgb()/rgba() into [r, g, b]. WebKit may hand back
    custom properties in a shortened form (#fff), so accept all of them. */
export function parseColor(c: string): [number, number, number] | null {
  const v = c.trim().toLowerCase();
  let m = /^#([0-9a-f]{3})$/.exec(v);
  if (m) return [...m[1]].map((h) => parseInt(h + h, 16)) as [number, number, number];
  m = /^#([0-9a-f]{6})$/.exec(v);
  if (m) {
    const n = parseInt(m[1], 16);
    return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
  }
  m = /^rgba?\(\s*(\d+)[\s,]+(\d+)[\s,]+(\d+)/.exec(v);
  if (m) return [Number(m[1]), Number(m[2]), Number(m[3])];
  return null;
}

function hex([r, g, b]: [number, number, number]): string {
  return "#" + [r, g, b].map((x) => Math.round(x).toString(16).padStart(2, "0")).join("");
}

/** Pick black or white text for a fill colour. */
export function textOn(color: string): string {
  const c = parseColor(color);
  if (!c) return "#ffffff";
  const lin = (x: number) => {
    const v = x / 255;
    return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
  };
  const L = 0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2]);
  return L > 0.36 ? "#14171c" : "#ffffff";
}

/** Mix two colours; t = share of `b`. */
export function mix(a: string, b: string, t: number): string {
  const ca = parseColor(a);
  const cb = parseColor(b);
  if (!ca || !cb) return a;
  return hex([0, 1, 2].map((i) => ca[i] * (1 - t) + cb[i] * t) as [number, number, number]);
}
