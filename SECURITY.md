# Security policy

diskwise moves files to the Trash, so a bug that makes it pick the wrong files is a security issue, even if it never deletes anything permanently.

## Please report privately

- a way to make diskwise move something the safety guard should refuse: a system folder, credentials, app data outside caches, your home folder
- a path trick that gets past [`safety.rs`](src-tauri/src/safety.rs): symlinks, junctions, `..`, case differences, Unicode look-alikes, network or mounted drives
- a cleanup rule that removes data which does not come back on its own

Report through GitHub's **Report a vulnerability** button (Security tab → Advisories) and don't open a public issue. Please include your OS and version, the diskwise version, and the steps or paths involved.

We aim to reply within 3 days and to ship a fix, or turn off the affected rule, within 14 days.

## Supported versions

Only the latest release gets fixes.

## How diskwise protects your files

- Scanning is read-only.
- Removal always goes to the OS Trash or Recycle Bin, never a permanent delete, and diskwise never empties the Trash.
- Every removal is shown for review first and written to a local journal.
- All checks run in Rust, and the UI and the rules file cannot turn them off.
- diskwise has no telemetry and makes no network requests.
