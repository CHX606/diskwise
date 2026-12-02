export interface RecentScan {
  path: string;
  size: number;
  scannedAt: number;
}

const key = "recentScans";
const limit = 3;

function isRecentScan(value: unknown): value is RecentScan {
  return (
    typeof value === "object" &&
    value !== null &&
    "path" in value &&
    typeof value.path === "string" &&
    value.path.length > 0 &&
    "size" in value &&
    typeof value.size === "number" &&
    Number.isFinite(value.size) &&
    value.size >= 0 &&
    "scannedAt" in value &&
    typeof value.scannedAt === "number" &&
    Number.isFinite(new Date(value.scannedAt).getTime())
  );
}

export function loadRecentScans(): RecentScan[] {
  try {
    const entries: unknown = JSON.parse(localStorage.getItem(key) ?? "[]");
    return Array.isArray(entries) ? entries.filter(isRecentScan).slice(0, limit) : [];
  } catch (error) {
    console.warn("Could not load recent scans", error);
    return [];
  }
}

export function rememberScan(history: RecentScan[], scan: RecentScan): RecentScan[] {
  const next = [scan, ...history.filter((entry) => entry.path !== scan.path)].slice(0, limit);
  try {
    localStorage.setItem(key, JSON.stringify(next));
  } catch (error) {
    console.warn("Could not save recent scans", error);
  }
  return next;
}
