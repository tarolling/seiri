# Interactive GUI

Running `seiri` (or `seiri --path <path>` for another project) opens the graph in a desktop window laid out like a code editor.

## Workbench

| Area | What it does |
| --- | --- |
| **Activity bar** (far left) | Switches the side bar between **Explorer** and **Analysis**. Clicking the active view hides the side bar. The book icon at the bottom opens this documentation in your browser. |
| **Explorer** | A filterable file tree of the project. Click a file to select it and center the graph on it. |
| **Analysis** | Project-wide metrics: dependency cycles, chokepoints, modularity, and communities. See [Graph Analysis](analysis.md). |
| **Graph canvas** | The dependency graph. Node color is the file's language; node size reflects its lines of code and how central it is. |
| **Details panel** (right) | Opens when a node is selected: line count, betweenness, community, cycle membership, the files it imports and is imported by, its functions and containers, and its local and external import statements. |
| **Status bar** (bottom) | Project name, file and dependency counts, the size of the largest cycle, and the modularity score (click these to open the relevant side bar view), plus the current layout, the zoom level, and the theme toggle. |

## Navigating the graph

- **Scroll** to zoom.
- **Drag** the background to pan, or drag a node to move it.
- **Click** a node to select it; click the background to clear the selection.

## Layouts

Click the layout name in the status bar to cycle through:

- **Force-Directed** (default): connected files pull together, unrelated files push apart.
- **Circular**: files evenly spaced on a circle.
- **Sugiyama**: a layered, hierarchical layout that follows the direction of the imports.

## Themes

The GUI follows your operating system's light or dark setting. Click the sun or moon icon in the status bar to switch.

## Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl+B` (`Cmd+B` on macOS) | Toggle the side bar |
| `F` | Fit the graph to the view |
| `Esc` | Clear the selection |
