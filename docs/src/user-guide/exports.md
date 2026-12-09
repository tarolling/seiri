# Image Exports

Use the `export` command to render the graph to an image without opening a window:

```sh
seiri export graph.svg --path path/to/project
seiri export graph.png --path path/to/project
seiri export graph.jpg --path path/to/project
```

The format is chosen by the extension:

| Extension | Format |
| --- | --- |
| `.svg` | Scalable vector graphic |
| `.png` | Raster image |
| `.jpg`, `.jpeg` | Raster image, highest quality |

## What is drawn

- A 1200×900 canvas with every file placed on a circle.
- Edges as arrows from the importing file to the imported file.
- Nodes colored by language and sized by lines of code.
- A legend of the languages found in the project.

Exports always use the circular layout and do not include the analysis metrics shown in the GUI. If the project has no files to draw, no image is written.

## Overwriting

If the output file already exists, seiri asks for confirmation. Pass `-f`/`--force` to overwrite without asking, for example in scripts.
