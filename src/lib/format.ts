const UNITS = ["B", "KB", "MB", "GB", "TB", "PB"];

/** Human-readable size using decimal units, like Finder and Explorer. */
export function bytes(n: number, digits = 1): string {
  if (!Number.isFinite(n) || n <= 0) return "0 B";
  const i = Math.min(Math.floor(Math.log10(n) / 3), UNITS.length - 1);
  const v = n / 10 ** (i * 3);
  const d = i === 0 ? 0 : v >= 100 ? 0 : digits;
  return `${v.toFixed(d)} ${UNITS[i]}`;
}

export function count(n: number): string {
  return new Intl.NumberFormat("en-US").format(n);
}

export function percent(share: number): string {
  if (share <= 0) return "0%";
  if (share < 0.001) return "<0.1%";
  return `${(share * 100).toFixed(share < 0.1 ? 1 : 0)}%`;
}

export function ago(unixSecs: number, now = Date.now() / 1000): string {
  if (!unixSecs) return "unknown";
  const s = Math.max(0, now - unixSecs);
  const day = 86400;
  if (s < 3600) return "just now";
  if (s < day) return `${Math.floor(s / 3600)} h ago`;
  if (s < 30 * day) return `${Math.floor(s / day)} days ago`;
  if (s < 365 * day) return `${Math.floor(s / (30 * day))} months ago`;
  const y = Math.floor(s / (365 * day));
  return y === 1 ? "1 year ago" : `${y} years ago`;
}

export function duration(ms: number): string {
  if (ms < 1000) return `${ms} ms`;
  const s = ms / 1000;
  if (s < 60) return `${s.toFixed(1)} s`;
  return `${Math.floor(s / 60)} min ${Math.round(s % 60)} s`;
}

export function basename(path: string): string {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? path;
}

export function parentDir(path: string): string {
  const i = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  return i > 0 ? path.slice(0, i) : path;
}

/** Replace the home folder prefix with ~ for display. */
export function tildify(path: string, home: string | null): string {
  if (home && path.startsWith(home)) return "~" + path.slice(home.length);
  return path;
}
