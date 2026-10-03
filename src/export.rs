use crate::core::defs::{GraphNode, Language};
use crate::report::GraphReport;
use font_kit::family_name::FamilyName;
use font_kit::source::SystemSource;
use fontdue::{Font, FontSettings};
use image::ExtendedColorType;
use image::codecs::jpeg::JpegEncoder;
use std::collections::{HashMap, HashSet};
use std::f32;
use std::fmt;
use std::fs::File;
use std::io::Write;
use std::path::Path;
use svg::Document;
use svg::node::element::{Circle, Line, Marker, Text, Title, path::Data};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Shader, Stroke, Transform};

const CANVAS_WIDTH: f32 = 1200.0;
const CANVAS_HEIGHT: f32 = 900.0;
const MIN_NODE_RADIUS: f32 = 20.0;
const MAX_NODE_RADIUS: f32 = 40.0;
const MARGIN: f32 = 50.0;

/// The languages to draw in the legend, in a fixed order.
///
/// Iterating the `HashSet` directly yields a different order on every run,
/// which makes repeated exports of the same graph differ byte for byte.
fn legend_order(detected_languages: &HashSet<Language>) -> Vec<Language> {
    let mut languages: Vec<Language> = detected_languages.iter().copied().collect();
    languages.sort_by_key(|language| language.to_string());
    languages
}

/// A file format the graph can be exported to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Svg,
    Png,
    Jpeg,
    /// A [`GraphReport`] of the graph and its analysis.
    Json,
}

impl ExportFormat {
    /// Picks the format from the extension of `path`, ignoring case.
    pub fn from_path(path: &Path) -> Result<Self, String> {
        let extension = path
            .extension()
            .and_then(|extension| extension.to_str())
            .map(str::to_ascii_lowercase);
        match extension.as_deref() {
            Some("svg") => Ok(Self::Svg),
            Some("png") => Ok(Self::Png),
            Some("jpg" | "jpeg") => Ok(Self::Jpeg),
            Some("json") => Ok(Self::Json),
            _ => Err(format!(
                "Unsupported output format: {} (expected .svg, .png, .jpg, .jpeg or .json)",
                path.display()
            )),
        }
    }
}

impl fmt::Display for ExportFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Svg => "SVG",
            Self::Png => "PNG",
            Self::Jpeg => "JPEG",
            Self::Json => "JSON",
        })
    }
}

/// Exports the graph to `output_path` in the given format.
///
/// JSON paths are written relative to `project_root`.
pub fn export_graph(
    format: ExportFormat,
    graph_nodes: &[GraphNode],
    project_root: &Path,
    output_path: &Path,
    detected_languages: HashSet<Language>,
) -> Result<(), String> {
    match format {
        ExportFormat::Svg => export_graph_as_svg(graph_nodes, output_path, detected_languages),
        ExportFormat::Png => export_graph_as_png(graph_nodes, output_path, detected_languages),
        ExportFormat::Jpeg => export_graph_as_jpeg(graph_nodes, output_path, detected_languages),
        ExportFormat::Json => export_graph_as_json(graph_nodes, project_root, output_path),
    }
}

/// Writes a [`GraphReport`] of the graph to `output_path`, even when the graph is empty.
pub fn export_graph_as_json(
    graph_nodes: &[GraphNode],
    project_root: &Path,
    output_path: &Path,
) -> Result<(), String> {
    let json = GraphReport::build(graph_nodes, project_root).to_json();
    std::fs::write(output_path, json).map_err(|e| e.to_string())
}

