//! End-to-end tests for which Python imports become graph edges.

use seiri_cli::core::resolvers::GraphBuilder;
use seiri_cli::discovery::{WalkOptions, detect_project_languages, walk_directory};
use seiri_cli::parsers::parse_all_parallel;
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use tempfile::TempDir;

/// Creates `files` (relative path, contents) under a new temporary project.
fn project(files: &[(&str, &str)]) -> TempDir {
    let dir = TempDir::new().unwrap();
    for (path, contents) in files {
        let path = dir.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }
    dir
}

/// Runs discovery, parsing, and resolution, as `seiri export` does, and returns the
/// edges as sorted `from -> to` pairs of relative, `/`-separated paths.
fn edges(project: &Path) -> Vec<String> {
    let root = dunce::canonicalize(project).unwrap();
    let mut language_files = HashMap::new();
    let files = walk_directory(&root, WalkOptions::new());
    detect_project_languages(&files, &mut language_files).expect("project has Python files");

    let outcome = parse_all_parallel(&language_files, || {});
    assert!(outcome.failed().is_empty(), "{:?}", outcome.failed());
    let graph_nodes = GraphBuilder::new().build_graph_edges(&outcome.into_nodes(), &root);

    let relative = |path: &Path| {
        let path = path.strip_prefix(&root).unwrap().to_string_lossy();
        path.replace('\\', "/")
    };
    let mut edges: Vec<String> = graph_nodes
        .iter()
        .flat_map(|node| {
            let from = relative(node.data().file());
            node.edges()
                .iter()
                .map(move |to| format!("{from} -> {}", relative(to)))
                .collect::<Vec<_>>()
        })
        .collect();
    edges.sort();
    edges
}

#[test]
fn folder_without_init_imported_from_the_root_is_an_edge() {
    let dir = project(&[("main.py", "import pkg.helpers\n"), ("pkg/helpers.py", "")]);

    assert_eq!(edges(dir.path()), ["main.py -> pkg/helpers.py"]);
}

#[test]
fn package_importing_a_root_module_is_an_edge() {
    let dir = project(&[
        ("main.py", ""),
        ("pkg/__init__.py", ""),
        ("pkg/helpers.py", "import main\n"),
    ]);

    assert_eq!(edges(dir.path()), ["pkg/helpers.py -> main.py"]);
}

#[test]
fn package_with_init_imported_from_the_root_is_an_edge() {
    let dir = project(&[
        ("main.py", "import pkg.helpers\n"),
        ("pkg/__init__.py", ""),
        ("pkg/helpers.py", ""),
    ]);

    assert_eq!(edges(dir.path()), ["main.py -> pkg/helpers.py"]);
}

#[test]
fn library_import_matching_one_local_segment_is_not_an_edge() {
    let dir = project(&[
        ("tools/run.py", "import json.decoder\n"),
        ("tools/decoder.py", ""),
    ]);

    assert!(edges(dir.path()).is_empty());
}
