use std::path::{Component, Path, PathBuf};

/// A directory tree of the graph's files, relative to their common ancestor directory.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FileTree {
    /// Name of the common ancestor directory, or empty if there is none.
    pub root_name: String,
    /// Top-level entries: directories first, then files, each sorted case-insensitively.
    pub entries: Vec<TreeEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeEntry {
    Dir(DirEntry),
    File(FileEntry),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirEntry {
    /// Display name; chains of single-child directories are joined with `/`.
    pub name: String,
    /// Path relative to the tree root, joined with `/`.
    pub rel_path: String,
    pub children: Vec<TreeEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    pub name: String,
    /// Path relative to the tree root, joined with `/`.
    pub rel_path: String,
    /// Index of the file in the slice the tree was built from.
    pub node_index: usize,
}

impl FileTree {
    /// Builds a tree from file paths; each file's `node_index` is its position in `paths`.
    ///
    /// The tree is rooted at `root` when every path lies under it, otherwise at the
    /// deepest directory shared by all paths.
    pub fn from_paths(paths: &[PathBuf], root: Option<&Path>) -> Self {
        let ancestor = match root {
            Some(root) if paths.iter().all(|path| path.starts_with(root)) => {
                root.components().collect()
            }
            _ => common_parent(paths),
        };
        let root_name = ancestor
            .iter()
            .rev()
            .find_map(|component| match component {
                Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
                _ => None,
            })
            .unwrap_or_default();

        let mut builder = DirBuilder::default();
        for (node_index, path) in paths.iter().enumerate() {
            let parts: Vec<String> = path
                .components()
                .skip(ancestor.len())
                .map(|component| component.as_os_str().to_string_lossy().into_owned())
                .collect();
            builder.insert(&parts, node_index);
        }

        FileTree {
            root_name,
            entries: builder.into_entries(""),
        }
    }

    /// Returns the subtree of files whose relative path contains `query`, ignoring case.
    pub fn filter(&self, query: &str) -> FileTree {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return self.clone();
        }

        let mut builder = DirBuilder::default();
        let mut stack: Vec<&TreeEntry> = self.entries.iter().collect();
        while let Some(entry) = stack.pop() {
            match entry {
                TreeEntry::Dir(dir) => stack.extend(&dir.children),
                TreeEntry::File(file) if file.rel_path.to_lowercase().contains(&query) => {
                    let parts: Vec<String> = file.rel_path.split('/').map(String::from).collect();
                    builder.insert(&parts, file.node_index);
                }
                TreeEntry::File(_) => {}
            }
        }

        FileTree {
            root_name: self.root_name.clone(),
            entries: builder.into_entries(""),
        }
    }

    /// Number of files in the tree.
    pub fn file_count(&self) -> usize {
        fn count(entries: &[TreeEntry]) -> usize {
            entries
                .iter()
                .map(|entry| match entry {
                    TreeEntry::Dir(dir) => count(&dir.children),
                    TreeEntry::File(_) => 1,
                })
                .sum()
        }
        count(&self.entries)
    }
}

/// Longest run of leading components shared by the parent directories of all `paths`.
fn common_parent(paths: &[PathBuf]) -> Vec<Component<'_>> {
    let mut parents = paths
        .iter()
        .map(|path| path.parent().unwrap_or(Path::new("")).components());
    let Some(first) = parents.next() else {
        return Vec::new();
    };
    let mut prefix: Vec<Component<'_>> = first.collect();
    for parent in parents {
        let shared = prefix
            .iter()
            .zip(parent)
            .take_while(|(a, b)| *a == b)
            .count();
        prefix.truncate(shared);
    }
    prefix
}

/// Mutable directory node used while building a [`FileTree`].
#[derive(Default)]
struct DirBuilder {
    dirs: Vec<(String, DirBuilder)>,
    files: Vec<(String, usize)>,
}

impl DirBuilder {
    fn insert(&mut self, parts: &[String], node_index: usize) {
        match parts {
            [] => {}
            [file] => self.files.push((file.clone(), node_index)),
            [dir, rest @ ..] => {
                let position = match self.dirs.iter().position(|(name, _)| name == dir) {
                    Some(position) => position,
                    None => {
                        self.dirs.push((dir.clone(), DirBuilder::default()));
                        self.dirs.len() - 1
                    }
                };
                self.dirs[position].1.insert(rest, node_index);
            }
        }
    }

    fn into_entries(mut self, parent_rel: &str) -> Vec<TreeEntry> {
        let sort_key = |name: &str| (name.to_lowercase(), name.to_owned());
        self.dirs.sort_by_cached_key(|(name, _)| sort_key(name));
        self.files.sort_by_cached_key(|(name, _)| sort_key(name));

        let mut entries = Vec::with_capacity(self.dirs.len() + self.files.len());
        for (mut name, mut dir) in self.dirs {
            // Compact folders: fold a directory holding only one directory into its child.
            while dir.files.is_empty() && dir.dirs.len() == 1 {
                let (child_name, child) = dir.dirs.pop().expect("exactly one child directory");
                name = format!("{name}/{child_name}");
                dir = child;
            }
            let rel_path = join_rel(parent_rel, &name);
            entries.push(TreeEntry::Dir(DirEntry {
                children: dir.into_entries(&rel_path),
                name,
                rel_path,
            }));
        }
        for (name, node_index) in self.files {
            entries.push(TreeEntry::File(FileEntry {
                rel_path: join_rel(parent_rel, &name),
                name,
                node_index,
            }));
        }
        entries
    }
}

