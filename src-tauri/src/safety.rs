//! The single gatekeeper for anything diskwise might move to the Trash.
//!
//! Every removal path calls [`Guard::check`]. It is deliberately strict and
//! not configurable from the UI or the rules file:
//!
//! * relative paths, `..` components and missing files are refused
//! * the final component is never followed if it is a symlink (we trash the
//!   link itself), but every parent symlink is resolved before checking
//! * filesystem roots, mount points, the home folder and any ancestor of a
//!   protected location are refused
//! * system folders (`/usr`, `/System`, `C:\Windows`, …) are refused
//! * credentials (`~/.ssh`, `~/.gnupg`, keychains, cloud CLIs) are refused
//! * app-data zones (`~/Library`, `~/.config`, `%APPDATA%`, …) are refused
//!   except strictly inside cache folders

use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Denied {
    NotAbsolute,
    BadComponent,
    Missing,
    Root,
    MountPoint,
    HomeOrAncestor,
    System(PathBuf),
    Protected(PathBuf),
    AppData(PathBuf),
}

impl std::fmt::Display for Denied {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Denied::NotAbsolute => write!(f, "only absolute paths can be removed"),
            Denied::BadComponent => write!(f, "paths with '..' are not allowed"),
            Denied::Missing => write!(f, "it no longer exists"),
            Denied::Root => write!(f, "a disk root is never removed"),
            Denied::MountPoint => write!(f, "a mounted drive is never removed"),
            Denied::HomeOrAncestor => write!(f, "your home folder is never removed"),
            Denied::System(p) => write!(f, "{} is a protected system location", p.display()),
            Denied::Protected(p) => write!(f, "{} holds credentials and is protected", p.display()),
            Denied::AppData(p) => write!(
                f,
                "{} holds app data; only caches inside it can be removed",
                p.display()
            ),
        }
    }
}

/// Folder names that mark caches inside app-data zones. Only paths strictly
/// *inside* one of these are allowed within a zone.
const CACHE_DIR_NAMES: &[&str] = &[
    "Cache",
    "Caches",
    "cache",
    "cache2",
    "Code Cache",
    "GPUCache",
    "ShaderCache",
    "GrShaderCache",
    "DerivedData",
    "Logs",
    "npm-cache",
    "Temp",
];

/// Credential stores, relative to home. Never removable, nor any ancestor.
const PROTECTED_IN_HOME: &[&str] = &[
    ".ssh",
    ".gnupg",
    ".password-store",
    ".aws",
    ".azure",
    ".kube",
    ".config/gcloud",
    ".config/gh",
    ".docker/config.json",
    ".local/share/keyrings",
    "Library/Keychains",
    "Library/Mobile Documents",
    "Library/Mail",
    "Library/Messages",
    "Library/Photos",
    "AppData/Roaming/Microsoft/Credentials",
    "AppData/Roaming/Microsoft/Protect",
];

#[derive(Debug, Clone)]
pub struct Guard {
    home: PathBuf,
    system: Vec<PathBuf>,
    protected: Vec<PathBuf>,
    zones: Vec<PathBuf>,
    /// Also check that the path is not on a different device than its parent.
    check_mounts: bool,
}

impl Guard {
    /// Guard for the user running diskwise, with the platform's system list.
    pub fn for_current_user() -> Guard {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/nonexistent-home"));
        Guard::new(&home, system_paths(), true)
    }

