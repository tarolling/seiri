//! Golden-file tests for the JSON graph report.
//!
//! Set `SEIRI_UPDATE_GOLDEN=1` to rewrite the expected file after an intended change.

use seiri_cli::core::resolvers::GraphBuilder;
use seiri_cli::discovery::{WalkOptions, detect_project_languages, walk_directory};
use seiri_cli::parsers::parse_all_parallel;
use seiri_cli::report::GraphReport;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// Runs discovery, parsing, resolution, and reporting on `project`, as `seiri export` does.
fn report_json(project: &Path) -> String {
    let root = dunce::canonicalize(project).unwrap();
    let mut language_files = HashMap::new();
    let files = walk_directory(&root, WalkOptions::new());
    detect_project_languages(&files, &mut language_files).expect("fixture has supported files");

    let outcome = parse_all_parallel(&language_files, || {});
    assert!(outcome.failed().is_empty(), "{:?}", outcome.failed());
    let graph_nodes = GraphBuilder::new().build_graph_edges(&outcome.into_nodes(), &root);

    GraphReport::build(&graph_nodes, &root).to_json()
}

#[test]
fn json_report_matches_the_golden_file() {
    let actual = report_json(&fixtures().join("small_project"));
    let golden = fixtures().join("small_project.expected.json");

    if std::env::var_os("SEIRI_UPDATE_GOLDEN").is_some() {
        fs::write(&golden, &actual).unwrap();
    }
    let expected = fs::read_to_string(&golden)
        .expect("golden file missing; run with SEIRI_UPDATE_GOLDEN=1 to create it")
        .replace("\r\n", "\n");

    assert_eq!(
        actual, expected,
        "JSON report changed; if intended, rerun with SEIRI_UPDATE_GOLDEN=1"
    );
}

#[test]
fn json_report_is_deterministic() {
    let project = fixtures().join("small_project");
    let first = report_json(&project);

    for _ in 0..5 {
        assert_eq!(report_json(&project), first);
    }
}
