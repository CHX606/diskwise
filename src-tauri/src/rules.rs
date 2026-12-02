//! Cleanup rules, loaded from `rules/cleanup.toml` (embedded at build time).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const RULES_TOML: &str = include_str!("../rules/cleanup.toml");

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Risk {
    Safe,
    Review,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    Contents,
    #[serde(rename = "self")]
    Itself,
    OlderThan,
    StaleDirs,
    LargeUnused,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub id: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub risk: Risk,
    #[serde(default)]
    pub os: Vec<String>,
    #[serde(default)]
    pub info_only: bool,
    pub mode: Mode,
    #[serde(default)]
    pub paths: Vec<String>,
    pub name_match: Option<String>,
    pub days: Option<u32>,
    pub min_size_mb: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct RulesFile {
    rule: Vec<Rule>,
}

pub const CATEGORIES: &[&str] = &["System", "Browsers", "Developer", "Files"];

pub fn current_os() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(windows) {
        "windows"
    } else {
        "linux"
    }
}

impl Rule {
    pub fn applies_to(&self, os: &str) -> bool {
        self.os.is_empty() || self.os.iter().any(|o| o == os)
    }
}

pub fn parse(toml_src: &str) -> Result<Vec<Rule>, String> {
    let file: RulesFile = toml::from_str(toml_src).map_err(|e| e.to_string())?;
    validate(&file.rule)?;
    Ok(file.rule)
}

pub fn builtin() -> Vec<Rule> {
    parse(RULES_TOML).expect("rules/cleanup.toml is validated by tests")
}

fn validate(rules: &[Rule]) -> Result<(), String> {
    let mut ids = std::collections::HashSet::new();
    for r in rules {
        let err = |m: &str| Err(format!("rule {}: {m}", r.id));
        if !ids.insert(r.id.as_str()) {
            return err("duplicate id");
        }
        if !r.id.contains('.') || r.id.contains(' ') {
            return err("id must look like category.name");
        }
        if !CATEGORIES.contains(&r.category.as_str()) {
            return err("unknown category");
        }
        if r.description.trim().is_empty() || r.name.trim().is_empty() {
            return err("name and description are required");
        }
        for o in &r.os {
            if !["macos", "linux", "windows"].contains(&o.as_str()) {
                return err("os must be macos, linux or windows");
            }
        }
        let needs_paths = matches!(r.mode, Mode::Contents | Mode::Itself | Mode::OlderThan);
        if needs_paths && r.paths.is_empty() {
            return err("this mode needs paths");
        }
        if !needs_paths && !r.paths.is_empty() {
            return err("this mode works on the last scan and takes no paths");
        }
        if matches!(
            r.mode,
            Mode::OlderThan | Mode::StaleDirs | Mode::LargeUnused
        ) && r.days.is_none()
        {
            return err("this mode needs days");
        }
        if r.mode == Mode::StaleDirs && r.name_match.is_none() {
            return err("stale-dirs needs name_match");
        }
        if r.mode == Mode::LargeUnused && r.min_size_mb.is_none() {
            return err("large-unused needs min_size_mb");
        }
        if r.risk == Risk::Review && !r.info_only && r.category != "Files" {
            // Review rules are the user's own files; keep them in one place.
            return err("review rules belong in the Files category");
        }
        for p in &r.paths {
            if p.contains("..") {
                return err("paths must not contain ..");
            }
            let ok_start = p.starts_with('~') || p.starts_with('{');
            if !ok_start {
                return err("paths must start with ~ or a {token}");
            }
        }
    }
    Ok(())
}

/// Folders that path templates can refer to.
#[derive(Clone, Debug, Default)]
pub struct Env {
    pub home: PathBuf,
    pub cache: Option<PathBuf>,
    pub local_data: Option<PathBuf>,
    pub data: Option<PathBuf>,
    pub config: Option<PathBuf>,
    pub downloads: Option<PathBuf>,
}

impl Env {
    pub fn current() -> Env {
        let home = dirs::home_dir().unwrap_or_default();
        // Linux only reports a Downloads folder when xdg-user-dirs is set up.
        let downloads = dirs::download_dir().or_else(|| {
            let d = home.join("Downloads");
            d.is_dir().then_some(d)
        });
        Env {
            cache: dirs::cache_dir(),
            local_data: dirs::data_local_dir(),
            data: dirs::data_dir(),
            config: dirs::config_dir(),
            downloads,
            home,
        }
    }