    /// Build a guard for an explicit home folder (used by tests).
    pub fn new(home: &Path, system: Vec<PathBuf>, check_mounts: bool) -> Guard {
        let home = canon_or_same(home);
        let protected = PROTECTED_IN_HOME.iter().map(|p| home.join(p)).collect();
        let zones = zone_roots(&home);
        // Keep both the literal and the resolved form: on many Linux systems
        // `/bin` is a symlink to `/usr/bin`, and the link itself must stay
        // protected too.
        let mut all = vec![];
        for p in system {
            let c = canon_or_same(&p);
            if c != p {
                all.push(c);
            }
            all.push(p);
        }
        let system = all;
        Guard {
            home,
            system,
            protected,
            zones,
            check_mounts,
        }
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    /// Returns the resolved path to remove, or why it must not be removed.
    pub fn check(&self, path: &Path) -> Result<PathBuf, Denied> {
        if !path.is_absolute() {
            return Err(Denied::NotAbsolute);
        }
        // `..` is a ParentDir component in normal paths, but a plain name in
        // Windows verbatim paths (`\\?\C:\a\..\b`), so check the text too.
        if path.components().any(|c| {
            matches!(c, Component::ParentDir | Component::CurDir)
                || c.as_os_str() == ".."
                || c.as_os_str() == "."
        }) {
            return Err(Denied::BadComponent);
        }
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return Err(Denied::Root);
        };
        let parent = dunce::canonicalize(parent).map_err(|_| Denied::Missing)?;
        let resolved = parent.join(name);
        let meta = fs::symlink_metadata(&resolved).map_err(|_| Denied::Missing)?;
        if resolved.parent().is_none() || resolved.file_name().is_none() {
            return Err(Denied::Root);
        }

        if same(&resolved, &self.home) || within(&self.home, &resolved) {
            return Err(Denied::HomeOrAncestor);
        }
        for s in &self.system {
            if within(&resolved, s) || within(s, &resolved) {
                return Err(Denied::System(s.clone()));
            }
        }
        for p in &self.protected {
            if within(&resolved, p) || within(p, &resolved) {
                return Err(Denied::Protected(p.clone()));
            }
        }
        for z in &self.zones {
            if within(z, &resolved) {
                // Removing a zone itself or one of its ancestors.
                return Err(Denied::AppData(z.clone()));
            }
            if within(&resolved, z) && !inside_cache_dir(&resolved, z) {
                return Err(Denied::AppData(z.clone()));
            }
        }
        if self.check_mounts && !meta.file_type().is_symlink() && is_mount_point(&resolved) {
            return Err(Denied::MountPoint);
        }
        Ok(resolved)
    }
}