fn join_rel(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_owned()
    } else {
        format!("{parent}/{name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(paths: &[&str]) -> FileTree {
        let paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
        FileTree::from_paths(&paths, None)
    }

    fn tree_under(root: &str, paths: &[&str]) -> FileTree {
        let paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
        FileTree::from_paths(&paths, Some(Path::new(root)))
    }

    /// Renders the tree as indented lines, `name/` for directories and `name#index` for files.
    fn outline(tree: &FileTree) -> Vec<String> {
        fn walk(entries: &[TreeEntry], depth: usize, out: &mut Vec<String>) {
            for entry in entries {
                let indent = "  ".repeat(depth);
                match entry {
                    TreeEntry::Dir(dir) => {
                        out.push(format!("{indent}{}/", dir.name));
                        walk(&dir.children, depth + 1, out);
                    }
                    TreeEntry::File(file) => {
                        out.push(format!("{indent}{}#{}", file.name, file.node_index));
                    }
                }
            }
        }
        let mut out = Vec::new();
        walk(&tree.entries, 0, &mut out);
        out
    }

    #[test]
    fn strips_common_ancestor_and_names_root_after_it() {
        let t = tree(&["/home/me/proj/src/main.rs", "/home/me/proj/build.rs"]);

        assert_eq!(t.root_name, "proj");
        assert_eq!(outline(&t), ["src/", "  main.rs#0", "build.rs#1"]);
    }

    #[test]
    fn roots_tree_at_given_root_even_when_all_files_share_a_subdirectory() {
        let t = tree_under("/w/proj", &["/w/proj/src/a.rs", "/w/proj/src/b.rs"]);

        assert_eq!(t.root_name, "proj");
        assert_eq!(outline(&t), ["src/", "  a.rs#0", "  b.rs#1"]);
    }

    #[test]
    fn falls_back_to_common_parent_when_a_path_is_outside_root() {
        let t = tree_under("/w/proj", &["/w/proj/src/a.rs", "/w/other/b.rs"]);

        assert_eq!(t.root_name, "w");
        assert_eq!(outline(&t), ["other/", "  b.rs#1", "proj/src/", "  a.rs#0"]);
    }

    #[test]
    fn lists_directories_before_files_sorted_case_insensitively() {
        let t = tree(&[
            "p/zeta.rs",
            "p/Alpha.rs",
            "p/beta/x.rs",
            "p/Gamma/y.rs",
            "p/delta.rs",
        ]);

        assert_eq!(
            outline(&t),
            [
                "beta/",
                "  x.rs#2",
                "Gamma/",
                "  y.rs#3",
                "Alpha.rs#1",
                "delta.rs#4",
                "zeta.rs#0",
            ]
        );
    }

    #[test]
    fn compacts_chains_of_single_child_directories() {
        let t = tree_under(
            "p",
            &[
                "p/src/core/resolvers/rust.rs",
                "p/src/core/resolvers/cpp.rs",
                "p/src/main.rs",
            ],
        );

        assert_eq!(
            outline(&t),
            [
                "src/",
                "  core/resolvers/",
                "    cpp.rs#1",
                "    rust.rs#0",
                "  main.rs#2",
            ]
        );
        let TreeEntry::Dir(src) = &t.entries[0] else {
            panic!("expected a directory");
        };
        let TreeEntry::Dir(resolvers) = &src.children[0] else {
            panic!("expected a directory");
        };
        assert_eq!(resolvers.rel_path, "src/core/resolvers");
    }

    #[test]
    fn records_relative_paths_for_files() {
        let t = tree(&["p/src/a.rs", "p/b.rs"]);

        let TreeEntry::Dir(src) = &t.entries[0] else {
            panic!("expected a directory");
        };
        let TreeEntry::File(a) = &src.children[0] else {
            panic!("expected a file");
        };
        assert_eq!(a.rel_path, "src/a.rs");
    }

    #[test]
    fn single_file_sits_at_top_level_under_its_parent() {
        let t = tree(&["/repo/lib.rs"]);

        assert_eq!(t.root_name, "repo");
        assert_eq!(outline(&t), ["lib.rs#0"]);
    }

    #[test]
    fn empty_input_gives_empty_tree() {
        let t = tree(&[]);

        assert!(t.entries.is_empty());
        assert_eq!(t.file_count(), 0);
    }

    #[test]
    fn relative_paths_without_shared_ancestor_have_empty_root_name() {
        let t = tree(&["a.rs", "b/c.rs"]);

        assert_eq!(t.root_name, "");
        assert_eq!(outline(&t), ["b/", "  c.rs#1", "a.rs#0"]);
    }

    #[test]
    fn file_count_counts_nested_files() {
        let t = tree(&["p/a.rs", "p/x/b.rs", "p/x/y/c.rs"]);

        assert_eq!(t.file_count(), 3);
    }

    #[test]
    fn filter_keeps_matching_files_and_their_ancestors() {
        let t = tree_under(
            "p",
            &["p/src/gui/camera.rs", "p/src/gui/theme.rs", "p/src/lib.rs"],
        );

        let filtered = t.filter("CAM");

        assert_eq!(outline(&filtered), ["src/gui/", "  camera.rs#0"]);
        assert_eq!(filtered.root_name, "p");
    }

    #[test]
    fn filter_matches_directory_names_in_the_path() {
        let t = tree(&["p/src/gui/camera.rs", "p/src/lib.rs", "p/main.rs"]);

        let filtered = t.filter("gui/");

        assert_eq!(filtered.file_count(), 1);
    }

    #[test]
    fn filter_with_empty_query_returns_whole_tree() {
        let t = tree(&["p/a.rs", "p/x/b.rs"]);

        assert_eq!(t.filter(""), t);
        assert_eq!(t.filter("   "), t);
    }

    #[test]
    fn filter_without_matches_is_empty() {
        let t = tree(&["p/a.rs", "p/x/b.rs"]);

        assert!(t.filter("nope").entries.is_empty());
    }
}
