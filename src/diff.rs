//! Comparison of two graph reports, and the rules `seiri check` enforces on it.

use crate::report::{GraphReport, ReportEdge, round_metric};
use std::collections::{BTreeSet, HashMap};
use std::fmt;

/// What changed between a baseline report and the current one.
#[derive(Debug, Clone, PartialEq)]
pub struct GraphDiff {
    pub added_nodes: Vec<String>,
    pub removed_nodes: Vec<String>,
    pub added_edges: Vec<ReportEdge>,
    pub removed_edges: Vec<ReportEdge>,
    /// Current cycles that are not contained in any baseline cycle.
    pub new_cycles: Vec<Vec<String>>,
    pub louvain_modularity: Change,
    pub directory_modularity: Change,
    /// Betweenness at or above the threshold given to [`diff`].
    pub betweenness_threshold: f64,
    /// Files whose betweenness rose by at least the threshold, largest rise first.
    pub betweenness_increases: Vec<BetweennessIncrease>,
}

/// A metric's baseline and current value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Change {
    pub before: f64,
    pub after: f64,
}

/// A file whose betweenness centrality rose.
#[derive(Debug, Clone, PartialEq)]
pub struct BetweennessIncrease {
    pub path: String,
    pub change: Change,
}

/// Conditions that make `seiri check` fail. All are off by default.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CheckRules {
    pub fail_on_new_cycles: bool,
    pub max_modularity_drop: Option<f64>,
    pub max_directory_modularity_drop: Option<f64>,
}

/// A broken [`CheckRules`] rule.
#[derive(Debug, Clone, PartialEq)]
pub enum Violation {
    NewCycles(usize),
    ModularityDrop { drop: f64, limit: f64 },
    DirectoryModularityDrop { drop: f64, limit: f64 },
}

/// Compares `current` against `baseline`, reporting betweenness rises of at least `betweenness_threshold`.
pub fn diff(
    baseline: &GraphReport,
    current: &GraphReport,
    betweenness_threshold: f64,
) -> GraphDiff {
    let baseline_paths: BTreeSet<&str> = baseline.nodes.iter().map(|n| n.path.as_str()).collect();
    let current_paths: BTreeSet<&str> = current.nodes.iter().map(|n| n.path.as_str()).collect();
    let baseline_edges: BTreeSet<&ReportEdge> = baseline.edges.iter().collect();
    let current_edges: BTreeSet<&ReportEdge> = current.edges.iter().collect();

    let mut new_cycles: Vec<Vec<String>> = current
        .cycles
        .iter()
        .filter(|cycle| {
            !baseline
                .cycles
                .iter()
                .any(|old| cycle.iter().all(|path| old.contains(path)))
        })
        .cloned()
        .collect();
    new_cycles.sort();

    let baseline_betweenness: HashMap<&str, f64> = baseline
        .nodes
        .iter()
        .map(|node| (node.path.as_str(), node.betweenness))
        .collect();
    let mut betweenness_increases: Vec<BetweennessIncrease> = current
        .nodes
        .iter()
        .filter_map(|node| {
            let change = Change {
                before: *baseline_betweenness.get(node.path.as_str())?,
                after: node.betweenness,
            };
            let delta = change.delta();
            (delta > 0.0 && delta >= betweenness_threshold).then(|| BetweennessIncrease {
                path: node.path.clone(),
                change,
            })
        })
        .collect();
    betweenness_increases.sort_by(|a, b| {
        b.change
            .delta()
            .total_cmp(&a.change.delta())
            .then_with(|| a.path.cmp(&b.path))
    });

    GraphDiff {
        added_nodes: owned(current_paths.difference(&baseline_paths)),
        removed_nodes: owned(baseline_paths.difference(&current_paths)),
        added_edges: current_edges
            .difference(&baseline_edges)
            .map(|edge| (*edge).clone())
            .collect(),
        removed_edges: baseline_edges
            .difference(&current_edges)
            .map(|edge| (*edge).clone())
            .collect(),
        new_cycles,
        louvain_modularity: Change {
            before: baseline.modularity.louvain,
            after: current.modularity.louvain,
        },
        directory_modularity: Change {
            before: baseline.modularity.directory,
            after: current.modularity.directory,
        },
        betweenness_threshold,
        betweenness_increases,
    }
}

fn owned<'a>(paths: impl Iterator<Item = &'a &'a str>) -> Vec<String> {
    paths.map(|path| path.to_string()).collect()
}