pub fn export_graph_as_svg(
    graph_nodes: &[GraphNode],
    output_path: &Path,
    detected_languages: HashSet<Language>,
) -> Result<(), String> {
    if graph_nodes.is_empty() {
        return Ok(());
    }

    // Calculate layout (similar to GUI layout)
    let radius = (CANVAS_HEIGHT - 2.0 * MARGIN).min(CANVAS_WIDTH - 2.0 * MARGIN) * 0.4;
    let center_x = CANVAS_WIDTH / 2.0;
    let center_y = CANVAS_HEIGHT / 2.0;
    let n = graph_nodes.len();

    // Calculate min/max LOC for node size normalization
    let min_loc = graph_nodes
        .iter()
        .map(|n| n.data().loc())
        .min()
        .unwrap_or(0);
    let max_loc = graph_nodes
        .iter()
        .map(|n| n.data().loc())
        .max()
        .unwrap_or(0);

    // Calculate node positions
    let mut positions = HashMap::new();
    for (i, node) in graph_nodes.iter().enumerate() {
        let angle = (i as f32) * (2.0 * std::f32::consts::PI / n as f32);
        let x = center_x + radius * angle.cos();
        let y = center_y + radius * angle.sin();
        positions.insert(node.data().file(), (x, y));
    }

    // Create SVG document
    let mut document = Document::new()
        .set("width", CANVAS_WIDTH)
        .set("height", CANVAS_HEIGHT)
        .set("viewBox", (0, 0, CANVAS_WIDTH as i32, CANVAS_HEIGHT as i32))
        .set("style", "background-color: white");

    // Add arrow marker definition
    let marker = Marker::new()
        .set("id", "arrowhead")
        .set("markerWidth", 10)
        .set("markerHeight", 7)
        .set("refX", 10)
        .set("refY", 3.5)
        .set("orient", "auto");

    let path = Data::new()
        .move_to((0, 0))
        .line_to((10, 3.5))
        .line_to((0, 7))
        .close();

    let arrow = svg::node::element::Path::new()
        .set("d", path)
        .set("fill", "lightblue");

    document = document.add(marker.add(arrow));

    // Add edges first (so they appear under nodes)
    for node in graph_nodes {
        let (start_x, start_y) = positions.get(node.data().file()).unwrap();

        for edge in node.edges() {
            if let Some((end_x, end_y)) = positions.get(edge) {
                // Add the edge with the arrow marker
                let edge = Line::new()
                    .set("x1", *start_x)
                    .set("y1", *start_y)
                    .set("x2", *end_x)
                    .set("y2", *end_y)
                    .set("stroke", "lightblue")
                    .set("stroke-width", 2)
                    .set("marker-end", "url(#arrowhead)");
                document = document.add(edge);
            }
        }
    }

    // Add nodes with labels
    for node in graph_nodes {
        let (x, y) = positions.get(node.data().file()).unwrap();
        let radius = node.calculate_size(min_loc, max_loc, MIN_NODE_RADIUS, MAX_NODE_RADIUS, None);

        // Node circle
        let circle = Circle::new()
            .set("cx", *x)
            .set("cy", *y)
            .set("r", radius)
            .set("fill", node.data().language().color())
            .set("stroke", "black")
            .set("stroke-width", 2);

        // Add title for hover tooltip
        let title = Title::new(
            node.data()
                .file()
                .file_name()
                .map(|name| name.to_string_lossy())
                .unwrap_or_default(),
        );
        let circle_with_title = circle.add(title);
        document = document.add(circle_with_title);

        // Node label
        if let Some(name) = node.data().file().file_stem()
            && let Some(name_str) = name.to_str()
        {
            let label = Text::new(name_str)
                .set("x", *x)
                .set("y", *y)
                .set("text-anchor", "middle")
                .set("dominant-baseline", "middle")
                .set("font-family", "Arial")
                .set("font-size", 12)
                .set("fill", "black");
            document = document.add(label);
        }
    }

    // Add legend
    let legend_y = MARGIN;
    let legend_x = MARGIN;
    let legend_spacing = 25.0;

    for (i, lang) in legend_order(&detected_languages).iter().enumerate() {
        let y = legend_y + (i as f32 * legend_spacing);

        // Legend dot
        let dot = Circle::new()
            .set("cx", legend_x)
            .set("cy", y)
            .set("r", 6)
            .set("fill", lang.color())
            .set("stroke", "black")
            .set("stroke-width", 1);
        document = document.add(dot);

        // Legend text
        let text = Text::new(lang.to_string())
            .set("x", legend_x + 15.0)
            .set("y", y)
            .set("dominant-baseline", "middle")
            .set("font-family", "Arial")
            .set("font-size", 12);
        document = document.add(text);
    }

    // Save to file
    let mut file = File::create(output_path).map_err(|e| e.to_string())?;
    file.write_all(document.to_string().as_bytes())
        .map_err(|e| e.to_string())?;

    Ok(())
}