fn canon_or_same(p: &Path) -> PathBuf {
    dunce::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

const FOLD_CASE: bool = cfg!(any(target_os = "macos", windows));

/// Path components as comparable strings: case-folded on macOS and Windows
/// (their default filesystems are case-insensitive) and with Windows drive
/// prefixes normalised, so `\\?\C:\` and `C:\` compare equal.
fn comps(p: &Path) -> Vec<String> {
    p.components()
        .map(|c| {
            let s = match c {
                #[cfg(windows)]
                Component::Prefix(pre) => match pre.kind() {
                    std::path::Prefix::VerbatimDisk(d) | std::path::Prefix::Disk(d) => {
                        format!("{}:", (d as char).to_ascii_uppercase())
                    }
                    _ => pre.as_os_str().to_string_lossy().into_owned(),
                },
                other => other.as_os_str().to_string_lossy().into_owned(),
            };
            if FOLD_CASE { s.to_lowercase() } else { s }
        })
        .collect()
}

/// `child` equals `parent` or lies inside it.
pub fn within(child: &Path, parent: &Path) -> bool {
    let c = comps(child);
    let p = comps(parent);
    p.len() <= c.len() && p.iter().zip(&c).all(|(a, b)| a == b)
}

fn same(a: &Path, b: &Path) -> bool {
    comps(a) == comps(b)
}

/// True when `path` is strictly inside a cache-named folder below `zone`.
fn inside_cache_dir(path: &Path, zone: &Path) -> bool {
    let all = comps(path);
    let rel = &all[comps(zone).len().min(all.len())..];
    // The last component is the item itself; a cache folder must be above it.
    rel.iter().take(rel.len().saturating_sub(1)).any(|c| {
        CACHE_DIR_NAMES.iter().any(|n| {
            if FOLD_CASE {
                c == &n.to_lowercase()
            } else {
                c == n
            }
        })
    })
}

fn zone_roots(home: &Path) -> Vec<PathBuf> {
    let mut z = vec![
        home.join("Library"),
        home.join(".config"),
        home.join(".local/share"),
        home.join(".local/state"),
        home.join("AppData"),
    ];
    if let Ok(v) = std::env::var("APPDATA") {
        z.push(canon_or_same(Path::new(&v)));
    }
    if let Ok(v) = std::env::var("LOCALAPPDATA") {
        z.push(canon_or_same(Path::new(&v)));
    }
    z
}

/// System locations for the platform diskwise runs on.
pub fn system_paths() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = vec![];
    if cfg!(windows) {
        let env = |k: &str, d: &str| std::env::var(k).unwrap_or_else(|_| d.to_string());
        let drive = env("SystemDrive", "C:");
        for p in [
            env("SystemRoot", &format!("{drive}\\Windows")),
            env("ProgramFiles", &format!("{drive}\\Program Files")),
            env(
                "ProgramFiles(x86)",
                &format!("{drive}\\Program Files (x86)"),
            ),
            env("ProgramData", &format!("{drive}\\ProgramData")),
            format!("{drive}\\$Recycle.Bin"),
            format!("{drive}\\System Volume Information"),
            format!("{drive}\\Recovery"),
            format!("{drive}\\Boot"),
            format!("{drive}\\pagefile.sys"),
            format!("{drive}\\hiberfil.sys"),
            format!("{drive}\\swapfile.sys"),
        ] {
            v.push(PathBuf::from(p));
        }
    } else {
        for p in [
            "/bin",
            "/sbin",
            "/usr",
            "/etc",
            "/var",
            "/lib",
            "/lib32",
            "/lib64",
            "/libx32",
            "/boot",
            "/dev",
            "/proc",
            "/sys",
            "/run",
            "/opt",
            "/srv",
            "/snap",
            "/tmp",
            "/lost+found",
        ] {
            v.push(PathBuf::from(p));
        }
        if cfg!(target_os = "macos") {
            for p in [
                "/System",
                "/Library",
                "/Applications",
                "/private",
                "/Volumes",
                "/cores",
                "/Network",
            ] {
                v.push(PathBuf::from(p));
            }
        }
    }
    v
}

#[cfg(unix)]
fn is_mount_point(p: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (fs::symlink_metadata(p), p.parent().map(fs::metadata)) {
        (Ok(m), Some(Ok(pm))) => m.is_dir() && m.dev() != pm.dev(),
        _ => false,
    }
}

