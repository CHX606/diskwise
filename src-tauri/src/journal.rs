//! Append-only log of every cleanup action (JSON lines).

use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub time: i64,
    /// "trash" or "dry-run"
    pub action: String,
    pub path: String,
    pub size: u64,
    pub ok: bool,
    pub error: Option<String>,
    /// Where the request came from: "clean", "explorer", "duplicates".
    pub source: String,
}

#[derive(Clone, Debug)]
pub struct Journal {
    path: PathBuf,
}

impl Journal {
    pub fn new(dir: &Path) -> Journal {
        Journal {
            path: dir.join("cleanup-journal.jsonl"),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn append(&self, entries: &[Entry]) -> std::io::Result<()> {
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        for e in entries {
            let line = serde_json::to_string(e).map_err(std::io::Error::other)?;
            writeln!(f, "{line}")?;
        }
        f.sync_data()
    }

    /// Newest first, at most `limit` entries. Corrupt lines are skipped.
    pub fn read(&self, limit: usize) -> Vec<Entry> {
        let Ok(f) = fs::File::open(&self.path) else {
            return vec![];
        };
        let mut all: Vec<Entry> = BufReader::new(f)
            .lines()
            .map_while(Result::ok)
            .filter_map(|l| serde_json::from_str(&l).ok())
            .collect();
        all.reverse();
        all.truncate(limit);
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str, ok: bool) -> Entry {
        Entry {
            time: 1,
            action: "trash".into(),
            path: path.into(),
            size: 10,
            ok,
            error: None,
            source: "clean".into(),
        }
    }

    #[test]
    fn appends_and_reads_newest_first() {
        let tmp = tempfile::tempdir().unwrap();
        let j = Journal::new(&tmp.path().join("nested"));
        assert!(j.read(10).is_empty());
        j.append(&[entry("/a", true), entry("/b", false)]).unwrap();
        j.append(&[entry("/c", true)]).unwrap();
        let got = j.read(10);
        assert_eq!(
            got.iter().map(|e| e.path.as_str()).collect::<Vec<_>>(),
            ["/c", "/b", "/a"]
        );
        assert_eq!(j.read(1).len(), 1);
    }

    #[test]
    fn skips_corrupt_lines() {
        let tmp = tempfile::tempdir().unwrap();
        let j = Journal::new(tmp.path());
        j.append(&[entry("/a", true)]).unwrap();
        std::fs::OpenOptions::new()
            .append(true)
            .open(j.path())
            .unwrap()
            .write_all(b"not json\n")
            .unwrap();
        assert_eq!(j.read(10).len(), 1);
    }
}
