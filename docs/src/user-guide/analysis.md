# Graph Analysis

The GUI's **Analysis** view summarizes the structure of the dependency graph. The same numbers appear for a single file in the details panel when you select it.

## Overview

The number of files, resolved dependencies (local import edges), and strongly connected components.

## Dependency cycles

A **cycle** is a group of files that import each other, directly or indirectly (formally, a strongly connected component with more than one file). Cycles make code harder to change and test in isolation. The Analysis view lists the files in the largest cycle and groups the remaining cycles by size. Files in a cycle are marked "in cycle" in the details panel, and the status bar shows the size of the largest cycle.

## Chokepoints

**Betweenness centrality** measures how often a file sits on the shortest import path between two other files. Files with high betweenness are chokepoints: many parts of the codebase depend on each other through them, so changes there ripple widely. The Analysis view lists the files with the highest scores.

## Node size

A node's radius grows with the file's lines of code, then is enlarged by up to 40% according to its betweenness centrality. Large nodes are big files, central files, or both.

## Modularity and communities

seiri groups files into **communities**: sets of files that import each other more than they import the rest of the project. It uses the Louvain method on the graph with import direction ignored, so an import from A to B couples A and B either way.

**Modularity** (Q) scores how well a grouping separates the graph, from below 0 (worse than random) up to 1. Values above about 0.3 usually indicate a clear module structure. seiri reports two scores:

- **Louvain Q**: the modularity of the detected communities, which reflects how the code is actually coupled.
- **Directory Q**: the modularity of grouping files by their parent directory, which reflects how the code is laid out on disk. A Rust file `foo.rs` counts as part of its sibling `foo/` directory.

If the directory score is much lower than the Louvain score, the folder structure does not match how the code is really coupled. That suggests modules that could be split, merged, or moved.

The Analysis view lists each community and its size, and the details panel shows which community the selected file belongs to.
