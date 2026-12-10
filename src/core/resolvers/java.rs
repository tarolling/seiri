use super::LanguageResolver;
use crate::core::defs::Import;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// A project Java file.
struct ClassFile {
    /// The file's directory, relative to the project root.
    package_dir: PathBuf,
    path: PathBuf,
}

#[derive(Default)]
pub struct JavaResolver {
    /// Project Java files by class name (file stem), sorted by path
    classes: HashMap<String, Vec<ClassFile>>,
    /// Project Java files
    files: HashSet<PathBuf>,
    /// Directories holding project Java files, relative to the project root
    package_dirs: HashSet<PathBuf>,
}

impl JavaResolver {
    pub fn new() -> Self {
        Self::default()
    }

    fn package_path(package: &[&str]) -> PathBuf {
        package.iter().collect()
    }

    /// Finds the file declaring class `name` in `package`, matched against the end of
    /// each candidate's directory. Among several, the one sharing the longest leading
    /// path with `from_file` wins, so a module's own classes come first.
    fn find_class(&self, package: &[&str], name: &str, from_file: &Path) -> Option<&PathBuf> {
        let package = Self::package_path(package);
        let shared_prefix = |path: &Path| {
            path.components()
                .zip(from_file.components())
                .take_while(|(a, b)| a == b)
                .count()
        };

        let mut best: Option<(&PathBuf, usize)> = None;
        for class in self.classes.get(name)? {
            if !class.package_dir.ends_with(&package) {
                continue;
            }
            let shared = shared_prefix(&class.path);
            if best.is_none_or(|(_, best_shared)| shared > best_shared) {
                best = Some((&class.path, shared));
            }
        }
        best.map(|(path, _)| path)
    }

    /// Resolves a dotted name to a project file. A name that is not a class is retried
    /// without its last segment, so nested classes and static members resolve to the
    /// class that declares them. A single segment is a class in the default package.
    fn resolve_name(&self, name: &str, from_file: &Path) -> Option<PathBuf> {
        let name = name.strip_suffix(".*").unwrap_or(name);
        let segments: Vec<&str> = name.split('.').collect();

        if let [class] = segments[..] {
            let candidate = from_file.parent()?.join(format!("{class}.java"));
            return self.files.contains(&candidate).then_some(candidate);
        }

        (2..=segments.len()).rev().find_map(|len| {
            let (package, class) = segments[..len].split_at(len - 1);
            self.find_class(package, class[0], from_file).cloned()
        })
    }

    /// Whether `package` names a project directory holding Java files.
    fn is_package(&self, package: &str) -> bool {
        let package = Self::package_path(&package.split('.').collect::<Vec<_>>());
        self.package_dirs.iter().any(|dir| dir.ends_with(&package))
    }
}

impl LanguageResolver for JavaResolver {
    fn build_module_map(&mut self, files: &[PathBuf], project_root: &Path) {
        self.classes.clear();
        self.files.clear();
        self.package_dirs.clear();

        let mut files: Vec<&PathBuf> = files.iter().collect();
        files.sort();
        for path in files {
            let (Ok(relative), Some(name)) = (
                path.strip_prefix(project_root),
                path.file_stem().and_then(|stem| stem.to_str()),
            ) else {
                continue;
            };
            let package_dir = relative.parent().unwrap_or(Path::new("")).to_path_buf();

            self.files.insert(path.clone());
            self.package_dirs.insert(package_dir.clone());
            self.classes
                .entry(name.to_string())
                .or_default()
                .push(ClassFile {
                    package_dir,
                    path: path.clone(),
                });
        }
    }

    fn resolve_import(&self, import_path: &str, from_file: &Path) -> Option<PathBuf> {
        self.resolve_name(import_path, from_file)
    }

    fn is_local(&self, import: &Import, from_file: &Path) -> bool {
        let path = import.path();
        self.resolve_import(path, from_file).is_some()
            || path
                .strip_suffix(".*")
                .is_some_and(|package| self.is_package(package))
    }

