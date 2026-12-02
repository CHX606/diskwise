# Decisions

Short log of choices that shape the code. Newest last.

1. **SvelteKit in SPA mode** (adapter-static, `ssr = false`) — it is what
   `create-tauri-app` ships for Svelte + TS, and gives us routing for free.
2. **Tree stays in Rust.** The UI never receives the whole scan; it requests
   pruned views. Sending 1M nodes over IPC would freeze the webview.
3. **Custom rayon walker instead of jwalk/walkdir.** We need per-directory
   cancellation, hard-link de-duplication, on-disk sizes and a tree shape in
   one pass; a ~150-line recursive `rayon::scope` walker does all of it.
4. **On-disk size**: Unix uses `st_blocks * 512` (sparse files and APFS clones
   are not over-counted); Windows uses the logical length (good enough for v0.1).
5. **Never permanent delete.** All removals go through the `trash` crate. The
   OS Trash/Recycle Bin itself is *reported* but never emptied by diskwise —
   emptying it is a permanent delete, so the user does that from the OS.
6. **Hard denylist + protected zones** live in `safety.rs` and are not
   configurable from the UI. App-data zones (`~/Library`, `~/.config`,
   `%APPDATA%`, …) are protected except for explicit cache sub-paths.
7. **System temp folders are not cleaned** (`/tmp`, `/private/var/folders`,
   `C:\Windows\Temp`): running processes own files there and they sit inside
   the system denylist. Only per-user caches are offered.
8. **Default selection is conservative.** Cache rules are pre-selected; "large
   old files" and "old downloads" are shown but never pre-selected.
9. **Read-only by default**: scanning and browsing never touch files; every
   removal needs a preview listing exact paths + total size and an explicit
   confirm click. A *Dry run* switch simulates removals and only writes the
   journal.
10. **Browser demo mode.** When the UI runs outside Tauri it uses generated
    sample data. Used for screenshots, the README GIF and UI tests.
