# Architecture

seiri is a single crate, `seiri-cli`. Everything except the command-line entry point lives in the library (`src/lib.rs`), so the binary and the benchmarks share one implementation. `src/main.rs` is a thin CLI over it. The library's API reference is on [docs.rs](https://docs.rs/seiri-cli).

## Pipeline

```mermaid
flowchart LR
    discovery["Discovery"] --> parser["Parser"]
    parser --> resolver["Resolver"]
    resolver --> graph["Graph nodes + edges"]
    graph --> analysis["Analysis"]
    graph --> layout["Layout"]
    analysis --> gui["GUI"]
    analysis --> report["JSON report"]
    report --> diff["check (diff)"]
    layout --> gui
    graph --> export["SVG / PNG / JPEG export"]
```

### 1. Discovery (`src/discovery.rs`)

`walk_directory` walks the project with the `ignore` crate, respecting `.gitignore` unless `--no-gitignore` is passed. `Language::from_file` buckets files by extension.

### 2. Parsing (`src/parsers.rs`, `src/parsers/<lang>.rs`)

Each language has a tree-sitter grammar and a `parse_<lang>_file` function that produces a `FileNode`: the file path, lines of code, imports (classified as local or external), defined functions, defined containers, and external references.

`parse_file` dispatches by language, and `parse_all_parallel` parses every file on rayon's thread pool. It returns a `ParseOutcome` that pairs the parsed files with the paths that could not be read or parsed.

Parsers walk the syntax tree with one `TreeCursor` per file (`advance`, `skip_children`, and `descend_into` in `src/parsers.rs`) and match on numeric node kind ids rather than kind names.

### 3. Resolution (`src/core/resolvers.rs`, `src/core/resolvers/<lang>.rs`)

Each language implements the `LanguageResolver` trait:

- `build_module_map` indexes the project's files.
- `resolve_import` turns an import string into a file path inside the project, for example Rust's `crate::foo::bar` into `src/foo/bar.rs`.
- `resolve_external_references` resolves references that are not explicit imports.

`GraphBuilder` owns one resolver per language. It builds every module map first, then resolves each `FileNode`'s imports into a `GraphNode` (the `FileNode` plus its resolved edges). Only local imports become edges.

### 4. Analysis (`src/analysis.rs`, `src/analysis/community.rs`)

`GraphAnalysis` computes metrics on a `petgraph` graph of the resolved nodes: strongly connected components and Brandes' betweenness centrality. `community.rs` adds Louvain community detection and Newman–Girvan modularity over the undirected view of the graph, plus `partition_by_parent_dir` for the directory-based comparison. Louvain visits nodes in index order, so its partitions are deterministic. See [Graph Analysis](../user-guide/analysis.md) for what these mean to users.

### 5. Layout (`src/layout.rs`, `src/layout/`)

The `Layout` trait maps a graph to 2D positions. `LayoutType` selects one of the implementations: force-directed (the default), circular, or Sugiyama (layered).

### 6. Output

- **GUI** (`src/gui.rs`, `src/gui/`): an `eframe`/`egui` app, `SeiriGraph`, laid out as a code-editor workbench. Supporting modules handle the camera (`camera.rs`), canvas geometry (`hit_test.rs`, `culling.rs`), the Explorer's file tree model (`explorer.rs`), palettes, style, and fonts (`theme.rs`), and painter-drawn widgets (`widgets.rs`). `SeiriGraph::show(ui)` renders the whole workbench, so `egui_kittest` UI tests drive it headlessly. Draw icon glyphs with `theme::icon_font`, never a text font: Inter defines glyphs at some of Phosphor's private-use codepoints.
- **Export** (`src/export.rs`): renders the graph to SVG with the `svg` crate, or to PNG and JPEG with `tiny-skia`, without a windowing system. `ExportFormat::from_path` picks the format from the output file's extension.
- **Report** (`src/report.rs`): `GraphReport` is the serializable summary written by `.json` exports: each file's language, LOC, betweenness, and Louvain community, the edges, the cycles, and both modularity values. Paths are relative to the project root with `/` separators, lists are sorted, and metrics are rounded to six decimals, so a report is byte-for-byte stable across runs and platforms. `tests/json_export.rs` checks it against a golden file (`SEIRI_UPDATE_GOLDEN=1` rewrites it).
- **Diff** (`src/diff.rs`): pure comparison of two `GraphReport`s for `seiri check`. `diff` lists added and removed files and imports, new cycles (current cycles not contained in any baseline cycle), modularity changes, and betweenness rises; `CheckRules::evaluate` turns that into `Violation`s. It does no I/O and no analysis of its own: `main.rs` reads the baseline file and builds the current report.

`main.rs`'s `run()` wires these together from the parsed command-line arguments.

## Key data types (`src/core/defs.rs`)

| Type | Role |
| --- | --- |
| `Language` | Supported languages, with their extensions, display names, and colors (shared by the GUI and exports). |
| `Import` | An import path and whether it is local to the project. |
| `FileNode` | Everything extracted from parsing one file. |
| `GraphNode` | A `FileNode` plus its resolved edges. `calculate_size` turns lines of code and betweenness into a render radius. |