    fn resolve_external_references(
        &self,
        references: &HashSet<String>,
        from_file: &Path,
    ) -> Vec<PathBuf> {
        references
            .iter()
            .filter_map(|reference| self.resolve_name(reference, from_file))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> PathBuf {
        PathBuf::from("/project")
    }

    /// Builds a resolver over `files`, given relative to the project root.
    fn resolver_for(files: &[&str]) -> JavaResolver {
        let files: Vec<PathBuf> = files.iter().map(|f| root().join(f)).collect();
        let mut resolver = JavaResolver::new();
        resolver.build_module_map(&files, &root());
        resolver
    }

    fn import(path: &str) -> Import {
        Import::new(path.to_string(), false)
    }

    fn references(names: &[&str]) -> HashSet<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    const MAIN: &str = "src/main/java/com/example";

    /// src/main/java/com/example/
    /// ├── App.java
    /// ├── model/User.java
    /// └── util/Strings.java
    fn maven_project() -> JavaResolver {
        resolver_for(&[
            &format!("{MAIN}/App.java"),
            &format!("{MAIN}/model/User.java"),
            &format!("{MAIN}/util/Strings.java"),
        ])
    }

    fn app() -> PathBuf {
        root().join(MAIN).join("App.java")
    }

    #[test]
    fn single_type_import_resolves_through_the_package_path() {
        let resolver = maven_project();

        assert!(resolver.is_local(&import("com.example.model.User"), &app()));
        assert_eq!(
            resolver.resolve_import("com.example.model.User", &app()),
            Some(root().join(MAIN).join("model/User.java"))
        );
    }

    #[test]
    fn nested_class_import_resolves_to_the_outer_class_file() {
        let resolver = maven_project();

        assert_eq!(
            resolver.resolve_import("com.example.model.User.Role", &app()),
            Some(root().join(MAIN).join("model/User.java"))
        );
    }

    #[test]
    fn static_imports_resolve_to_the_class_file() {
        let resolver = maven_project();
        let strings = Some(root().join(MAIN).join("util/Strings.java"));

        assert_eq!(
            resolver.resolve_import("com.example.util.Strings.join", &app()),
            strings
        );
        assert_eq!(
            resolver.resolve_import("com.example.util.Strings.*", &app()),
            strings
        );
        assert!(resolver.is_local(&import("com.example.util.Strings.*"), &app()));
    }

    #[test]
    fn package_wildcard_is_local_but_has_no_file() {
        let resolver = maven_project();

        assert!(resolver.is_local(&import("com.example.model.*"), &app()));
        assert_eq!(resolver.resolve_import("com.example.model.*", &app()), None);
    }

    #[test]
    fn library_imports_are_external() {
        let resolver = maven_project();

        for path in ["java.util.List", "java.util.*", "org.junit.Test"] {
            assert!(!resolver.is_local(&import(path), &app()), "{path}");
            assert_eq!(resolver.resolve_import(path, &app()), None, "{path}");
        }
    }

    #[test]
    fn package_path_must_be_inside_the_project() {
        // a project that itself lives under a `java/util` directory
        let root = PathBuf::from("/home/me/java/util");
        let mut resolver = JavaResolver::new();
        resolver.build_module_map(&[root.join("List.java"), root.join("Main.java")], &root);
        let from_file = root.join("Main.java");

        assert!(!resolver.is_local(&import("java.util.List"), &from_file));
        assert!(!resolver.is_local(&import("java.util.*"), &from_file));
        assert_eq!(resolver.resolve_import("java.util.List", &from_file), None);
    }

    #[test]
    fn duplicate_class_resolves_to_the_closest_module() {
        let resolver = resolver_for(&[
            "api/src/main/java/com/example/Config.java",
            "core/src/main/java/com/example/Config.java",
            "core/src/main/java/com/example/Engine.java",
        ]);
        let from_file = root().join("core/src/main/java/com/example/Engine.java");

        assert_eq!(
            resolver.resolve_import("com.example.Config", &from_file),
            Some(root().join("core/src/main/java/com/example/Config.java"))
        );
    }

    #[test]
    fn test_sources_reach_main_sources_in_the_same_package() {
        let resolver = resolver_for(&[
            &format!("{MAIN}/App.java"),
            "src/test/java/com/example/AppTest.java",
        ]);
        let from_file = root().join("src/test/java/com/example/AppTest.java");

        assert_eq!(
            resolver.resolve_external_references(&references(&["com.example.App"]), &from_file),
            [app()]
        );
    }

    #[test]
    fn references_resolve_only_to_project_classes() {
        let resolver = maven_project();
        let refs = references(&[
            "com.example.model.User",
            "com.example.String",
            "com.example.util.Strings.Builder",
        ]);

        let mut resolved = resolver.resolve_external_references(&refs, &app());
        resolved.sort();
        assert_eq!(
            resolved,
            [
                root().join(MAIN).join("model/User.java"),
                root().join(MAIN).join("util/Strings.java"),
            ]
        );
    }

    #[test]
    fn default_package_names_resolve_next_to_the_file() {
        let resolver = resolver_for(&["Main.java", "Helper.java", "other/Helper.java"]);

        assert_eq!(
            resolver
                .resolve_external_references(&references(&["Helper"]), &root().join("Main.java")),
            [root().join("Helper.java")]
        );
    }

    #[test]
    fn files_outside_the_module_map_are_not_resolved() {
        // e.g. gitignored files, which discovery never hands to the resolver
        let resolver = resolver_for(&[&format!("{MAIN}/App.java")]);

        assert!(!resolver.is_local(&import("com.example.model.User"), &app()));
        assert_eq!(
            resolver.resolve_import("com.example.model.User", &app()),
            None
        );
    }
}