    /// Resolve a template to a base path and the remaining segments (which
    /// may contain `*`). `None` when the token is not available on this OS.
    fn base(&self, template: &str) -> Option<(PathBuf, Vec<String>)> {
        let (head, rest) = match template.find('/') {
            Some(i) => (&template[..i], &template[i + 1..]),
            None => (template, ""),
        };
        let base = match head {
            "~" => Some(self.home.clone()),
            "{cache}" => self.cache.clone(),
            "{local_data}" => self.local_data.clone(),
            "{data}" => self.data.clone(),
            "{config}" => self.config.clone(),
            "{downloads}" => self.downloads.clone(),
            _ => None,
        }?;
        if base.as_os_str().is_empty() {
            return None;
        }
        let segs = rest
            .split('/')
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect();
        Some((base, segs))
    }

    /// Expand a template into the existing paths it matches.
    pub fn expand(&self, template: &str) -> Vec<PathBuf> {
        let Some((base, segs)) = self.base(template) else {
            return vec![];
        };
        let mut cur = vec![base];
        for seg in segs {
            let mut next = vec![];
            for p in &cur {
                if seg == "*" {
                    if let Ok(rd) = std::fs::read_dir(p) {
                        for e in rd.flatten() {
                            if e.file_type().is_ok_and(|t| t.is_dir()) {
                                next.push(e.path());
                            }
                        }
                    }
                } else {
                    next.push(p.join(&seg));
                }
            }
            cur = next;
        }
        cur.retain(|p| std::fs::symlink_metadata(p).is_ok());
        cur.sort();
        cur.dedup();
        cur
    }
}

pub fn expand_all(rule: &Rule, env: &Env) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = rule.paths.iter().flat_map(|t| env.expand(t)).collect();
    v.sort();
    v.dedup();
    v
}

/// True when the path looks like it belongs to `rule` (used for overlap checks).
pub fn is_under(path: &Path, roots: &[PathBuf]) -> bool {
    roots.iter().any(|r| crate::safety::within(path, r))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn builtin_rules_parse_and_validate() {
        let rules = builtin();
        assert!(rules.len() >= 15);
        assert!(rules.iter().any(|r| r.id == "dev.stale-node-modules"));
        // Everything that is pre-selected must be a re-creatable cache.
        for r in &rules {
            if r.risk == Risk::Safe && !r.info_only {
                assert_ne!(r.category, "Files", "{} is safe but in Files", r.id);
            }
        }
    }

    #[test]
    fn validation_catches_mistakes() {
        let bad = r#"
            [[rule]]
            id = "x.y"
            name = "X"
            category = "Nope"
            description = "d"
            risk = "safe"
            mode = "contents"
            paths = ["~/x"]
        "#;
        assert!(parse(bad).unwrap_err().contains("unknown category"));
        let traversal = bad.replace("Nope", "System").replace("~/x", "~/../etc");
        assert!(parse(&traversal).unwrap_err().contains(".."));
        let absolute = bad.replace("Nope", "System").replace("~/x", "/etc");
        assert!(parse(&absolute).unwrap_err().contains("must start"));
        let unknown_field = bad.replace("Nope", "System") + "\nfoo = 1\n";
        assert!(parse(&unknown_field).is_err());
    }

    #[test]
    fn expands_tokens_and_globs() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().to_path_buf();
        for p in [
            "Chrome/Default/Code Cache",
            "Chrome/Profile 1/Code Cache",
            "Chrome/Other",
        ] {
            fs::create_dir_all(home.join(p)).unwrap();
        }
        let env = Env {
            home: home.clone(),
            cache: Some(home.join("cache-dir")),
            ..Default::default()
        };
        let got = env.expand("~/Chrome/*/Code Cache");
        assert_eq!(got.len(), 2);
        assert!(env.expand("{cache}/nothing").is_empty());
        assert!(
            env.expand("{config}/x").is_empty(),
            "missing token expands to nothing"
        );
    }
}
