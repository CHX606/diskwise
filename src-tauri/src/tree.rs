//! In-memory scan result.
//!
//! The tree is stored as a flat arena where the children of every directory
//! are contiguous and sorted by size (largest first). The UI never gets the
//! whole arena — see `view.rs`.

use serde::Serialize;
use std::path::{Path, PathBuf};

pub type NodeId = u32;
pub const NO_PARENT: NodeId = u32::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Dir,
    Video,
    Image,
    Audio,
    Code,
    Archive,
    Document,
    App,
    Other,
}

/// File kinds in a fixed order, used to index per-kind byte counters.
pub const FILE_KINDS: [Kind; 8] = [
    Kind::Video,
    Kind::Image,
    Kind::Audio,
    Kind::Code,
    Kind::Archive,
    Kind::Document,
    Kind::App,
    Kind::Other,
];

impl Kind {
    fn index(self) -> usize {
        FILE_KINDS.iter().position(|k| *k == self).unwrap_or(7)
    }

    /// Classify a file by its extension.
    pub fn from_name(name: &str) -> Kind {
        let ext = match name.rsplit_once('.') {
            Some((stem, ext)) if !stem.is_empty() => ext.to_ascii_lowercase(),
            _ => return Kind::Other,
        };
        match ext.as_str() {
            "mp4" | "mkv" | "mov" | "avi" | "webm" | "m4v" | "wmv" | "flv" | "mpg" | "mpeg"
            | "3gp" | "mts" => Kind::Video,
            "jpg" | "jpeg" | "png" | "gif" | "webp" | "heic" | "heif" | "avif" | "bmp" | "tif"
            | "tiff" | "cr2" | "cr3" | "nef" | "arw" | "dng" | "psd" | "svg" => Kind::Image,
            "mp3" | "wav" | "flac" | "aac" | "m4a" | "ogg" | "opus" | "aiff" | "wma" => Kind::Audio,
            "rs" | "js" | "ts" | "tsx" | "jsx" | "py" | "go" | "java" | "kt" | "c" | "h"
            | "cpp" | "hpp" | "cc" | "cs" | "rb" | "php" | "swift" | "m" | "scala" | "sh"
            | "json" | "yaml" | "yml" | "toml" | "html" | "css" | "scss" | "svelte" | "vue"
            | "lua" | "sql" | "map" | "wasm" | "o" | "a" | "rlib" | "pyc" | "class" | "jar"
            | "d" | "rmeta" => Kind::Code,
            "zip" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "zst" | "7z" | "rar" | "iso" | "img"
            | "raw" | "dmg" | "vmdk" | "vdi" | "qcow2" | "pkg" | "deb" | "rpm" | "msi" | "apk"
            | "appimage" | "snap" => Kind::Archive,
            "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "odt" | "ods" | "odp"
            | "txt" | "md" | "rtf" | "epub" | "csv" | "pages" | "numbers" | "key" => Kind::Document,
            "exe" | "dll" | "so" | "dylib" | "app" | "bin" | "sys" => Kind::App,
            _ => Kind::Other,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Node {
    pub name: Box<str>,
    pub parent: NodeId,
    /// Bytes on disk, including all descendants.
    pub size: u64,
    /// Number of files in the subtree (1 for a file).
    pub items: u64,
    /// Newest modification time in the subtree (unix seconds).
    pub mtime: i64,
    /// Newest of access/modification time in the subtree (unix seconds).
    pub used: i64,
    pub kind: Kind,
    /// For folders: the file kind that takes the most bytes inside.
    pub dominant: Kind,
    pub first_child: u32,
    pub child_count: u32,
}

impl Node {
    pub fn is_dir(&self) -> bool {
        self.kind == Kind::Dir
    }
}

/// Nested form produced by the scanner, flattened into a `Tree` afterwards.
#[derive(Debug, Default)]
pub struct Entry {
    pub name: String,
    pub size: u64,
    pub items: u64,
    pub mtime: i64,
    pub used: i64,
    pub is_dir: bool,
    pub children: Vec<Entry>,
}

#[derive(Clone, Debug)]
pub struct Tree {
    pub root_path: PathBuf,
    pub nodes: Vec<Node>,
}

impl Tree {
    /// Flatten a nested scan result. Children end up contiguous and sorted by
    /// size, largest first.
    pub fn from_entry(root_path: PathBuf, root: Entry) -> Tree {
        let mut nodes: Vec<Node> = Vec::with_capacity(root.items as usize + 1);
        // Queue of (entry, index of its node in `nodes`).
        let mut queue: std::collections::VecDeque<(Entry, NodeId)> = Default::default();
        nodes.push(node_from(&root, NO_PARENT));
        queue.push_back((root, 0));
        while let Some((mut entry, id)) = queue.pop_front() {
            if entry.children.is_empty() {
                continue;
            }
            entry
                .children
                .sort_unstable_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
            let first = nodes.len() as u32;
            let count = entry.children.len() as u32;
            for child in entry.children {
                let child_id = nodes.len() as NodeId;
                nodes.push(node_from(&child, id));
                queue.push_back((child, child_id));
            }
            let n = &mut nodes[id as usize];
            n.first_child = first;
            n.child_count = count;
        }
        let mut tree = Tree { root_path, nodes };
        tree.compute_dominant_kinds();
        tree
    }

    /// Children always have larger ids than their parent (BFS order), so one
    /// reverse pass aggregates per-kind bytes bottom-up.
    fn compute_dominant_kinds(&mut self) {
        let n = self.nodes.len();
        let mut slot = vec![u32::MAX; n];
        let mut acc: Vec<[u64; 8]> = vec![];
        for (i, node) in self.nodes.iter().enumerate() {
            if node.is_dir() {
                slot[i] = acc.len() as u32;
                acc.push([0; 8]);
            }
        }
        for i in (1..n).rev() {
            let node = &self.nodes[i];
            let ps = slot[node.parent as usize] as usize;
            if node.is_dir() {
                let mine = acc[slot[i] as usize];
                for (k, v) in mine.iter().enumerate() {
                    acc[ps][k] += v;
                }
            } else {
                acc[ps][node.kind.index()] += node.size;
            }
        }
        for (i, node) in self.nodes.iter_mut().enumerate() {
            if node.is_dir() {
                let a = &acc[slot[i] as usize];
                let (best, bytes) = a
                    .iter()
                    .enumerate()
                    .max_by_key(|(_, v)| **v)
                    .map(|(k, v)| (k, *v))
                    .unwrap_or((7, 0));
                node.dominant = if bytes == 0 {
                    Kind::Other
                } else {
                    FILE_KINDS[best]
                };
            }
        }
    }

    pub fn root(&self) -> &Node {
        &self.nodes[0]
    }

    pub fn get(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(id as usize)
    }

    pub fn children(&self, id: NodeId) -> std::ops::Range<NodeId> {
        match self.get(id) {
            Some(n) => n.first_child..n.first_child + n.child_count,
            None => 0..0,
        }
    }

    /// Ids from the root down to `id` (inclusive).
    pub fn ancestry(&self, id: NodeId) -> Vec<NodeId> {
        let mut chain = vec![];
        let mut cur = id;
        while cur != NO_PARENT && (cur as usize) < self.nodes.len() {
            chain.push(cur);
            cur = self.nodes[cur as usize].parent;
        }
        chain.reverse();
        chain
    }

    pub fn path_of(&self, id: NodeId) -> PathBuf {
        let mut p = self.root_path.clone();
        for a in self.ancestry(id).into_iter().skip(1) {
            p.push(&*self.nodes[a as usize].name);
        }
        p
    }

    /// Account for an item that was moved to the Trash: its bytes leave every
    /// ancestor and it disappears from views.
    pub fn mark_removed(&mut self, id: NodeId) {
        let Some(n) = self.get(id) else { return };
        let (size, items) = (n.size, n.items);
        for a in self.ancestry(id) {
            let node = &mut self.nodes[a as usize];
            node.size = node.size.saturating_sub(size);
            node.items = node.items.saturating_sub(items);
        }
        let n = &mut self.nodes[id as usize];
        n.child_count = 0;
    }

    /// Find the node for an absolute path inside the scanned root.
    pub fn find(&self, path: &Path) -> Option<NodeId> {
        let rel = path.strip_prefix(&self.root_path).ok()?;
        let mut cur: NodeId = 0;
        for comp in rel.components() {
            let name = comp.as_os_str().to_string_lossy();
            cur = self
                .children(cur)
                .find(|&c| *self.nodes[c as usize].name == *name)?;
        }
        Some(cur)
    }
}

fn node_from(e: &Entry, parent: NodeId) -> Node {
    Node {
        name: e.name.clone().into_boxed_str(),
        parent,
        size: e.size,
        items: e.items,
        mtime: e.mtime,
        used: e.used,
        kind: if e.is_dir {
            Kind::Dir
        } else {
            Kind::from_name(&e.name)
        },
        dominant: Kind::Other,
        first_child: 0,
        child_count: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, size: u64) -> Entry {
        Entry {
            name: name.into(),
            size,
            items: 1,
            ..Default::default()
        }
    }

    fn dir(name: &str, children: Vec<Entry>) -> Entry {
        Entry {
            name: name.into(),
            size: children.iter().map(|c| c.size).sum(),
            items: children.iter().map(|c| c.items).sum(),
            is_dir: true,
            children,
            ..Default::default()
        }
    }

    #[test]
    fn kinds_from_extension() {
        assert_eq!(Kind::from_name("Movie.MKV"), Kind::Video);
        assert_eq!(Kind::from_name("photo.heic"), Kind::Image);
        assert_eq!(Kind::from_name("main.rs"), Kind::Code);
        assert_eq!(Kind::from_name("backup.tar"), Kind::Archive);
        assert_eq!(Kind::from_name("Docker.raw"), Kind::Archive);
        assert_eq!(Kind::from_name(".bashrc"), Kind::Other);
        assert_eq!(Kind::from_name("README"), Kind::Other);
    }

    #[test]
    fn flatten_sorts_children_and_resolves_paths() {
        let root = dir(
            "root",
            vec![
                file("small.txt", 10),
                dir("big", vec![file("a.mp4", 500), file("b.mp4", 200)]),
                file("mid.zip", 300),
            ],
        );
        let t = Tree::from_entry(PathBuf::from("/data"), root);
        assert_eq!(t.root().size, 1010);
        let names: Vec<_> = t.children(0).map(|c| &*t.nodes[c as usize].name).collect();
        assert_eq!(names, ["big", "mid.zip", "small.txt"]);

        let a = t.find(Path::new("/data/big/a.mp4")).expect("a.mp4 found");
        assert_eq!(t.nodes[a as usize].kind, Kind::Video);
        assert_eq!(t.path_of(a), PathBuf::from("/data/big/a.mp4"));
        assert_eq!(t.ancestry(a).len(), 3);
        assert!(t.find(Path::new("/data/nope")).is_none());
        assert!(t.find(Path::new("/elsewhere")).is_none());
        let big = t.find(Path::new("/data/big")).unwrap();
        let mut t2 = t.clone();
        t2.mark_removed(big);
        assert_eq!(t2.root().size, 310);
        assert_eq!(t2.root().items, 2);
        assert_eq!(t2.nodes[big as usize].size, 0);
        assert_eq!(t2.children(big).count(), 0);
        assert_eq!(t.nodes[big as usize].dominant, Kind::Video);
        assert_eq!(t.root().dominant, Kind::Video);
    }
}
