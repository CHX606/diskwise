const ua = typeof navigator !== "undefined" ? navigator.userAgent : "";

export const isMac = /Mac OS X|Macintosh/.test(ua);
export const isWindows = /Windows/.test(ua);

export const revealLabel = isMac
  ? "Show in Finder"
  : isWindows
    ? "Show in Explorer"
    : "Show in folder";
export const trashName = isWindows ? "Recycle Bin" : "Trash";