impl Change {
    /// `after - before`, rounded like report metrics.
    pub fn delta(&self) -> f64 {
        round_metric(self.after - self.before)
    }
}

impl CheckRules {
    /// Returns every rule that `diff` breaks.
    pub fn evaluate(&self, diff: &GraphDiff) -> Vec<Violation> {
        let mut violations = Vec::new();
        if self.fail_on_new_cycles && !diff.new_cycles.is_empty() {
            violations.push(Violation::NewCycles(diff.new_cycles.len()));
        }
        if let Some(limit) = self.max_modularity_drop {
            let drop = -diff.louvain_modularity.delta();
            if drop > limit {
                violations.push(Violation::ModularityDrop { drop, limit });
            }
        }
        if let Some(limit) = self.max_directory_modularity_drop {
            let drop = -diff.directory_modularity.delta();
            if drop > limit {
                violations.push(Violation::DirectoryModularityDrop { drop, limit });
            }
        }
        violations
    }
}

impl GraphDiff {
    /// Whether any file, import, or cycle was added or removed.
    pub fn has_changes(&self) -> bool {
        !(self.added_nodes.is_empty()
            && self.removed_nodes.is_empty()
            && self.added_edges.is_empty()
            && self.removed_edges.is_empty()
            && self.new_cycles.is_empty())
    }
}

impl fmt::Display for GraphDiff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !self.has_changes() {
            writeln!(f, "No changes to files, imports, or cycles.")?;
        }
        if !self.added_nodes.is_empty() || !self.removed_nodes.is_empty() {
            writeln!(
                f,
                "Files: {} added, {} removed",
                self.added_nodes.len(),
                self.removed_nodes.len()
            )?;
            for path in &self.added_nodes {
                writeln!(f, "  + {path}")?;
            }
            for path in &self.removed_nodes {
                writeln!(f, "  - {path}")?;
            }
        }
        if !self.added_edges.is_empty() || !self.removed_edges.is_empty() {
            writeln!(
                f,
                "Imports: {} added, {} removed",
                self.added_edges.len(),
                self.removed_edges.len()
            )?;
            for edge in &self.added_edges {
                writeln!(f, "  + {} -> {}", edge.from, edge.to)?;
            }
            for edge in &self.removed_edges {
                writeln!(f, "  - {} -> {}", edge.from, edge.to)?;
            }
        }
        if !self.new_cycles.is_empty() {
            writeln!(f, "New cycles: {}", self.new_cycles.len())?;
            for cycle in &self.new_cycles {
                writeln!(f, "  {}", cycle.join(", "))?;
            }
        }
        writeln!(f, "Louvain modularity: {}", self.louvain_modularity)?;
        writeln!(f, "Directory modularity: {}", self.directory_modularity)?;
        if !self.betweenness_increases.is_empty() {
            writeln!(
                f,
                "Betweenness rises of at least {:.4}: {}",
                self.betweenness_threshold,
                self.betweenness_increases.len()
            )?;
            for increase in &self.betweenness_increases {
                writeln!(f, "  {}: {}", increase.path, increase.change)?;
            }
        }
        Ok(())
    }
}

