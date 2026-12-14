<h1 align="center">
  seiri (整理)
</h1>

<div align="center">
  <a href="https://github.com/tarolling/seiri/releases/latest">
    <img src="https://img.shields.io/github/v/release/tarolling/seiri?logo=semantic-release" referrerpolicy="noreferrer">
  </a>
  <a href="https://github.com/tarolling/seiri/blob/main/LICENSE">
    <img alt="GitHub License" src="https://img.shields.io/github/license/tarolling/seiri" referrerpolicy="noreferrer">
  </a>
  <img alt="GitHub Downloads (all assets, all releases)" src="https://img.shields.io/github/downloads/tarolling/seiri/total" referrerpolicy="noreferrer">
  <a href="https://github.com/tarolling/seiri/actions/workflows/ci.yml">
    <img alt="Continuous Integration - Build and Tests" src="https://github.com/tarolling/seiri/actions/workflows/ci.yml/badge.svg" referrerpolicy="noreferrer">
  </a>
  <a href="https://tarolling.github.io/seiri/">
    <img alt="Documentation" src="https://img.shields.io/badge/docs-tarolling.github.io%2Fseiri-blue" referrerpolicy="noreferrer">
  </a>
  <a href="https://discord.gg/UrS8hc5HTz">
    <img alt="Discord" src="https://img.shields.io/discord/1405023319962550333" referrerpolicy="noreferrer">
  </a>
</div>

<h3 align="center">
  A platform-agnostic project visualization tool.
</h3>
<br>

<div align="center">
  <img alt="force-directed on polars" src="./docs/src/images/polars.png" style="width: 85%;">
</div>

## Overview

seiri breaks down project structures into a common format that can be used by developers and AI alike to better understand the design of large codebases.

Read the full documentation at **[tarolling.github.io/seiri](https://tarolling.github.io/seiri/)**.

### Features

* Explores system structure and dependencies visually
* Extracts modules, imports, functions, and containers
* Uses [tree-sitter](https://github.com/tree-sitter/tree-sitter) for fast, incremental parsing

## Installation

### Install script

On Linux or macOS:

```sh
curl -fsSL https://raw.githubusercontent.com/tarolling/seiri/main/install.sh | sh
```

On Windows (PowerShell):

```powershell
irm https://raw.githubusercontent.com/tarolling/seiri/main/install.ps1 | iex
```

The script detects your platform, downloads the matching release, verifies its checksum, and installs `seiri`. See the [installation guide](https://tarolling.github.io/seiri/user-guide/installation.html) for options.

You can also download pre-built binaries from the Releases tab.

### Using cargo

If you are using `cargo`, you can run the following to install it globally:

```sh
cargo install seiri-cli
```

### Build from Source

If you want to build from source, clone the repository and make sure to install the Rust toolchain. Then you can run the following commands:

```sh
cargo build --release
./target/release/seiri --path <path>
```

## Usage

Run `seiri` in a project to open it in the GUI, or point it at another project with `--path`. Use `seiri export` to write an image instead.

```sh
seiri [--path <path>] [-v|--verbose] [--no-gitignore]
seiri export <file> [--path <path>] [-f|--force]
seiri check --baseline <file.json> [--path <path>] [--fail-on-new-cycles]
seiri update
```

* `--path <path>` - File or directory to analyze (default: the current directory)
* `export <file>` - Export the graph instead of opening the GUI; the extension picks `SVG`, `PNG`, `JPEG`, or a `JSON` report of the graph and its metrics
* `check --baseline <file.json>` - Compare the graph with a saved JSON report and list new imports, cycles, and modularity changes; `--fail-on-new-cycles`, `--max-modularity-drop <x>`, and `--max-directory-modularity-drop <x>` make it exit non-zero for CI
* `update` - Update the binary to the latest GitHub release
* `-v`/`--verbose` - Show detailed logging about file detection and parsing
* `--no-gitignore` - Do not respect `.gitignore` file if present
* `-f`/`--force` - Overwrite an existing export file without prompting
* `--include-vendored` - Also analyze vendored dependencies such as
  `node_modules` and `third_party`, which are skipped by default
* `--no-cache` - Parse every file from scratch instead of reusing unchanged
  results from the parse cache
* `--update` - Update the binary to the latest GitHub release

### Interactive GUI

The GUI is laid out like a code editor. The activity bar on the left switches the side bar between the **Explorer** (a filterable file tree; click a file to select and center it) and **Analysis** (cycles, chokepoints, and modularity). Selecting a node opens its details on the right. The status bar shows project totals, the current layout, and zoom. Click the sun/moon icon to switch between dark and light themes; the GUI follows your OS setting by default. The book icon at the bottom of the activity bar opens the documentation.

| Shortcut | Action |
| --- | --- |
| `Ctrl+B` (`Cmd+B` on macOS) | Toggle the side bar |
| `F` | Fit the graph to the view |
| `Esc` | Clear the selection |

## Supported Languages

* Rust
* Python
* TypeScript
* C++
* Java

## Contributing

Contributions are greatly appreciated! :)

Make sure to follow the guidelines laid out in [CONTRIBUTING.md](/.github/CONTRIBUTING.md).

## License

[MIT License](/LICENSE)

The GUI embeds the [Inter](https://github.com/rsms/inter) and [JetBrains Mono](https://github.com/JetBrains/JetBrainsMono) fonts, both under the SIL Open Font License 1.1 (see [`assets/fonts`](/assets/fonts)), and [Phosphor](https://phosphoricons.com) icons via `egui-phosphor` (MIT).
