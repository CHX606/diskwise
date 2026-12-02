//! Pruned slices of the scan tree for the UI.
//!
//! A view is bounded no matter how big the disk is: entries smaller than
//! `min_fraction` of the view root are merged into one "N smaller items" node,
//! so at most `depth / min_fraction` nodes are ever sent over IPC.

use crate::tree::{Kind, NodeId, Tree};
use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewNode {
    /// `None` for aggregated "smaller items" nodes.
    pub id: Option<NodeId>,
    pub name: String,
    pub size: u64,
    pub items: u64,
    pub kind: Kind,
    /// Main file kind inside a folder (same as `kind` for files).
    pub dominant: Kind,
    pub mtime: i64,
    /// Number of entries merged into this node (aggregate nodes only).
    pub merged: u32,
    /// True when this directory has children that were not included because
    /// of the depth limit.
    pub truncated: bool,
    pub children: Vec<ViewNode>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Crumb {
    pub id: NodeId,
    pub name: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub root: ViewNode,
    pub path: String,
    pub crumbs: Vec<Crumb>,
    pub total_size: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct ViewOptions {
    pub depth: u8,
    pub min_fraction: f64,
    pub max_children: usize,
}

impl Default for ViewOptions {
    fn default() -> Self {
        ViewOptions {
            depth: 3,
            min_fraction: 0.0008,
            max_children: 300,
        }
    }
}

pub fn build_view(tree: &Tree, id: NodeId, opts: ViewOptions) -> Option<View> {
    let node = tree.get(id)?;
    let min_size = ((node.size as f64) * opts.min_fraction) as u64;
    let root = build_node(tree, id, opts.depth, min_size, opts.max_children);
    let crumbs = tree
        .ancestry(id)
        .into_iter()
        .map(|a| Crumb {
            id: a,
            name: tree.nodes[a as usize].name.to_string(),
        })
        .collect();
    Some(View {
        root,
        path: tree.path_of(id).display().to_string(),
        crumbs,
        total_size: tree.root().size,
    })
}

fn build_node(tree: &Tree, id: NodeId, depth: u8, min_size: u64, max_children: usize) -> ViewNode {
    let n = &tree.nodes[id as usize];
    let mut out = ViewNode {
        id: Some(id),
        name: n.name.to_string(),
        size: n.size,
        items: n.items,
        kind: n.kind,
        dominant: if n.is_dir() { n.dominant } else { n.kind },
        mtime: n.mtime,
        merged: 0,
        truncated: false,
        children: vec![],
    };
    if n.child_count == 0 {
        return out;
    }
    if depth == 0 {
        out.truncated = true;
        return out;
    }
    let mut rest_size = 0u64;
    let mut rest_items = 0u64;
    let mut rest_count = 0u32;
    // Children are sorted by size, so once one is too small all following are.
    for c in tree.children(id) {
        let child = &tree.nodes[c as usize];
        if child.size == 0 {
            continue;
        }
        if child.size >= min_size.max(1) && out.children.len() < max_children {
            out.children
                .push(build_node(tree, c, depth - 1, min_size, max_children));
        } else {
            rest_size += child.size;
            rest_items += child.items;
            rest_count += 1;
        }
    }
    // Removed items can leave siblings out of order.
    out.children.sort_by_key(|c| std::cmp::Reverse(c.size));
    if rest_count > 0 && rest_size > 0 {
        out.children.push(ViewNode {
            id: None,
            name: format!("{rest_count} smaller items"),
            size: rest_size,
            items: rest_items,
            kind: Kind::Other,
            dominant: Kind::Other,
            mtime: 0,
            merged: rest_count,
            truncated: false,
            children: vec![],
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::Entry;
    use std::path::PathBuf;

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

    fn count(v: &ViewNode) -> usize {
        1 + v.children.iter().map(count).sum::<usize>()
    }

    #[test]
    fn tiny_entries_are_merged() {
        let mut kids = vec![file("big.mkv", 1_000_000)];
        for i in 0..5000 {
            kids.push(file(&format!("t{i}.txt"), 1));
        }
        let t = Tree::from_entry(PathBuf::from("/r"), dir("r", kids));
        let v = build_view(&t, 0, ViewOptions::default()).unwrap();
        assert_eq!(v.root.children.len(), 2);
        let other = &v.root.children[1];
        assert_eq!(other.id, None);
        assert_eq!(other.merged, 5000);
        assert_eq!(other.size, 5000);
        assert_eq!(other.name, "5000 smaller items");
    }

    #[test]
    fn depth_limit_marks_truncated() {
        let deep = dir("a", vec![dir("b", vec![dir("c", vec![file("x.bin", 10)])])]);
        let t = Tree::from_entry(PathBuf::from("/r"), dir("r", vec![deep]));
        let v = build_view(
            &t,
            0,
            ViewOptions {
                depth: 2,
                ..Default::default()
            },
        )
        .unwrap();
        let b = &v.root.children[0].children[0];
        assert_eq!(b.name, "b");
        assert!(b.truncated);
        assert!(b.children.is_empty());
    }

    #[test]
    fn view_size_is_bounded_for_huge_trees() {
        // 1,000 dirs x 1,000 files = 1M nodes
        let dirs: Vec<Entry> = (0..1000)
            .map(|d| {
                dir(
                    &format!("d{d}"),
                    (0..1000)
                        .map(|f| file(&format!("f{f}"), (f % 97 + 1) as u64 * 1000))
                        .collect(),
                )
            })
            .collect();
        let t = Tree::from_entry(PathBuf::from("/r"), dir("r", dirs));
        assert_eq!(t.root().items, 1_000_000);
        let v = build_view(&t, 0, ViewOptions::default()).unwrap();
        let n = count(&v.root);
        assert!(n < 5_000, "view has {n} nodes");
        assert_eq!(v.root.size, t.root().size);
    }

    #[test]
    fn crumbs_and_path() {
        let t = Tree::from_entry(
            PathBuf::from("/r"),
            dir("r", vec![dir("a", vec![dir("b", vec![file("x", 1)])])]),
        );
        let b = t.find(std::path::Path::new("/r/a/b")).unwrap();
        let v = build_view(&t, b, ViewOptions::default()).unwrap();
        let names: Vec<_> = v.crumbs.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["r", "a", "b"]);
        assert_eq!(
            std::path::Path::new(&v.path),
            std::path::Path::new("/r/a/b")
        );
        assert!(build_view(&t, 999, ViewOptions::default()).is_none());
    }
}