impl fmt::Display for Change {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:.4} -> {:.4} ({:+.4})",
            self.before,
            self.after,
            self.delta()
        )
    }
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NewCycles(count) => write!(f, "{count} new import cycle(s)"),
            Self::ModularityDrop { drop, limit } => write!(
                f,
                "Louvain modularity dropped by {drop:.4} (limit {limit:.4})"
            ),
            Self::DirectoryModularityDrop { drop, limit } => write!(
                f,
                "Directory modularity dropped by {drop:.4} (limit {limit:.4})"
            ),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::{Modularity, ReportNode, SCHEMA_VERSION};

    fn node(path: &str, betweenness: f64) -> ReportNode {
        ReportNode {
            path: path.into(),
            language: "Python".into(),
            loc: 1,
            betweenness,
            community: 0,
        }
    }

    fn edge(from: &str, to: &str) -> ReportEdge {
        ReportEdge {
            from: from.into(),
            to: to.into(),
        }
    }

    fn cycle(paths: &[&str]) -> Vec<String> {
        paths.iter().map(|path| path.to_string()).collect()
    }

    fn report(nodes: Vec<ReportNode>, edges: Vec<ReportEdge>) -> GraphReport {
        GraphReport {
            schema_version: SCHEMA_VERSION,
            nodes,
            edges,
            cycles: Vec::new(),
            community_count: 1,
            modularity: Modularity {
                louvain: 0.5,
                directory: 0.4,
            },
        }
    }

    fn change(before: f64, after: f64) -> Change {
        Change { before, after }
    }

    #[test]
    fn identical_reports_have_no_changes() {
        let baseline = report(
            vec![node("a.py", 0.0), node("b.py", 0.0)],
            vec![edge("a.py", "b.py")],
        );

        let result = diff(&baseline, &baseline, 0.1);

        assert!(result.added_nodes.is_empty());
        assert!(result.removed_nodes.is_empty());
        assert!(result.added_edges.is_empty());
        assert!(result.removed_edges.is_empty());
        assert!(result.new_cycles.is_empty());
        assert!(result.betweenness_increases.is_empty());
        assert_eq!(result.louvain_modularity, change(0.5, 0.5));
        assert_eq!(result.directory_modularity, change(0.4, 0.4));
        assert!(!result.has_changes());
    }

    #[test]
    fn added_and_removed_files_and_edges_are_listed_in_order() {
        let baseline = report(
            vec![node("a.py", 0.0), node("b.py", 0.0), node("old.py", 0.0)],
            vec![edge("a.py", "b.py"), edge("old.py", "a.py")],
        );
        let current = report(
            vec![
                node("a.py", 0.0),
                node("b.py", 0.0),
                node("c.py", 0.0),
                node("new.py", 0.0),
            ],
            vec![
                edge("a.py", "b.py"),
                edge("b.py", "c.py"),
                edge("a.py", "c.py"),
            ],
        );

        let result = diff(&baseline, &current, 0.1);

        assert_eq!(result.added_nodes, ["c.py", "new.py"]);
        assert_eq!(result.removed_nodes, ["old.py"]);
        assert_eq!(
            result.added_edges,
            [edge("a.py", "c.py"), edge("b.py", "c.py")]
        );
        assert_eq!(result.removed_edges, [edge("old.py", "a.py")]);
        assert!(result.has_changes());
    }

    #[test]
    fn a_cycle_is_new_unless_a_baseline_cycle_contains_it() {
        let mut baseline = report(Vec::new(), Vec::new());
        baseline.cycles = vec![cycle(&["a.py", "b.py", "c.py"]), cycle(&["x.py", "y.py"])];
        let mut current = report(Vec::new(), Vec::new());
        current.cycles = vec![
            cycle(&["a.py", "b.py"]),         // shrank: not new
            cycle(&["p.py", "q.py"]),         // new
            cycle(&["x.py", "y.py", "z.py"]), // grew: new
        ];

        let result = diff(&baseline, &current, 0.1);

        assert_eq!(
            result.new_cycles,
            [cycle(&["p.py", "q.py"]), cycle(&["x.py", "y.py", "z.py"])]
        );
    }

    #[test]
    fn betweenness_rises_at_or_above_the_threshold_are_reported_largest_first() {
        let baseline = report(
            vec![
                node("a.py", 0.1),
                node("b.py", 0.2),
                node("c.py", 0.3),
                node("d.py", 0.5),
                node("gone.py", 0.0),
            ],
            Vec::new(),
        );
        let current = report(
            vec![
                node("a.py", 0.2),   // +0.1: exactly the threshold
                node("b.py", 0.6),   // +0.4
                node("c.py", 0.39),  // +0.09: below
                node("d.py", 0.1),   // fell
                node("new.py", 0.9), // new file, not a rise
            ],
            Vec::new(),
        );

        let result = diff(&baseline, &current, 0.1);

        let increases: Vec<(&str, f64)> = result
            .betweenness_increases
            .iter()
            .map(|increase| (increase.path.as_str(), increase.change.delta()))
            .collect();
        assert_eq!(increases, [("b.py", 0.4), ("a.py", 0.1)]);
    }

    #[test]
    fn equal_rises_are_ordered_by_path() {
        let baseline = report(vec![node("b.py", 0.0), node("a.py", 0.0)], Vec::new());
        let current = report(vec![node("b.py", 0.2), node("a.py", 0.2)], Vec::new());

        let result = diff(&baseline, &current, 0.1);

        let paths: Vec<&str> = result
            .betweenness_increases
            .iter()
            .map(|increase| increase.path.as_str())
            .collect();
        assert_eq!(paths, ["a.py", "b.py"]);
    }

    #[test]
    fn delta_is_rounded_like_report_metrics() {
        assert_eq!(change(0.5, 0.4).delta(), -0.1);
        assert_eq!(change(0.24, 0.35).delta(), 0.11);
    }

    fn diff_with(new_cycles: usize, louvain: Change, directory: Change) -> GraphDiff {
        let mut result = diff(
            &report(Vec::new(), Vec::new()),
            &report(Vec::new(), Vec::new()),
            0.1,
        );
        result.new_cycles = vec![cycle(&["a.py", "b.py"]); new_cycles];
        result.louvain_modularity = louvain;
        result.directory_modularity = directory;
        result
    }

    #[test]
    fn default_rules_never_fail() {
        let bad = diff_with(3, change(0.9, 0.1), change(0.9, 0.1));

        assert!(CheckRules::default().evaluate(&bad).is_empty());
    }

    #[test]
    fn new_cycles_fail_only_when_the_rule_is_on() {
        let rules = CheckRules {
            fail_on_new_cycles: true,
            ..CheckRules::default()
        };

        assert!(
            rules
                .evaluate(&diff_with(0, change(0.5, 0.5), change(0.4, 0.4)))
                .is_empty()
        );
        assert_eq!(
            rules.evaluate(&diff_with(2, change(0.5, 0.5), change(0.4, 0.4))),
            [Violation::NewCycles(2)]
        );
    }

    #[test]
    fn modularity_may_drop_by_up_to_the_limit() {
        let rules = CheckRules {
            max_modularity_drop: Some(0.1),
            max_directory_modularity_drop: Some(0.05),
            ..CheckRules::default()
        };

        let at_limits = diff_with(0, change(0.5, 0.4), change(0.4, 0.35));
        assert!(rules.evaluate(&at_limits).is_empty());

        let rising = diff_with(0, change(0.1, 0.9), change(0.1, 0.9));
        assert!(rules.evaluate(&rising).is_empty());

        let over_limits = diff_with(0, change(0.5, 0.399), change(0.4, 0.3));
        assert_eq!(
            rules.evaluate(&over_limits),
            [
                Violation::ModularityDrop {
                    drop: 0.101,
                    limit: 0.1
                },
                Violation::DirectoryModularityDrop {
                    drop: 0.1,
                    limit: 0.05
                },
            ]
        );
    }

    #[test]
    fn violations_describe_themselves() {
        assert_eq!(Violation::NewCycles(2).to_string(), "2 new import cycle(s)");
        assert_eq!(
            Violation::ModularityDrop {
                drop: 0.101,
                limit: 0.1
            }
            .to_string(),
            "Louvain modularity dropped by 0.1010 (limit 0.1000)"
        );
        assert_eq!(
            Violation::DirectoryModularityDrop {
                drop: 0.1,
                limit: 0.05
            }
            .to_string(),
            "Directory modularity dropped by 0.1000 (limit 0.0500)"
        );
    }

    #[test]
    fn the_text_report_lists_every_change() {
        let mut baseline = report(
            vec![node("a.py", 0.0), node("old.py", 0.0)],
            vec![edge("old.py", "a.py")],
        );
        baseline.modularity = Modularity {
            louvain: 0.5,
            directory: 0.4,
        };
        let mut current = report(
            vec![node("a.py", 0.3), node("b.py", 0.0)],
            vec![edge("a.py", "b.py"), edge("b.py", "a.py")],
        );
        current.cycles = vec![cycle(&["a.py", "b.py"])];
        current.modularity = Modularity {
            louvain: 0.45,
            directory: 0.4,
        };

        let text = diff(&baseline, &current, 0.1).to_string();

        for expected in [
            "Files: 1 added, 1 removed",
            "  + b.py",
            "  - old.py",
            "Imports: 2 added, 1 removed",
            "  + a.py -> b.py",
            "  - old.py -> a.py",
            "New cycles: 1",
            "  a.py, b.py",
            "Louvain modularity: 0.5000 -> 0.4500 (-0.0500)",
            "Directory modularity: 0.4000 -> 0.4000 (+0.0000)",
            "Betweenness rises of at least 0.1000: 1",
            "  a.py: 0.0000 -> 0.3000 (+0.3000)",
        ] {
            assert!(text.contains(expected), "missing {expected:?} in:\n{text}");
        }
    }

    #[test]
    fn the_text_report_says_when_nothing_changed() {
        let baseline = report(vec![node("a.py", 0.0)], Vec::new());

        let text = diff(&baseline, &baseline, 0.1).to_string();

        assert!(
            text.contains("No changes to files, imports, or cycles."),
            "{text}"
        );
        assert!(!text.contains("Files:"), "{text}");
    }
}
