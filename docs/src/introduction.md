# seiri (整理)

seiri is a platform-agnostic project visualization tool. Point it at a codebase and it parses every supported source file, resolves the imports between them, and draws the result as a dependency graph: interactively in a desktop GUI, or as a static SVG, PNG, or JPEG image.

![seiri visualizing the polars codebase](images/polars.png)

## Features

- **Dependency graph of your project.** Every file is a node, every resolved local import is an edge.
- **Fast parsing.** Files are parsed in parallel with [tree-sitter](https://github.com/tree-sitter/tree-sitter).
- **Rich per-file details.** Lines of code, defined functions and containers (classes, structs, and so on), and local versus external imports.
- **Structural analysis.** Dependency cycles, chokepoint files (betweenness centrality), and community detection with a modularity score.
- **Multiple layouts.** Force-directed, circular, and layered (Sugiyama).
- **Exports.** Render the graph to SVG, PNG, or JPEG without opening a window.

## Supported languages

Rust, Python, TypeScript, C++, and Java. See [Supported Languages](user-guide/languages.md) for the file extensions and how imports are resolved for each.

## Quick start

```sh
cargo install seiri-cli
seiri --path path/to/project
```

This opens the interactive GUI. See [Installation](user-guide/installation.md) for prebuilt binaries and [Command-Line Usage](user-guide/usage.md) for every option.

## Links

- [Source code on GitHub](https://github.com/tarolling/seiri)
- [Releases](https://github.com/tarolling/seiri/releases)
- [Library API reference on docs.rs](https://docs.rs/seiri-cli)
- [Discord](https://discord.gg/UrS8hc5HTz)
