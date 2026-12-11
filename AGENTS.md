# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project overview

seiri (整理) is a platform-agnostic project visualization tool written in Rust. It parses a codebase in one or more supported languages, resolves the import/reference graph between files, and renders it either interactively (GUI) or as a static SVG/PNG export.

Supported languages: Rust, Python, TypeScript, C++, Java.

## Engineering practices

This is production software, not a prototype. Practice TDD whenever possible: write a failing test that captures the expected behavior before writing the implementation, then implement to make it pass. Apply this to bug fixes too — reproduce with a failing test first, then fix. Beyond TDD, hold the line on good software engineering fundamentals: clear separation of concerns (don't blur the parser/resolver/analysis/layout/render boundaries described below), meaningful test coverage for new logic, small focused commits, and treating `cargo fmt`/`cargo clippy -- -D warnings` failures as blocking, not advisory.

### Doc comment guidelines

- Use American English spelling (e.g., "color" not "colour", "analyze" not "analyse", "honor" not "honour").
- Limit em-dashes (—) in doc comments; prefer commas or parentheses.
- Keep doc comments concise: describe what the item does, not why or how. Implementation details belong in inline comments, not doc comments.
- Remove unnecessary additional info from doc comments (e.g., file paths, examples, explanation of algorithm internals) and move them to `CONTRIBUTING.md` or `CLAUDE.md` instead.
- Avoid "Test T0XX:" or "Regression test for issue #XXX:" prefixes — the test name should be self-explanatory.

## Common commands

```sh
# Build
cargo build
cargo build --release

# Run
cargo run -- [--path <path>] [-v|--verbose] [--no-gitignore]   # GUI
cargo run -- export <file> [--path <path>] [-f|--force]          # image or .json export
cargo run -- check --baseline <file.json> [--path <path>] [--fail-on-new-cycles]

# Lint / format (CI enforces both, with -D warnings on clippy)
cargo fmt --all -- --check
cargo clippy -- -D warnings

# Type/compile check only
cargo check --all-features

# Tests
cargo test
cargo test <test_name>          # run a single test by name (substring match)
cargo test --package seiri-cli test_cpp_layout_sugiyama_and_circular  # run one exact test

# Install scripts (install.sh / install.ps1); .github/workflows/install.yml also runs them end to end
sh tests/install/install_sh_test.sh
Invoke-Pester tests/install     # Pester 5

# Benchmarks: parallel parsing throughput, one row per supported language
cargo bench
cargo bench -- --rust ~/src/serde --python ~/src/django \
               --typescript ~/src/vscode --cpp ~/src/llvm-project \
               --java ~/src/guava

# Coverage (matches CI; excludes src/main.rs and benches, 70% threshold)
cargo install cargo-tarpaulin
cargo tarpaulin --verbose --all-features --workspace --timeout 120 \
               --exclude-files src/main.rs --exclude-files 'benches/*' --fail-under 70

# Docs site (mdBook, sources in docs/src, deployed to GitHub Pages by .github/workflows/docs.yml)
cargo install mdbook mdbook-mermaid
mdbook-mermaid install docs   # generates the mermaid scripts (not committed)
mdbook serve docs --open
```

On Linux, building the GUI (`eframe`/`egui`) requires X11/GL dev packages: `pkg-config libx11-dev libxcursor-dev libxrandr-dev libxinerama-dev libxi-dev libgl1-mesa-dev libfontconfig-dev`.

There is no separate Docker-only workflow required, but `.github/DEVELOPMENT.md` documents an optional `docker-compose up -d` dev container if system deps are inconvenient to install locally.

## Architecture

The pipeline, end to end (see `docs/src/contributing/architecture.md` for the canonical diagram):

```
File --> Parser --> Resolver --> Graph Nodes + Edges --> GUI / PNG / SVG
```

Everything except the CLI entry point lives in the `seiri-cli` library (`src/lib.rs`), so the binary and `benches/` share one implementation; `src/main.rs` is a thin CLI over it.

1. **Discovery** (`src/discovery.rs`): `walk_directory` uses the `ignore` crate to walk the project (respecting `.gitignore` unless `--no-gitignore`) and prunes vendored dependency directories (`node_modules`, `3rdparty`, `vendor`, ...; pass `--include-vendored` to keep them, and a verbose run reports the skipped directories), then `Language::from_file` (in `src/core/defs.rs`) buckets files by extension. Both knobs live on `WalkOptions`.

2. **Parsing** (`src/parsers/{rust,python,typescript,cpp,java}.rs`): each language has its own tree-sitter grammar and a `parse_<lang>_file` function that walks the AST and produces a `FileNode` (`src/core/defs.rs`) — file path, LOC, imports (with local/external classification), defined functions, defined containers (classes/structs/etc.), and external references. `src/parsers.rs` drives them: `parse_file` dispatches by language and `parse_all_parallel` runs every file across rayon's thread pool (what the CLI uses, and what `benches/parsing.rs` measures, so it must keep parsing for real). `parse_all_parallel_cached` wraps it with a per-project `ParseCache` (`src/parsers/cache.rs`) that reuses a previous run's `FileNode` for any file whose size and mtime are unchanged. Entries are keyed by the crate version (and, in development builds, a `build.rs` fingerprint of the parser sources) and discarded when it does not match; entries for files the scan no longer looks up are pruned before saving, and `--no-cache` bypasses the cache. Both return a `ParseOutcome`, which pairs the parsed files with the paths that could not be read or parsed so callers can report them. Parsers walk the syntax tree with one `TreeCursor` per file (`advance`/`skip_children`/`descend_into` in `src/parsers.rs`) and dispatch on resolved numeric node kind ids rather than kind names. Every thread keeps one tree-sitter `Parser` per language (`with_parser`), since a parser carries a parse stack and subtree pool that are worth reusing across a project's files, and names reached by the walk go into their sets through `insert_text`, which only copies text the set does not already hold. Parsers are otherwise independent of each other; add a new language by adding a new module here plus a matching resolver (see below) and a `Language` variant.

3. **Resolution** (`src/core/resolvers.rs` + `src/core/resolvers/{rust,python,typescript,cpp,java}.rs`): each language implements the `LanguageResolver` trait (`build_module_map`, `resolve_import`, `resolve_external_references`) to turn raw import strings into actual file paths within the project (e.g. Rust's `crate::foo::bar` -> `src/foo/bar.rs`). `GraphBuilder` (in `resolvers.rs`) owns one resolver per `Language`, builds each resolver's module map first, then walks every `FileNode`'s imports/external references to produce `GraphNode`s (`FileNode` + resolved edges as `Vec<PathBuf>`). Only local imports become edges; external/library imports are currently skipped.

4. **Analysis** (`src/analysis.rs`): `GraphAnalysis` computes graph-theoretic metrics on a `petgraph::Graph<(), ()>` built from the resolved nodes/edges — strongly connected components and Brandes' betweenness centrality. This feeds node sizing (larger nodes sit on more shortest paths) in both the GUI and exports. `src/analysis/community.rs` adds Louvain community detection and Newman–Girvan modularity over the undirected view of the graph (import A->B couples A and B; reciprocal/parallel imports sum, self-imports are ignored). Louvain visits nodes in index order, so its partitions are deterministic. The GUI reports modularity for both the Louvain partition and the "one community per parent directory" partition (`partition_by_parent_dir`, where a Rust-style `foo.rs` joins its sibling `foo/` directory), comparing the declared folder layout against the real coupling.

5. **Layout** (`src/layout.rs` + `src/layout/{force_directed,circular,sugiyama}.rs`): the `Layout` trait maps a `petgraph` graph to 2D node positions. Three implementations exist: `ForceDirectedLayout` (default), `CircularLayout`, and `SugiyamaLayout` (layered/hierarchical), selected via `LayoutType`.

6. **Output**: either
   - `src/gui.rs` — an interactive `eframe`/`egui` app (`SeiriGraph`) laid out as a VS Code–style workbench: activity bar, side bar (Explorer / Analysis), editor tab bar, graph canvas, details panel, and status bar. Supporting modules in `src/gui/`: `camera.rs` (pan/zoom), `hit_test.rs`/`culling.rs` (canvas geometry), `explorer.rs` (the pure `FileTree` model behind the Explorer, with compact folders and filtering), `theme.rs` (Dark/Light Modern `Palette`s, the egui `Style` built from them, and font setup: Inter, JetBrains Mono, and Phosphor icons from `assets/fonts` and `egui-phosphor`), and `widgets.rs` (painter-drawn workbench widgets). Draw icon glyphs with `theme::icon_font`, never a text font: Inter defines glyphs at some of Phosphor's private-use codepoints. `SeiriGraph::show(ui)` renders the whole workbench, so `egui_kittest` UI tests drive it headlessly, or
   - `src/export.rs` — renders the same graph data to a static SVG (via the `svg` crate) or PNG/JPEG (via `tiny-skia`, with `fontdue`/`font-kit` for text rendering) without needing a windowing system, or writes a `.json` `GraphReport` (`src/report.rs`): per-file LOC/betweenness/community, edges, cycles, and both modularity values. Reports are deterministic (relative `/` paths, sorted lists, metrics rounded to 6 decimals); `tests/json_export.rs` compares one against `tests/fixtures/small_project.expected.json`, and `SEIRI_UPDATE_GOLDEN=1 cargo test --test json_export` regenerates it after an intended change.
`seiri check --baseline <report.json>` builds the current `GraphReport` and compares it with `src/diff.rs`, which is pure (no I/O, no analysis): `diff` finds added/removed files and imports, new cycles (current cycles not contained in any baseline cycle, so a grown cycle is new), modularity changes, and betweenness rises; `CheckRules::evaluate` returns the broken rules. All rules are off by default. `check` exits 1 on a broken rule and 2 on an error (other commands exit 1 on errors).

`main.rs`'s `run()` wires all of the above together based on CLI args (via `clap`): with no subcommand it opens the GUI on `--path` (default: the current directory); `export <file>` picks the format from the extension via `export::ExportFormat`; `check --baseline <file>` diffs against a saved report; `update` self-updates. `--path`, `-v`, and `--no-gitignore` are global flags.

### Key data types (`src/core/defs.rs`)

- `Language` — enum with per-language extensions, display name, and color (used consistently across GUI/SVG/PNG rendering).
- `Import` — an import path plus whether it's local to the project.
- `FileNode` — everything extracted from parsing one file.
- `GraphNode` — a `FileNode` plus resolved edges; also owns `calculate_size` (LOC + betweenness centrality -> render radius).

### Adding a new supported language

Touch all of: `Language` enum + `extensions()`/`from_file`/`color()` in `core/defs.rs`, a new `parsers/<lang>.rs` (tree-sitter grammar + `FileNode` extraction), a new `core/resolvers/<lang>.rs` (`LanguageResolver` impl), registration in `GraphBuilder::new()`, a row in `benches/parsing.rs`, and the docs (`docs/src/user-guide/languages.md`, README). Full checklist: `docs/src/contributing/adding-a-language.md`.

## CI expectations

`.github/workflows/ci.yml` runs on every PR to `main`: `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo check --all-features`, then `cargo tarpaulin` with a 70% coverage threshold (excluding `src/main.rs` and `benches/`), uploading the report to Codacy. Match these locally before pushing.

## Releasing

Release process (`.github/DEVELOPMENT.md`): bump `version` in `Cargo.toml`, commit as "Bump version to X.Y.Z", tag `vX.Y.Z`, push the tag. Pushing a `v*` tag triggers the release GitHub Actions workflow automatically (builds Linux/macOS/Windows binaries, publishes them, and publishes the crate). Run the workflow manually with `dry-run` as the tag to test it without publishing.

## Terminology (from CONTRIBUTING.md)

- **Defect** — incorrect code. **Infection** — incorrect program state caused by a defect. **Failure** — the observable incorrect behavior (also called an "issue"/"problem"). When bug-hunting, contributors are asked to follow TRAFFIC: Track, Reproduce, Automate, Find origins, Focus, Isolate, Correct.
