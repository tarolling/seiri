# Exports

Use the `export` command to render the graph to an image, or to write it and its metrics as JSON, without opening a window:

```sh
seiri export graph.svg --path path/to/project
seiri export graph.png --path path/to/project
seiri export graph.jpg --path path/to/project
seiri export graph.json --path path/to/project
```

The format is chosen by the extension, ignoring case:

| Extension | Format |
| --- | --- |
| `.svg` | Scalable vector graphic |
| `.png` | Raster image |
| `.jpg`, `.jpeg` | Raster image, highest quality |
| `.json` | [JSON report](#json-report) of the graph and its analysis |

## What is drawn

- A 1200×900 canvas with every file placed on a circle.
- Edges as arrows from the importing file to the imported file.
- Nodes colored by language and sized by lines of code.
- A legend of the languages found in the project.

Image exports always use the circular layout and do not include the analysis metrics shown in the GUI; export JSON to get those. If the project has no files to draw, no image is written.

## JSON report

A `.json` export holds the same data the GUI analyzes, for scripts and CI:

```json
{
  "schema_version": 1,
  "nodes": [
    { "path": "models.py", "language": "Python", "loc": 10, "betweenness": 0.05, "community": 1 }
  ],
  "edges": [
    { "from": "models.py", "to": "views.py" }
  ],
  "cycles": [
    ["models.py", "views.py"]
  ],
  "community_count": 3,
  "modularity": { "louvain": 0.3, "directory": 0.22 }
}
```

| Field | Meaning |
| --- | --- |
| `schema_version` | Version of this layout. It changes only when the layout does. |
| `nodes` | Every file, with its language, lines of code, normalized [betweenness centrality](analysis.md) (0 to 1), and Louvain community id. |
| `edges` | Every resolved import, from the importing file to the imported file. |
| `cycles` | Groups of files that import each other, directly or indirectly (strongly connected components with more than one file). |
| `community_count` | Number of Louvain communities. |
| `modularity` | Louvain Q and Directory Q, as described in [Graph Analysis](analysis.md). |

Paths are relative to the project directory (or, when `--path` names a file, to that file's directory) and always use `/`. Lists are sorted and metrics are rounded to six decimal places, so the same project produces the same file on every platform, which makes reports easy to diff and commit. Unlike images, a JSON report is written even when the graph is empty.

## Overwriting

If the output file already exists, seiri asks for confirmation. Pass `-f`/`--force` to overwrite without asking, for example in scripts.
