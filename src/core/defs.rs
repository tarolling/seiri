use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::LazyLock;
use tiny_skia::Color;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Language {
    Python,
    Rust,
    TypeScript,
    Cpp,
    Java,
}

impl Language {
    /// Returns all file extensions that indicate this language
    #[inline(always)]
    pub fn extensions(&self) -> &'static [&'static str] {
        match self {
            Language::Python => &["py"],
            Language::Rust => &["rs"],
            Language::TypeScript => &["ts"],
            Language::Cpp => &["cpp", "cc", "cxx", "c++", "h", "hpp", "hxx", "h++"],
            Language::Java => &["java"],
        }
    }

    /// Try to detect the language from a file extension or config file name
    pub fn from_file(filename: &str) -> Option<Self> {
        static EXTENSION_MAP: LazyLock<HashMap<&'static str, Language>> = LazyLock::new(|| {
            let mut map = HashMap::new();
            for lang in &[
                Language::Python,
                Language::Rust,
                Language::TypeScript,
                Language::Cpp,
                Language::Java,
            ] {
                for extension in lang.extensions() {
                    map.insert(*extension, *lang);
                }
            }
            map
        });

        let ext = filename.split('.').next_back().unwrap_or(filename);
        EXTENSION_MAP.get(ext).copied()
    }

    #[allow(clippy::wrong_self_convention)]
    #[inline(always)]
    pub fn to_string(&self) -> &'static str {
        match self {
            Language::Python => "Python",
            Language::Rust => "Rust",
            Language::TypeScript => "TypeScript",
            Language::Cpp => "C++",
            Language::Java => "Java",
        }
    }

    /// Returns the color associated with this language (in hex format)
    #[inline(always)]
    pub fn color(&self) -> &'static str {
        match self {
            Language::Python => "#FFD43B",
            Language::Rust => "#DEA584",
            Language::TypeScript => "#007ACC",
            Language::Cpp => "#00599C",
            Language::Java => "#B07219",
        }
    }

    /// Returns the color associated with this language (in RGBA format)
    #[inline(always)]
    pub fn color_rgba(&self) -> Color {
        match self {
            Language::Python => Color::from_rgba(1.0, 212.0 / 255.0, 59.0 / 255.0, 1.0).unwrap(),
            Language::Rust => {
                Color::from_rgba(222.0 / 255.0, 165.0 / 255.0, 132.0 / 255.0, 1.0).unwrap()
            }
            Language::TypeScript => {
                Color::from_rgba(0.0, 122.0 / 255.0, 204.0 / 255.0, 1.0).unwrap()
            }
            Language::Cpp => Color::from_rgba(0.0, 89.0 / 255.0, 156.0 / 255.0, 1.0).unwrap(),
            Language::Java => {
                Color::from_rgba(176.0 / 255.0, 114.0 / 255.0, 25.0 / 255.0, 1.0).unwrap()
            }
        }
    }
}

#[derive(Debug, Clone, Hash, PartialEq, Eq)]
pub struct Import {
    path: String,
    is_local: bool,
}

impl Import {
    pub fn new(path: String, is_local: bool) -> Self {
        Import { path, is_local }
    }

    /// Get the import path
    #[inline(always)]
    pub fn path(&self) -> &str {
        &self.path
    }

    /// Check if this import is local (within the same project)
    /// or external (from another project or library)
    #[inline(always)]
    pub fn is_local(&self) -> bool {
        self.is_local
    }
}

#[derive(Debug, Clone)]
pub struct FileNode {
    file: PathBuf,
    loc: u32,
    language: Language,
    /// List of imports with local/external classification
    imports: HashSet<Import>,
    /// List of function names defined in this file
    functions: HashSet<String>,
    /// List of container names (classes, structs, etc.) defined in this file
    containers: HashSet<String>,
    /// List of references to external functions/containers (as strings)
    external_references: HashSet<String>,
}

impl FileNode {
    pub fn new(
        file: PathBuf,
        loc: u32,
        language: Language,
        imports: HashSet<Import>,
        functions: HashSet<String>,
        containers: HashSet<String>,
        external_references: HashSet<String>,
    ) -> Self {
        FileNode {
            file,
            loc,
            language,
            imports,
            functions,
            containers,
            external_references,
        }
    }

    /// Replaces the file's imports.
    pub fn with_imports(mut self, imports: HashSet<Import>) -> Self {
        self.imports = imports;
        self
    }

    #[inline(always)]
    pub fn file(&self) -> &PathBuf {
        &self.file
    }

    #[inline(always)]
    pub fn loc(&self) -> u32 {
        self.loc
    }

    #[inline(always)]
    pub fn language(&self) -> &Language {
        &self.language
    }

    #[inline(always)]
    pub fn imports(&self) -> &HashSet<Import> {
        &self.imports
    }

    #[inline(always)]
    pub fn functions(&self) -> &HashSet<String> {
        &self.functions
    }

    #[inline(always)]
    pub fn containers(&self) -> &HashSet<String> {
        &self.containers
    }

    #[inline(always)]
    pub fn external_references(&self) -> &HashSet<String> {
        &self.external_references
    }
}

/// A node in the project graph, with edges to other nodes it references
#[derive(Debug, Clone)]
pub struct GraphNode {
    data: FileNode,
    /// Edges to other files (by file path)
    edges: Vec<PathBuf>,
}

impl GraphNode {
    pub fn new(data: FileNode, edges: Vec<PathBuf>) -> Self {
        GraphNode { data, edges }
    }

    #[inline(always)]
    pub fn data(&self) -> &FileNode {
        &self.data
    }

    #[inline(always)]
    pub fn edges(&self) -> &Vec<PathBuf> {
        self.edges.as_ref()
    }

    /// Calculate the normalized size for this node based on min/max LOC and betweenness centrality
    /// Returns a value between min_size and max_size
    pub fn calculate_size(
        &self,
        min_loc: u32,
        max_loc: u32,
        min_size: f32,
        max_size: f32,
        betweenness: Option<f64>,
    ) -> f32 {
        // Calculate base size from LOC
        let base_size = if max_loc == min_loc {
            (min_size + max_size) / 2.0
        } else {
            let loc = self.data.loc();
            let normalized = (loc - min_loc) as f32 / (max_loc - min_loc) as f32;
            min_size + normalized * (max_size - min_size)
        };

        // Adjust size based on betweenness centrality if available
        betweenness.map_or(base_size, |betweenness_score| {
            // Increase size by up to 40% based on betweenness centrality
            base_size * (1.0 + betweenness_score as f32 * 0.4)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn java_files_are_detected_by_extension() {
        assert_eq!(Language::from_file("Main.java"), Some(Language::Java));
        assert_eq!(
            Language::from_file("src/com/example/App.java"),
            Some(Language::Java)
        );
        assert_eq!(Language::Java.to_string(), "Java");
    }

    #[test]
    fn java_hex_and_rgba_colors_agree() {
        assert_eq!(Language::Java.color(), "#B07219");
        let rgba = Language::Java.color_rgba();
        let to_byte = |channel: f32| (channel * 255.0).round() as u8;
        assert_eq!(
            (
                to_byte(rgba.red()),
                to_byte(rgba.green()),
                to_byte(rgba.blue())
            ),
            (0xB0, 0x72, 0x19)
        );
    }
}
