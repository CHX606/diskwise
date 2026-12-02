# Contributing to diskwise

Thanks for helping! The easiest and most useful contribution is a **new cleanup rule**: you don't need to know Rust or Svelte.

## Adding a cleanup rule

1. Open [`src-tauri/rules/cleanup.toml`](src-tauri/rules/cleanup.toml) and add a block:

   ```toml
   [[rule]]
   id = "dev.unity-cache"              # category.name, unique
   name = "Unity cache"                # shown in the app
   category = "Developer"              # System | Browsers | Developer | Files
   description = "Imported asset cache. Unity rebuilds it when you open a project."
   risk = "safe"                       # safe: pre-selected. review: the user's own files
   os = ["macos", "windows"]           # optional, default all
   mode = "contents"                   # see below
   paths = ["~/Library/Unity/cache", "{local_data}/Unity/cache"]
   ```

2. Run the tests: `cd src-tauri && cargo test rules`. They check every field.
3. Open a pull request. In the description, say **how the data comes back** after removal (the app re-creates it, a command re-downloads it, …) and link to official docs if you can.

### Modes

| Mode | Removes | Extra fields |
| --- | --- | --- |
| `contents` | each item inside the folder(s) | — |
| `self` | the folder or file itself | — |
| `older-than` | items inside the folder not changed for `days` | `days` |
| `stale-dirs` | folders named `name_match` (from the last scan) whose project hasn't changed for `days` | `name_match`, `days` |
| `large-unused` | files of at least `min_size_mb` not used for `days` (from the last scan) | `min_size_mb`, `days` |

### Path tokens

`~` (home), `{cache}`, `{local_data}`, `{data}`, `{config}`, `{downloads}`. These follow each OS's conventions through the [`dirs`](https://docs.rs/dirs) crate. A path segment that is exactly `*` matches any folder name, for example `{cache}/mozilla/firefox/*/cache2`.

### What makes a good rule

- **It only covers data that comes back on its own** (caches, build output, downloaded packages). If removing it loses work, settings or sign-ins, it isn't a cache: don't add it, or use `risk = "review"` in the `Files` category.
- **It's specific.** Prefer `.../Code Cache` over a whole app folder.
- **Info-only rules** (`info_only = true`) show a size but are never removed. Use them for things that need their own tool, like Docker's disk image (`docker system prune`).

### Rules can't widen safety

Rules only *suggest* paths. Every candidate still goes through [`safety.rs`](src-tauri/src/safety.rs), which refuses system folders, credentials and app data outside cache folders. If a rule needs a path that the guard refuses, that is a safety change: open an issue first and explain why.

## Working on the code

```sh
npm install
npm run tauri dev                      # the app with hot reload
npm run dev                            # UI only, in a browser, with sample data
npm run check && npm run format:check  # UI type-check and formatting
cd src-tauri
cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test
```

- Logic belongs in Rust modules. `commands.rs` stays a thin layer.
- Anything that removes files goes through `cleaner::remove`, and from there through `Guard::check`. Never call the `trash` crate anywhere else.
- **Tests must never touch real user data.** Use `tempfile` folders and the `FakeTrash` remover in `cleaner.rs`.
- Commits follow [Conventional Commits](https://www.conventionalcommits.org) (`feat:`, `fix:`, `docs:` …).
- Changes to `safety.rs` need a test that shows the new behaviour, plus a review from a maintainer.

## Reporting bugs

Use the issue templates. For anything that could remove the wrong files, follow [SECURITY.md](SECURITY.md) instead of opening a public issue.
