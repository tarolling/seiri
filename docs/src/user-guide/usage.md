# Command-Line Usage

```text
seiri [OPTIONS] [PROJECT_PATH] [gui | *.png | *.svg | *.jpg | *.jpeg]
```

The examples on this page call the binary `seiri`, as shipped in the release archives. If you installed with `cargo install`, it is named `seiri-cli`.

## Arguments

| Argument | Description |
| --- | --- |
| `PROJECT_PATH` | File or directory to analyze. Defaults to the current directory. |
| output | `gui` opens the [interactive GUI](gui.md). A file name ending in `.svg`, `.png`, `.jpg`, or `.jpeg` [exports an image](exports.md) instead. Defaults to `gui`. |

The output file name cannot contain path separators: exports are written to the current directory.

## Options

| Option | Description |
| --- | --- |
| `-v`, `--verbose` | Print every detected and parsed file, plus each file's functions, containers, imports, and resolved dependencies. |
| `--no-gitignore` | Include files that `.gitignore` would normally exclude. |
| `-f`, `--force` | Overwrite an existing export file without asking. |
| `--update` | Update the binary to the latest GitHub release. |
| `-V`, `--version` | Print the version. |
| `-h`, `--help` | Print help. |

## Examples

```sh
# Open the GUI for the current directory
seiri

# Open the GUI for another project
seiri ~/src/my-project

# Export to an image
seiri ~/src/my-project graph.svg
seiri ~/src/my-project graph.png --force
```

## Behavior notes

- seiri walks the project directory and respects `.gitignore` unless `--no-gitignore` is passed.
- Files are grouped by extension; see [Supported Languages](languages.md). If no supported files are found, seiri exits with an error.
- Large projects show a progress bar while parsing.
- Files that cannot be read or parsed are left out of the graph, and seiri prints a warning listing them (the first five, or all of them with `--verbose`).
- When an export file already exists, seiri asks before overwriting it unless `--force` is passed.
