# Command-Line Usage

```text
seiri [OPTIONS]                          Open the GUI
seiri export <FILE> [OPTIONS]            Export the graph to an image or JSON
seiri check --baseline <FILE> [OPTIONS]  Compare the graph with a baseline
seiri update [OPTIONS]                   Update to the latest release
```

With no subcommand, seiri opens the [interactive GUI](gui.md) on the current directory, or on the path given with `--path`.

## Commands

| Command | Description |
| --- | --- |
| *(none)* | Open the [interactive GUI](gui.md). |
| `export <FILE>` | [Export the graph](exports.md). The extension of `FILE` (`.svg`, `.png`, `.jpg`, `.jpeg`, or `.json`) picks the format. `FILE` cannot contain path separators: exports are written to the current directory. |
| `check --baseline <FILE>` | [Compare the graph with a baseline JSON report](check.md), optionally failing when it gains cycles or loses modularity. |
| `update` | Update the binary to the latest GitHub release. |

## Options

These options work with every command, before or after the command name.

| Option | Description |
| --- | --- |
| `--path <PATH>` | File or directory to analyze. Defaults to the current directory. |
| `-v`, `--verbose` | Print every detected and parsed file, plus each file's functions, containers, imports, and resolved dependencies. |
| `--no-gitignore` | Include files that `.gitignore` would normally exclude. |
| `-h`, `--help` | Print help. `seiri <command> --help` prints the help for one command. |

`export` also takes:

| Option | Description |
| --- | --- |
| `-f`, `--force` | Overwrite an existing export file without asking. |

And with no command:

| Option | Description |
| --- | --- |
| `-V`, `--version` | Print the version. |

## Examples

```sh
# Open the GUI for the current directory
seiri

# Open the GUI for another project
seiri --path ~/src/my-project

# Export to an image
seiri export graph.svg --path ~/src/my-project
seiri export graph.png --path ~/src/my-project --force

# Export the graph and its metrics as JSON
seiri export graph.json --path ~/src/my-project

# Fail if the graph gained an import cycle since a saved report
seiri check --baseline graph.json --path ~/src/my-project --fail-on-new-cycles

# Update
seiri update
```

## Behavior notes

- seiri walks the project directory and respects `.gitignore` unless `--no-gitignore` is passed. It skips vendored dependency directories (`node_modules`, `vendor`, `third_party`, and similar) unless `--include-vendored` is passed.
- Parse results are cached per project, so files whose size and modification time are unchanged are not parsed again on the next run. The cache lives in `$SEIRI_CACHE_DIR`, else `$XDG_CACHE_HOME/seiri`, else `$HOME/.cache/seiri`, else `%LOCALAPPDATA%\seiri` on Windows; when none of those variables is set, nothing is cached. Entries for files the scan no longer finds are dropped. Pass `--no-cache` to parse everything.
- Files are grouped by extension; see [Supported Languages](languages.md). If no supported files are found, seiri exits with an error.
- Large projects show a progress bar while parsing.
- Files that cannot be read or parsed are left out of the graph, and seiri prints a warning listing them (the first five, or all of them with `--verbose`).
- When an export file already exists, seiri asks before overwriting it unless `--force` is passed.

## Upgrading from the positional syntax

Earlier versions took the project path and the output as positional arguments. They now use `--path` and the `export` command:

| Before | Now |
| --- | --- |
| `seiri <path>` or `seiri <path> gui` | `seiri --path <path>` |
| `seiri <path> graph.svg` | `seiri export graph.svg --path <path>` |
| `seiri --update` | `seiri update` |