#[cfg(not(unix))]
fn is_mount_point(p: &Path) -> bool {
    // A drive root has no parent and is already refused as Root.
    p.parent().is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fx {
        _tmp: tempfile::TempDir,
        home: PathBuf,
        sys: PathBuf,
        guard: Guard,
    }

    /// A fake home and a fake "system" folder inside a temp dir.
    fn fx() -> Fx {
        let tmp = tempfile::tempdir().unwrap();
        let base = fs::canonicalize(tmp.path()).unwrap();
        let home = base.join("home/alice");
        let sys = base.join("sys");
        for d in [
            "Projects/app/node_modules/x",
            ".ssh",
            ".gnupg",
            "Library/Caches/com.example/data",
            "Library/Application Support/Foo/Cache/blob",
            "Library/Application Support/Foo/settings",
            "Library/Keychains",
            ".config/google-chrome/Default/Code Cache/js",
            ".config/google-chrome/Default/Preferences.d",
            ".cache/pip/http",
            "Downloads",
        ] {
            fs::create_dir_all(home.join(d)).unwrap();
        }
        fs::write(home.join("Downloads/big.iso"), b"x").unwrap();
        fs::write(home.join(".ssh/id_ed25519"), b"secret").unwrap();
        fs::create_dir_all(sys.join("bin")).unwrap();
        fs::write(sys.join("bin/sh"), b"x").unwrap();
        let guard = Guard::new(&home, vec![sys.clone()], false);
        Fx {
            _tmp: tmp,
            home,
            sys,
            guard,
        }
    }

    fn ok(g: &Guard, p: &Path) {
        assert!(
            g.check(p).is_ok(),
            "expected allowed: {} -> {:?}",
            p.display(),
            g.check(p)
        );
    }

    fn denied(g: &Guard, p: &Path) -> Denied {
        match g.check(p) {
            Ok(r) => panic!(
                "expected denied: {} (resolved {})",
                p.display(),
                r.display()
            ),
            Err(d) => d,
        }
    }

    #[test]
    fn ordinary_user_files_are_allowed() {
        let f = fx();
        ok(&f.guard, &f.home.join("Downloads/big.iso"));
        ok(&f.guard, &f.home.join("Projects/app/node_modules"));
        ok(&f.guard, &f.home.join(".cache/pip/http"));
        ok(&f.guard, &f.home.join(".cache/pip"));
    }

    #[test]
    fn home_and_its_ancestors_are_denied() {
        let f = fx();
        assert_eq!(denied(&f.guard, &f.home), Denied::HomeOrAncestor);
        assert_eq!(
            denied(&f.guard, f.home.parent().unwrap()),
            Denied::HomeOrAncestor
        );
        assert_eq!(
            denied(&f.guard, &f.sys.parent().unwrap().join("home")),
            Denied::HomeOrAncestor
        );
    }

    #[test]
    fn root_and_relative_paths_are_denied() {
        let f = fx();
        let root = if cfg!(windows) { "C:\\" } else { "/" };
        assert_eq!(denied(&f.guard, Path::new(root)), Denied::Root);
        assert_eq!(
            denied(&f.guard, Path::new("Downloads/big.iso")),
            Denied::NotAbsolute
        );
        assert_eq!(denied(&f.guard, Path::new("")), Denied::NotAbsolute);
    }

    #[test]
    fn traversal_is_denied() {
        let f = fx();
        // Built as text: on Windows, `join` would silently resolve the `..`.
        let sneaky = PathBuf::from(format!(
            "{}{s}Downloads{s}..{s}.ssh{s}id_ed25519",
            f.home.display(),
            s = std::path::MAIN_SEPARATOR
        ));
        assert_eq!(denied(&f.guard, &sneaky), Denied::BadComponent);
        // Even when `..` is resolved, the result is still protected.
        assert!(f.guard.check(&f.home.join(".ssh/id_ed25519")).is_err());
        let dotted = PathBuf::from(format!("{}/./Downloads/big.iso", f.home.display()));
        // `Path::components` drops interior `.`, so this resolves normally.
        let _ = f.guard.check(&dotted);
    }

    #[test]
    fn missing_paths_are_denied() {
        let f = fx();
        assert_eq!(denied(&f.guard, &f.home.join("nope.bin")), Denied::Missing);
        assert_eq!(
            denied(&f.guard, &f.home.join("nope/deeper.bin")),
            Denied::Missing
        );
    }

    #[test]
    fn system_locations_are_denied() {
        let f = fx();
        assert!(matches!(denied(&f.guard, &f.sys), Denied::System(_)));
        assert!(matches!(
            denied(&f.guard, &f.sys.join("bin/sh")),
            Denied::System(_)
        ));
        // an ancestor of a system folder is denied too
        assert!(matches!(
            denied(&f.guard, f.sys.parent().unwrap()),
            Denied::System(_) | Denied::HomeOrAncestor
        ));
    }

    #[test]
    fn credentials_are_denied() {
        let f = fx();
        assert!(matches!(
            denied(&f.guard, &f.home.join(".ssh")),
            Denied::Protected(_)
        ));
        assert!(matches!(
            denied(&f.guard, &f.home.join(".ssh/id_ed25519")),
            Denied::Protected(_)
        ));
        assert!(matches!(
            denied(&f.guard, &f.home.join(".gnupg")),
            Denied::Protected(_)
        ));
    }

    #[test]
    fn app_data_only_allows_inside_caches() {
        let f = fx();
        let g = &f.guard;
        ok(g, &f.home.join("Library/Caches/com.example"));
        ok(g, &f.home.join("Library/Caches/com.example/data"));
        ok(
            g,
            &f.home.join("Library/Application Support/Foo/Cache/blob"),
        );
        ok(
            g,
            &f.home.join(".config/google-chrome/Default/Code Cache/js"),
        );
        // the cache folders themselves, settings and the zones are protected
        for p in [
            "Library/Caches",
            "Library/Application Support",
            "Library/Application Support/Foo",
            "Library/Application Support/Foo/Cache",
            "Library/Application Support/Foo/settings",
            ".config",
            ".config/google-chrome/Default/Preferences.d",
        ] {
            let d = denied(g, &f.home.join(p));
            // `.config` is also an ancestor of protected credentials.
            assert!(
                matches!(d, Denied::AppData(_) | Denied::Protected(_)),
                "{p}: {d:?}"
            );
        }
        // ~/Library contains the keychains, so it is protected as their ancestor.
        for p in ["Library", "Library/Keychains"] {
            assert!(matches!(
                denied(g, &f.home.join(p)),
                Denied::Protected(_) | Denied::AppData(_)
            ));
        }
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_cannot_escape() {
        let f = fx();
        // A symlink in home pointing at the system folder: the link itself may
        // be trashed (it is just a link), but paths *through* it are resolved.
        let link = f.home.join("Downloads/sys-link");
        std::os::unix::fs::symlink(&f.sys, &link).unwrap();
        assert_eq!(f.guard.check(&link).unwrap(), link);
        assert!(matches!(
            denied(&f.guard, &link.join("bin/sh")),
            Denied::System(_)
        ));

        let ssh_link = f.home.join("Downloads/keys");
        std::os::unix::fs::symlink(f.home.join(".ssh"), &ssh_link).unwrap();
        assert!(matches!(
            denied(&f.guard, &ssh_link.join("id_ed25519")),
            Denied::Protected(_)
        ));

        // A symlinked parent folder that points into app data.
        let lib_link = f.home.join("lib-link");
        std::os::unix::fs::symlink(f.home.join("Library/Application Support"), &lib_link).unwrap();
        assert!(matches!(
            denied(&f.guard, &lib_link.join("Foo")),
            Denied::AppData(_)
        ));
    }

    #[test]
    fn real_system_paths_are_denied_on_this_machine() {
        // Only checks, never removes anything.
        let g = Guard::for_current_user();
        let candidates: &[&str] = if cfg!(windows) {
            &["C:\\Windows\\System32", "C:\\Program Files"]
        } else if cfg!(target_os = "macos") {
            &["/System/Library", "/usr/bin", "/Applications", "/Library"]
        } else {
            &["/usr/bin", "/etc", "/var/lib", "/bin", "/lib", "/sbin"]
        };
        for c in candidates {
            let p = Path::new(c);
            if p.exists() {
                assert!(g.check(p).is_err(), "{c} must be denied");
            }
        }
        if let Some(home) = dirs::home_dir() {
            assert!(g.check(&home).is_err());
            if home.join(".ssh").exists() {
                assert!(g.check(&home.join(".ssh")).is_err());
            }
        }
    }

    #[test]
    fn within_is_component_wise() {
        assert!(within(Path::new("/a/b/c"), Path::new("/a/b")));
        assert!(within(Path::new("/a/b"), Path::new("/a/b")));
        assert!(!within(Path::new("/a/bc"), Path::new("/a/b")));
        assert!(!within(Path::new("/a"), Path::new("/a/b")));
    }
}