pub fn export_graph_as_png(
    graph_nodes: &[GraphNode],
    output_path: &Path,
    detected_languages: HashSet<Language>,
) -> Result<(), String> {
    if graph_nodes.is_empty() {
        return Ok(());
    }

    let pixmap = render_graph_pixmap(graph_nodes, detected_languages)?;
    pixmap.save_png(output_path).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn export_graph_as_jpeg(
    graph_nodes: &[GraphNode],
    output_path: &Path,
    detected_languages: HashSet<Language>,
) -> Result<(), String> {
    if graph_nodes.is_empty() {
        return Ok(());
    }

    let pixmap = render_graph_pixmap(graph_nodes, detected_languages)?;

    // jpeg encoder takes RGB so we drop alpha from pixmap
    let rgb_data: Vec<u8> = pixmap
        .data()
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|px| [px[0], px[1], px[2]])
        .collect();

    let file = File::create(output_path).map_err(|e| e.to_string())?;
    JpegEncoder::new_with_quality(file, 100)
        .encode(
            &rgb_data,
            pixmap.width(),
            pixmap.height(),
            ExtendedColorType::Rgb8,
        )
        .map_err(|e| e.to_string())?;

    Ok(())
}

/// Draw pixmap for PNG and JPEG exports.
fn render_graph_pixmap(
    graph_nodes: &[GraphNode],
    detected_languages: HashSet<Language>,
) -> Result<Pixmap, String> {
    let font = load_font()?;

    // Layout math (unchanged from SVG version)
    let radius = (CANVAS_HEIGHT - 2.0 * MARGIN).min(CANVAS_WIDTH - 2.0 * MARGIN) * 0.4;
    let center_x = CANVAS_WIDTH / 2.0;
    let center_y = CANVAS_HEIGHT / 2.0;
    let n = graph_nodes.len();

    let min_loc = graph_nodes
        .iter()
        .map(|n| n.data().loc())
        .min()
        .unwrap_or(0);
    let max_loc = graph_nodes
        .iter()
        .map(|n| n.data().loc())
        .max()
        .unwrap_or(0);

    let mut positions = HashMap::new();
    for (i, node) in graph_nodes.iter().enumerate() {
        let angle = (i as f32) * (2.0 * f32::consts::PI / n as f32);
        let x = center_x + radius * angle.cos();
        let y = center_y + radius * angle.sin();
        positions.insert(node.data().file(), (x, y));
    }

    // Create pixmap (white background)
    let mut pixmap =
        Pixmap::new(CANVAS_WIDTH as u32, CANVAS_HEIGHT as u32).ok_or("Failed to create pixmap")?;
    pixmap.fill(Color::WHITE);

    // Stroke paint for edges
    let mut edge_paint = Paint::default();
    edge_paint.set_color(Color::from_rgba8(173, 216, 230, 255));
    edge_paint.anti_alias = true;

    let stroke = Stroke {
        width: 2.0,
        ..Default::default()
    };

    // Draw edges
    for node in graph_nodes {
        let (sx, sy) = positions[node.data().file()];
        for edge in node.edges() {
            if let Some(&(ex, ey)) = positions.get(edge) {
                // Draw the main line
                let mut pb = PathBuilder::new();
                pb.move_to(sx, sy);
                pb.line_to(ex, ey);
                let path = pb.finish().unwrap();
                pixmap.stroke_path(&path, &edge_paint, &stroke, Transform::identity(), None);

                // Calculate arrow direction and points
                let dx = ex - sx;
                let dy = ey - sy;
                let length = (dx * dx + dy * dy).sqrt();
                if length > 0.0 {
                    let arrow_size = 10.0;
                    let arrow_angle = 0.5f32; // ~30 degrees in radians

                    // Normalize direction vector
                    let dir_x = dx / length;
                    let dir_y = dy / length;

                    // Calculate arrow tip position (pulled back from end point)
                    let tip_x = ex - dir_x * 20.0;
                    let tip_y = ey - dir_y * 20.0;

                    // Calculate arrow wing points
                    let left_x = tip_x
                        + arrow_size * (-dir_x * arrow_angle.cos() + dir_y * arrow_angle.sin());
                    let left_y = tip_y
                        + arrow_size * (-dir_x * arrow_angle.sin() - dir_y * arrow_angle.cos());
                    let right_x = tip_x
                        + arrow_size * (-dir_x * arrow_angle.cos() - dir_y * arrow_angle.sin());
                    let right_y = tip_y
                        + arrow_size * (dir_x * arrow_angle.sin() - dir_y * arrow_angle.cos());

                    // Draw arrowhead
                    let mut arrow_pb = PathBuilder::new();
                    arrow_pb.move_to(ex, ey);
                    arrow_pb.line_to(left_x, left_y);
                    arrow_pb.line_to(right_x, right_y);
                    arrow_pb.close();

                    if let Some(arrow_path) = arrow_pb.finish() {
                        pixmap.fill_path(
                            &arrow_path,
                            &edge_paint,
                            FillRule::Winding,
                            Transform::identity(),
                            None,
                        );
                    }
                }
            }
        }
    }

    // Draw nodes
    for node in graph_nodes {
        let (x, y) = positions[node.data().file()];
        let node_radius =
            node.calculate_size(min_loc, max_loc, MIN_NODE_RADIUS, MAX_NODE_RADIUS, None);

        // Circle fill
        let mut fill_paint = Paint::default();
        fill_paint.set_color(node.data().language().color_rgba());
        fill_paint.anti_alias = true;

        let circle_path = PathBuilder::from_circle(x, y, node_radius).unwrap();
        pixmap.fill_path(
            &circle_path,
            &fill_paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );

        // Circle stroke
        let mut stroke_paint = Paint::default();
        stroke_paint.set_color(Color::BLACK);
        pixmap.stroke_path(
            &circle_path,
            &stroke_paint,
            &Stroke {
                width: 2.0,
                ..Default::default()
            },
            Transform::identity(),
            None,
        );

        // Node label
        if let Some(name) = node.data().file().file_stem().and_then(|s| s.to_str()) {
            draw_text(&font, &mut pixmap, name, x, y, 12.0, false);
        }
    }

    let legend_x = MARGIN;
    let legend_y = MARGIN;
    let legend_spacing = 25.0;

    for (i, lang) in legend_order(&detected_languages).iter().enumerate() {
        let y = legend_y + (i as f32 * legend_spacing);

        // Legend dot
        let dot_path = PathBuilder::from_circle(legend_x, y, 6.0).unwrap();
        let mut dot_paint = Paint::default();
        dot_paint.set_color(lang.color_rgba());
        pixmap.fill_path(
            &dot_path,
            &dot_paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );

        // Dot border
        let mut border_paint = Paint::default();
        border_paint.set_color(Color::BLACK);
        pixmap.stroke_path(
            &dot_path,
            &border_paint,
            &Stroke {
                width: 1.0,
                ..Default::default()
            },
            Transform::identity(),
            None,
        );

        // Legend label
        draw_text(
            &font,
            &mut pixmap,
            lang.to_string(),
            legend_x + 15.0,
            y,
            12.0,
            true,
        );
    }

    Ok(pixmap)
}

