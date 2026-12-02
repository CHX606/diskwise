# diskwise — MVP plan

## Architecture

```
┌─────────────────────────── Svelte (webview) ───────────────────────────┐
│  Scan view ─ Treemap (canvas, d3-hierarchy) ─ Clean ─ Duplicates ─ Log │
│                      src/lib/api.ts  (Tauri invoke / browser demo)     │
└───────────────────────────────┬────────────────────────────────────────┘
                     invoke / events (JSON)
┌───────────────────────────────┴──── Rust (src-tauri/src) ──────────────┐
│ scan.rs        parallel walker (rayon), progress counters, cancel flag │
│ tree.rs        flat arena of nodes kept in Rust; never shipped whole   │
│ view.rs        depth-limited, size-pruned slices of the tree for the UI│
│ rules.rs       cleanup rules loaded from rules/cleanup.toml            │
│ cleaner.rs     analyse rules → candidates; trash candidates; dry-run   │
│ safety.rs      canonicalisation + hard denylist (single gatekeeper)    │
│ journal.rs     append-only JSONL log of every cleanup action           │
│ duplicates.rs  size → partial blake3 → full blake3                     │
│ commands.rs    thin Tauri command layer, app state                     │
└────────────────────────────────────────────────────────────────────────┘
```

Key ideas

- The full tree (can be millions of nodes) stays in Rust. The UI asks for a
  *view*: one directory, a few levels deep, with tiny entries merged into
  "N smaller items". This keeps the treemap at 60 fps no matter the disk size.
- Every path that could be removed passes through `safety::check_removable`.
  There is no other code path to the `trash` crate. Nothing is ever deleted
  permanently.
- Cleanup rules are data (`src-tauri/rules/cleanup.toml`) so contributors can
  add rules without touching Rust.

## Milestones

| # | Scope | Done when |
|---|-------|-----------|
| 1 | Repo, Tauri 2 + SvelteKit + TS, CI, MIT, docs | `cargo check` + `npm run check` pass |
| 2 | Scanner: parallel, progress, cancel, permission errors, no symlinks, on-disk size, hard links counted once | unit tests on temp dirs |
| 3 | Treemap: drill-down, breadcrumb, tooltip, colour by kind, light/dark, "Other" grouping | renders 1M-node tree smoothly |
| 4 | Safe clean: rules file, analysis, preview, trash, journal, dry-run, denylist + tests | safety test suite green |
| 5 | Duplicates: size → partial hash → full hash, keep selection | unit tests |
| 6 | Summary + share image, empty/loading/error states, keyboard shortcuts | visual check |
| 7 | GitHub Actions release builds (.dmg, .msi/.exe, .AppImage/.deb) | workflow lint |
| 8 | README, CONTRIBUTING, SECURITY, templates | — |
| 9 | Release script, final verification | all checks green |
