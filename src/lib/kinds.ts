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

/** Pick black or white text for a fill colour. */
export function textOn(hex: string): string {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex);
  if (!m) return "#fff";
  const n = parseInt(m[1], 16);
  const lin = (c: number) => {
    const v = c / 255;
    return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
  };
  const L = 0.2126 * lin((n >> 16) & 255) + 0.7152 * lin((n >> 8) & 255) + 0.0722 * lin(n & 255);
  return L > 0.36 ? "#14171c" : "#ffffff";
}

/** Mix two #rrggbb colours; t = share of `b`. */
export function mix(a: string, b: string, t: number): string {
  const pa = parseInt(a.slice(1), 16);
  const pb = parseInt(b.slice(1), 16);
  if (Number.isNaN(pa) || Number.isNaN(pb)) return a;
  const ch = (shift: number) =>
    Math.round(((pa >> shift) & 255) * (1 - t) + ((pb >> shift) & 255) * t);
  return "#" + ((1 << 24) | (ch(16) << 16) | (ch(8) << 8) | ch(0)).toString(16).slice(1);
}
