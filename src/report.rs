//! Machine-readable summary of a project's dependency graph and its analysis.

use crate::analysis::{self, GraphAnalysis};
use crate::core::defs::GraphNode;
use petgraph::graph::NodeIndex;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Version of the JSON layout written by [`GraphReport::to_json`].
pub const SCHEMA_VERSION: u32 = 1;

/// A project's files, dependency edges, cycles, and modularity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GraphReport {
    pub schema_version: u32,
    pub nodes: Vec<ReportNode>,
    pub edges: Vec<ReportEdge>,
    /// Strongly connected components with more than one file.
    pub cycles: Vec<Vec<String>>,
    pub community_count: usize,
    pub modularity: Modularity,
}

/// One file in the graph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportNode {
    /// Path relative to the project root, with `/` separators.
    pub path: String,
    pub language: String,
    pub loc: u32,
    /// Normalized betweenness centrality, from 0 to 1.
    pub betweenness: f64,
    /// Louvain community id.
    pub community: usize,
}

/// An import from one file to another.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ReportEdge {
    pub from: String,
    pub to: String,
}

/// Newman–Girvan modularity of two partitions of the graph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Modularity {
    /// Modularity of the Louvain communities.
    pub louvain: f64,
    /// Modularity of one community per parent directory.
    pub directory: f64,
}

impl GraphReport {
    /// Analyzes `graph_nodes` and summarizes them, with paths relative to `project_root`.
    ///
    /// When `project_root` is a file, paths are relative to its parent directory.
    pub fn build(graph_nodes: &[GraphNode], project_root: &Path) -> Self {
        let base = if project_root.is_file() {
            project_root.parent().unwrap_or(project_root)
        } else {
            project_root
        };
        let paths: Vec<String> = graph_nodes
            .iter()
            .map(|node| relative_path(node.data().file(), base))
            .collect();

        let graph = analysis::build_dependency_graph(graph_nodes);
        let graph_analysis = GraphAnalysis::analyze_graph(&graph);
        let directories = analysis::partition_by_parent_dir(
            graph_nodes.iter().map(|node| node.data().file().as_path()),
        );

        let nodes = graph_nodes
            .iter()
            .zip(&paths)
            .enumerate()
            .map(|(i, (node, path))| {
                let index = NodeIndex::new(i);
                ReportNode {
                    path: path.clone(),
                    language: node.data().language().to_string().to_owned(),
                    loc: node.data().loc(),
                    betweenness: round_metric(
                        graph_analysis
                            .get_betweenness_centrality(index)
                            .unwrap_or(0.0),
                    ),
                    community: graph_analysis.get_community(index).unwrap_or(0),
                }
            })
            .collect();

        let mut edges: Vec<ReportEdge> = graph
            .edge_indices()
            .filter_map(|edge| graph.edge_endpoints(edge))
            .map(|(from, to)| ReportEdge {
                from: paths[from.index()].clone(),
                to: paths[to.index()].clone(),
            })
            .collect();
        edges.sort();
        edges.dedup();

        // `sccs_by_size` is a HashMap, so sort members and cycles for a stable order.
        let mut cycles: Vec<Vec<String>> = graph_analysis
            .sccs_by_size
            .iter()
            .filter(|(size, _)| **size > 1)
            .flat_map(|(_, components)| components)
            .map(|component| {
                let mut members: Vec<String> = component
                    .iter()
                    .map(|index| paths[index.index()].clone())
                    .collect();
                members.sort();
                members
            })
            .collect();
        cycles.sort();

        Self {
            schema_version: SCHEMA_VERSION,
            nodes,
            edges,
            cycles,
            community_count: graph_analysis.community_count,
            modularity: Modularity {
                louvain: round_metric(graph_analysis.modularity),
                directory: round_metric(analysis::modularity(&graph, &directories)),
            },
        }
    }

    /// Serializes the report as pretty-printed JSON ending in a newline.
    pub fn to_json(&self) -> String {
        let mut json =
            serde_json::to_string_pretty(self).expect("a graph report always serializes");
        json.push('\n');
        json
    }

    /// Parses a report, rejecting one written with a different schema version.
    pub fn from_json(json: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Header {
            schema_version: u32,
        }

        let invalid = |e: serde_json::Error| format!("Invalid graph report: {e}");
        let header: Header = serde_json::from_str(json).map_err(invalid)?;
        if header.schema_version != SCHEMA_VERSION {
            return Err(format!(
                "Unsupported graph report schema version {} (this seiri writes version {SCHEMA_VERSION}); export the report again",
                header.schema_version
            ));
        }
        serde_json::from_str(json).map_err(invalid)
    }
}