fn draw_text(
    font: &Font,
    pixmap: &mut Pixmap,
    text: &str,
    x: f32,
    y: f32,
    size: f32,
    legends: bool,
) {
    let total_width: f32 = text
        .chars()
        .map(|ch| font.metrics(ch, size).advance_width)
        .sum();

    let max_height = text
        .chars()
        .map(|ch| font.metrics(ch, size).height)
        .max()
        .unwrap_or(0) as f32;

    // Try to center the text
    let mut cursor_x = x - total_width / 2.0;
    let mut baseline_y = y + max_height / 2.0;

    // No centering needed for legends
    if legends {
        cursor_x = x - 5.0;
        baseline_y = y + 5.0;
    }

    for ch in text.chars() {
        let (metrics, bitmap) = font.rasterize(ch, size);

        // Position for each glyph
        let draw_x = cursor_x + metrics.xmin as f32;
        let draw_y = baseline_y - (metrics.height as f32 + metrics.ymin as f32);

        for (i, alpha) in bitmap.iter().enumerate() {
            let px = (i % metrics.width) as f32;
            let py = (i / metrics.width) as f32;
            if *alpha > 0 {
                let color = Color::from_rgba(0.0, 0.0, 0.0, *alpha as f32 / 255.0).unwrap();
                pixmap.fill_rect(
                    Rect::from_xywh(draw_x + px, draw_y + py, 1.0, 1.0).unwrap(),
                    &Paint {
                        shader: Shader::SolidColor(color),
                        ..Default::default()
                    },
                    Transform::identity(),
                    None,
                );
            }
        }

        cursor_x += metrics.advance_width;
    }
}

