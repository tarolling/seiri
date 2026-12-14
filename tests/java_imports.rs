//! End-to-end tests for which Java imports and type uses become graph edges.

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
    detect_project_languages(&files, &mut language_files).expect("project has Java files");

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

const SRC: &str = "src/main/java/com/example";

/// A file at `SRC/<relative>`.
fn src(relative: &str) -> String {
    format!("{SRC}/{relative}")
}

#[test]
fn single_type_import_is_an_edge() {
    let dir = project(&[
        (
            &src("App.java"),
            "package com.example;\nimport com.example.model.User;\nclass App { User user; }\n",
        ),
        (
            &src("model/User.java"),
            "package com.example.model;\npublic class User {}\n",
        ),
    ]);

    assert_eq!(
        edges(dir.path()),
        [format!("{SRC}/App.java -> {SRC}/model/User.java")]
    );
}

#[test]
fn same_package_class_used_without_an_import_is_an_edge() {
    let dir = project(&[
        (
            &src("App.java"),
            "package com.example;\nclass App { void run() { new Service().start(); } }\n",
        ),
        (
            &src("Service.java"),
            "package com.example;\nclass Service { void start() {} }\n",
        ),
    ]);

    assert_eq!(
        edges(dir.path()),
        [format!("{SRC}/App.java -> {SRC}/Service.java")]
    );
}

#[test]
fn wildcard_import_is_an_edge_only_to_the_classes_used() {
    let dir = project(&[
        (
            &src("App.java"),
            "package com.example;\nimport com.example.model.*;\nclass App { User user; }\n",
        ),
        (
            &src("model/User.java"),
            "package com.example.model;\npublic class User {}\n",
        ),
        (
            &src("model/Order.java"),
            "package com.example.model;\npublic class Order {}\n",
        ),
    ]);

    assert_eq!(
        edges(dir.path()),
        [format!("{SRC}/App.java -> {SRC}/model/User.java")]
    );
}

#[test]
fn static_import_is_an_edge_to_the_declaring_class() {
    let dir = project(&[
        (
            &src("App.java"),
            "package com.example;\n\
             import static com.example.util.Strings.join;\n\
             class App { String run() { return join(\"a\", \"b\"); } }\n",
        ),
        (
            &src("util/Strings.java"),
            "package com.example.util;\n\
             public class Strings { public static String join(String a, String b) { return a + b; } }\n",
        ),
    ]);

    assert_eq!(
        edges(dir.path()),
        [format!("{SRC}/App.java -> {SRC}/util/Strings.java")]
    );
}

#[test]
fn library_imports_are_not_edges() {
    let dir = project(&[(
        &src("App.java"),
        "package com.example;\n\
         import java.util.List;\n\
         import java.util.*;\n\
         class App { List<String> names = new ArrayList<>(); }\n",
    )]);

    assert!(edges(dir.path()).is_empty());
}

#[test]
fn explicit_import_wins_over_a_same_named_class_in_the_package() {
    let dir = project(&[
        (
            &src("App.java"),
            "package com.example;\nimport com.example.model.User;\nclass App { User user; }\n",
        ),
        (&src("User.java"), "package com.example;\nclass User {}\n"),
        (
            &src("model/User.java"),
            "package com.example.model;\npublic class User {}\n",
        ),
    ]);

    assert_eq!(
        edges(dir.path()),
        [format!("{SRC}/App.java -> {SRC}/model/User.java")]
    );
}

#[test]
fn test_class_is_an_edge_to_the_main_class_it_tests() {
    let dir = project(&[
        (&src("App.java"), "package com.example;\nclass App {}\n"),
        (
            "src/test/java/com/example/AppTest.java",
            "package com.example;\nclass AppTest { App app = new App(); }\n",
        ),
    ]);

    assert_eq!(
        edges(dir.path()),
        [format!(
            "src/test/java/com/example/AppTest.java -> {SRC}/App.java"
        )]
    );
}