/// `path` relative to `base`, joined with `/` on every platform.
fn relative_path(path: &Path, base: &Path) -> String {
    match path.strip_prefix(base) {
        Ok(relative) => relative
            .components()
            .map(|component| component.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/"),
        Err(_) => path.to_string_lossy().replace('\\', "/"),
    }
}

/// Rounds to six decimal places, so reports compare equal across platforms.
pub(crate) fn round_metric(value: f64) -> f64 {
    let rounded = (value * 1e6).round() / 1e6;
    // Normalize -0.0, which would otherwise serialize as "-0.0".
    if rounded == 0.0 { 0.0 } else { rounded }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::defs::{FileNode, Language};
    use std::path::PathBuf;

    fn root() -> PathBuf {
        PathBuf::from("project")
    }

    fn file(relative: &str) -> PathBuf {
        relative
            .split('/')
            .fold(root(), |path, part| path.join(part))
    }

    fn make_node(path: &str, loc: u32, deps: &[&str]) -> GraphNode {
        let file_node = FileNode::new(
            file(path),
            loc,
            Language::Python,
            Default::default(),
            Default::default(),
            Default::default(),
            Default::default(),
        );
        GraphNode::new(file_node, deps.iter().map(|dep| file(dep)).collect())
    }

    fn paths(report: &GraphReport) -> Vec<&str> {
        report.nodes.iter().map(|node| node.path.as_str()).collect()
    }

    fn edge(from: &str, to: &str) -> ReportEdge {
        ReportEdge {
            from: from.into(),
            to: to.into(),
        }
    }

    #[test]
    fn node_paths_are_relative_with_forward_slashes() {
        let nodes = [make_node("b.py", 3, &[]), make_node("pkg/sub/a.py", 7, &[])];

        let report = GraphReport::build(&nodes, &root());

        assert_eq!(paths(&report), ["b.py", "pkg/sub/a.py"]);
        assert_eq!(report.nodes[1].language, "Python");
        assert_eq!(report.nodes[1].loc, 7);
    }

    #[test]
    fn edges_are_sorted_and_skip_files_outside_the_graph() {
        let nodes = [
            make_node("c.py", 1, &["a.py"]),
            make_node("a.py", 1, &["b.py", "missing.py"]),
            make_node("b.py", 1, &[]),
        ];

        let report = GraphReport::build(&nodes, &root());

        assert_eq!(
            report.edges,
            [edge("a.py", "b.py"), edge("c.py", "a.py")],
            "edges should be sorted by source, then target"
        );
    }

    #[test]
    fn cycles_list_only_components_with_several_files() {
        let nodes = [
            make_node("z.py", 1, &["y.py"]),
            make_node("y.py", 1, &["z.py"]),
            make_node("self.py", 1, &["self.py"]),
            make_node("b.py", 1, &["a.py"]),
            make_node("a.py", 1, &["c.py"]),
            make_node("c.py", 1, &["b.py"]),
            make_node("lone.py", 1, &[]),
        ];

        let report = GraphReport::build(&nodes, &root());

        assert_eq!(
            report.cycles,
            [vec!["a.py", "b.py", "c.py"], vec!["y.py", "z.py"]]
        );
    }

    #[test]
    fn metrics_come_from_graph_analysis() {
        let nodes = [
            make_node("a.py", 1, &["b.py"]),
            make_node("b.py", 1, &["c.py"]),
            make_node("c.py", 1, &[]),
            make_node("pkg/d.py", 1, &["pkg/e.py"]),
            make_node("pkg/e.py", 1, &[]),
        ];
        let graph = analysis::build_dependency_graph(&nodes);
        let expected = GraphAnalysis::analyze_graph(&graph);

        let report = GraphReport::build(&nodes, &root());

        for (i, node) in report.nodes.iter().enumerate() {
            let index = NodeIndex::new(i);
            let betweenness = expected.get_betweenness_centrality(index).unwrap();
            assert!((node.betweenness - betweenness).abs() < 1e-6, "{node:?}");
            assert_eq!(Some(node.community), expected.get_community(index));
        }
        assert!(
            report.nodes[1].betweenness > 0.0,
            "b.py sits between a and c"
        );
        assert_eq!(report.community_count, expected.community_count);
        assert!((report.modularity.louvain - expected.modularity).abs() < 1e-6);
        assert!(report.modularity.directory > 0.0);
    }

    #[test]
    fn metrics_are_rounded_to_six_decimals() {
        assert_eq!(round_metric(0.123_456_789), 0.123_457);
        assert_eq!(round_metric(1.0 / 3.0), 0.333_333);
        assert_eq!(round_metric(-0.000_000_1).to_string(), "0");
    }

    #[test]
    fn a_file_root_makes_paths_relative_to_its_directory() {
        let dir = tempfile::TempDir::new().unwrap();
        let script = dir.path().join("script.py");
        std::fs::write(&script, "").unwrap();
        let file_node = FileNode::new(
            script.clone(),
            1,
            Language::Python,
            Default::default(),
            Default::default(),
            Default::default(),
            Default::default(),
        );

        let report = GraphReport::build(&[GraphNode::new(file_node, Vec::new())], &script);

        assert_eq!(paths(&report), ["script.py"]);
    }

    #[test]
    fn an_empty_graph_gives_an_empty_report() {
        let report = GraphReport::build(&[], &root());

        assert!(report.nodes.is_empty());
        assert!(report.edges.is_empty());
        assert!(report.cycles.is_empty());
        assert_eq!(report.community_count, 0);
        assert_eq!(report.modularity.louvain, 0.0);
        assert_eq!(report.modularity.directory, 0.0);
    }

    #[test]
    fn json_round_trips_and_ends_with_a_newline() {
        let nodes = [make_node("a.py", 2, &["b.py"]), make_node("b.py", 3, &[])];
        let report = GraphReport::build(&nodes, &root());

        let json = report.to_json();

        assert!(json.starts_with("{\n  \"schema_version\": 1,"), "{json}");
        assert!(json.ends_with("}\n"));
        assert_eq!(GraphReport::from_json(&json), Ok(report));
    }

    #[test]
    fn from_json_rejects_other_schema_versions() {
        let report = GraphReport::build(&[], &root());
        let json = report
            .to_json()
            .replace("\"schema_version\": 1", "\"schema_version\": 99");

        let error = GraphReport::from_json(&json).unwrap_err();

        assert!(error.contains("schema version 99"), "{error}");
    }

    #[test]
    fn from_json_rejects_malformed_input() {
        assert!(GraphReport::from_json("not json").is_err());
        assert!(GraphReport::from_json("{\"schema_version\": 1}").is_err());
    }
}