/// Attempt to load Arial font, falling back to system font
fn load_font() -> Result<Font, String> {
    let source = SystemSource::new();

    // try Arial first; fall back to the best system sans-serif match
    let arial_data = source
        .select_by_postscript_name("Arial")
        .ok()
        .and_then(|handle| handle.load().ok())
        .and_then(|font| font.copy_font_data());

    let font_data = match arial_data {
        Some(data) => data.to_vec(),
        None => {
            let handle = source
                .select_best_match(
                    &[FamilyName::SansSerif],
                    &font_kit::properties::Properties::new(),
                )
                .map_err(|e| format!("Failed to load font: {}", e))?;
            handle
                .load()
                .map_err(|e| format!("Failed to load font: {}", e))?
                .copy_font_data()
                .ok_or_else(|| "Failed to copy system font data".to_string())?
                .to_vec()
        }
    };

    Ok(Font::from_bytes(font_data, FontSettings::default())?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::defs::FileNode;
    use std::path::PathBuf;
    use tempfile::TempDir;

    #[test]
    fn export_format_is_picked_by_extension() {
        let cases = [
            ("graph.svg", ExportFormat::Svg),
            ("graph.png", ExportFormat::Png),
            ("graph.jpg", ExportFormat::Jpeg),
            ("graph.jpeg", ExportFormat::Jpeg),
            ("GRAPH.SVG", ExportFormat::Svg),
            ("graph.Jpeg", ExportFormat::Jpeg),
            ("graph.json", ExportFormat::Json),
            ("Graph.JSON", ExportFormat::Json),
        ];
        for (name, expected) in cases {
            assert_eq!(
                ExportFormat::from_path(Path::new(name)),
                Ok(expected),
                "{name}"
            );
        }
    }

    #[test]
    fn export_format_rejects_unknown_or_missing_extensions() {
        for name in ["graph.txt", "graph", "svg", "graph.svg.bak"] {
            let error = ExportFormat::from_path(Path::new(name)).unwrap_err();
            assert!(error.contains("Unsupported output format"), "{error}");
        }
    }

    #[test]
    fn json_export_writes_the_graph_report() {
        use crate::core::defs::FileNode;

        let temp_dir = TempDir::new().unwrap();
        let root = temp_dir.path().join("project");
        let file_node = FileNode::new(
            root.join("a.py"),
            4,
            Language::Python,
            Default::default(),
            Default::default(),
            Default::default(),
            Default::default(),
        );
        let nodes = [GraphNode::new(file_node, Vec::new())];
        let output = temp_dir.path().join("graph.json");

        export_graph(ExportFormat::Json, &nodes, &root, &output, HashSet::new()).unwrap();

        let written = std::fs::read_to_string(&output).unwrap();
        assert_eq!(written, GraphReport::build(&nodes, &root).to_json());
    }

    #[test]
    fn json_export_of_an_empty_graph_still_writes_a_report() {
        let temp_dir = TempDir::new().unwrap();
        let output = temp_dir.path().join("empty.json");

        export_graph(
            ExportFormat::Json,
            &[],
            temp_dir.path(),
            &output,
            HashSet::new(),
        )
        .unwrap();

        assert!(
            std::fs::read_to_string(&output)
                .unwrap()
                .contains("\"nodes\": []")
        );
    }

    #[test]
    fn empty_graph_nodes_skip_file_creation() {
        let temp_dir = TempDir::new().unwrap();

        let svg_path = temp_dir.path().join("empty.svg");
        assert!(export_graph_as_svg(&[], &svg_path, HashSet::new()).is_ok());
        assert!(!svg_path.exists());

        let png_path = temp_dir.path().join("empty.png");
        assert!(export_graph_as_png(&[], &png_path, HashSet::new()).is_ok());
        assert!(!png_path.exists());

        let jpeg_path = temp_dir.path().join("empty.jpg");
        assert!(export_graph_as_jpeg(&[], &jpeg_path, HashSet::new()).is_ok());
        assert!(!jpeg_path.exists());
    }

    #[test]
    fn legend_order_is_sorted_and_stable() {
        let languages: HashSet<Language> = [
            Language::TypeScript,
            Language::Cpp,
            Language::Python,
            Language::Rust,
        ]
        .into_iter()
        .collect();

        // the same set must always produce the same legend, whatever order
        // the set itself happens to iterate in
        let first = legend_order(&languages);
        let second = legend_order(&languages);
        assert_eq!(first, second);
        assert_eq!(
            first,
            vec![
                Language::Cpp,
                Language::Python,
                Language::Rust,
                Language::TypeScript
            ]
        );
        assert!(legend_order(&HashSet::new()).is_empty());
    }

    /// The SVG for an unchanged graph must be byte-identical across runs,
    /// so a legend that follows `HashSet` iteration order cannot reorder.
    #[test]
    fn repeated_svg_exports_of_one_graph_are_byte_identical() {
        let dir = TempDir::new().unwrap();
        let languages: HashSet<Language> = [Language::Python, Language::Cpp, Language::Rust]
            .into_iter()
            .collect();
        let nodes = vec![
            GraphNode::new(
                FileNode::new(
                    PathBuf::from("alpha.cpp"),
                    10,
                    Language::Cpp,
                    HashSet::new(),
                    HashSet::new(),
                    HashSet::new(),
                    HashSet::new(),
                ),
                Vec::new(),
            ),
            GraphNode::new(
                FileNode::new(
                    PathBuf::from("beta.py"),
                    20,
                    Language::Python,
                    HashSet::new(),
                    HashSet::new(),
                    HashSet::new(),
                    HashSet::new(),
                ),
                Vec::new(),
            ),
            GraphNode::new(
                FileNode::new(
                    PathBuf::from("gamma.rs"),
                    30,
                    Language::Rust,
                    HashSet::new(),
                    HashSet::new(),
                    HashSet::new(),
                    HashSet::new(),
                ),
                Vec::new(),
            ),
        ];

        let mut exports = Vec::new();
        for run in 0..3 {
            let path = dir.path().join(format!("graph{run}.svg"));
            export_graph_as_svg(&nodes, &path, languages.clone()).unwrap();
            exports.push(std::fs::read_to_string(&path).unwrap());
        }

        assert_eq!(exports[0], exports[1]);
        assert_eq!(exports[1], exports[2]);
        // the legend lists the languages by name, in sorted order
        let cpp = exports[0].find("C++").unwrap();
        let python = exports[0].find("Python").unwrap();
        let rust = exports[0].find("Rust").unwrap();
        assert!(cpp < python && python < rust, "legend is not sorted");
    }
}
