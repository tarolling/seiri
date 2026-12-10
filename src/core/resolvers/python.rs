use super::LanguageResolver;
use crate::core::defs::Import;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct PythonResolver {
    /// Project root directory
    project_root: PathBuf,
    /// Python files in the project
    modules: HashSet<PathBuf>,
    /// Directories holding project Python files, which may be namespace packages
    packages: HashSet<PathBuf>,
}

impl PythonResolver {
    pub fn new() -> Self {
        Self::default()
    }

    /// Directories an absolute import is searched from, highest priority first.
    fn search_roots(&self, from_file: &Path) -> Vec<PathBuf> {
        let mut roots = vec![self.project_root.clone(), self.project_root.join("src")];
        if let Some(parent) = from_file.parent()
            && !roots.iter().any(|root| root == parent)
        {
            roots.push(parent.to_path_buf());
        }
        roots
    }

    /// Joins the segments of a dotted module path (e.g. `a.b`) onto `base`.
    fn module_dir(base: &Path, module: &str) -> PathBuf {
        let mut path = base.to_path_buf();
        path.extend(module.split('.'));
        path
    }

    /// Finds the file for `module` under `base`: `a/b.py` or the package `a/b/__init__.py`.
    fn module_file(&self, base: &Path, module: &str) -> Option<PathBuf> {
        if module.is_empty() {
            return None;
        }
        let path = Self::module_dir(base, module);
        [path.with_extension("py"), path.join("__init__.py")]
            .into_iter()
            .find(|candidate| self.modules.contains(candidate))
    }

    /// Resolves an absolute import path (e.g., `my_app.utils`) from the search roots
    fn resolve_absolute(&self, import_path: &str, from_file: &Path) -> Option<PathBuf> {
        self.search_roots(from_file)
            .iter()
            .find_map(|root| self.module_file(root, import_path))
    }

    /// Resolves a relative import path (e.g., `.utils` or `..api.routes`) from the file's location
    fn resolve_relative(&self, import_path: &str, from_file: &Path) -> Option<PathBuf> {
        let module_spec = import_path.trim_start_matches('.');
        let relative_level = import_path.len() - module_spec.len();

        // One leading dot is the file's own package; each further dot goes up a level
        let mut base_dir = from_file.parent()?.to_path_buf();
        for _ in 1..relative_level {
            base_dir.pop();
        }

        // An empty module_spec names the package itself (e.g., from . import foo)
        if module_spec.is_empty() {
            let init_path = base_dir.join("__init__.py");
            return self.modules.contains(&init_path).then_some(init_path);
        }

        self.module_file(&base_dir, module_spec)
    }

    /// Whether `import_path` names a namespace package: a project directory without `__init__.py`.
    fn is_namespace_package(&self, import_path: &str, from_file: &Path) -> bool {
        self.search_roots(from_file)
            .iter()
            .any(|root| self.packages.contains(&Self::module_dir(root, import_path)))
    }
}

impl LanguageResolver for PythonResolver {
    fn build_module_map(&mut self, files: &[PathBuf], project_root: &Path) {
        self.project_root = project_root.to_path_buf();
        self.modules.clear();
        self.packages.clear();

        for file in files.iter().filter(|file| file.starts_with(project_root)) {
            self.modules.insert(file.clone());
            for dir in file.ancestors().skip(1) {
                if dir == project_root || !self.packages.insert(dir.to_path_buf()) {
                    break;
                }
            }
        }
    }

    fn resolve_import(&self, import_path: &str, from_file: &Path) -> Option<PathBuf> {
        if import_path.starts_with('.') {
            self.resolve_relative(import_path, from_file)
        } else {
            self.resolve_absolute(import_path, from_file)
        }
    }

    fn is_local(&self, import: &Import, from_file: &Path) -> bool {
        let path = import.path();
        path.starts_with('.')
            || self.resolve_absolute(path, from_file).is_some()
            || self.is_namespace_package(path, from_file)
    }

    fn resolve_external_references(
        &self,
        _references: &HashSet<String>,
        _from_file: &Path,
    ) -> Vec<PathBuf> {
        // We rely on explicit imports for the dependency graph
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> PathBuf {
        PathBuf::from("/project")
    }

    /// Builds a resolver over `files`, given relative to the project root.
    fn resolver_for(files: &[&str]) -> PythonResolver {
        let files: Vec<PathBuf> = files.iter().map(|f| root().join(f)).collect();
        let mut resolver = PythonResolver::new();
        resolver.build_module_map(&files, &root());
        resolver
    }

    fn absolute(path: &str) -> Import {
        Import::new(path.to_string(), false)
    }

    /// /
    /// ├── main.py
    /// ├── utils.py
    /// └── api/
    ///     ├── __init__.py
    ///     └── routes.py
    fn sample_project() -> PythonResolver {
        resolver_for(&["main.py", "utils.py", "api/__init__.py", "api/routes.py"])
    }

    #[test]
    fn test_resolve_absolute_imports() {
        let resolver = sample_project();
        let from_file = root().join("main.py");

        let resolved = resolver.resolve_import("utils", &from_file);
        assert_eq!(resolved, Some(root().join("utils.py")));

        let resolved = resolver.resolve_import("api", &from_file);
        assert_eq!(resolved, Some(root().join("api/__init__.py")));

        let resolved = resolver.resolve_import("api.routes", &from_file);
        assert_eq!(resolved, Some(root().join("api/routes.py")));
    }

    #[test]
    fn test_resolve_relative_imports() {
        let resolver = sample_project();
        let from_file = root().join("api/routes.py");

        // `from . import ...` names the current package's __init__.py
        let resolved = resolver.resolve_import(".", &from_file);
        assert_eq!(resolved, Some(root().join("api/__init__.py")));

        let resolved = resolver.resolve_import("..utils", &from_file);
        assert_eq!(resolved, Some(root().join("utils.py")));
    }

    #[test]
    fn test_import_non_existent_module() {
        let resolver = sample_project();
        let from_file = root().join("main.py");

        assert_eq!(
            resolver.resolve_import("non_existent.module", &from_file),
            None
        );
        assert_eq!(resolver.resolve_import(".non_existent", &from_file), None);
    }

    #[test]
    fn test_relative_import_rejects_parent_traversal() {
        let mut resolver = PythonResolver::new();
        let outside = PathBuf::from("/outside.py");
        resolver.build_module_map(&[root().join("api/routes.py"), outside], &root());

        let resolved = resolver.resolve_import("...outside", &root().join("api/routes.py"));
        assert_eq!(resolved, None);
    }

    #[test]
    fn files_outside_the_module_map_are_not_resolved() {
        // e.g. gitignored files, which discovery never hands to the resolver
        let resolver = resolver_for(&["main.py"]);

        assert_eq!(
            resolver.resolve_import("ignored", &root().join("main.py")),
            None
        );
    }

    #[test]
    fn submodule_of_namespace_package_is_local_and_resolves() {
        let resolver = resolver_for(&["main.py", "pkg/helpers.py"]);
        let from_file = root().join("main.py");

        assert!(resolver.is_local(&absolute("pkg.helpers"), &from_file));
        assert_eq!(
            resolver.resolve_import("pkg.helpers", &from_file),
            Some(root().join("pkg/helpers.py"))
        );
    }

    #[test]
    fn root_module_imported_from_a_package_is_local_and_resolves() {
        let resolver = resolver_for(&["main.py", "pkg/__init__.py", "pkg/helpers.py"]);
        let from_file = root().join("pkg/helpers.py");

        assert!(resolver.is_local(&absolute("main"), &from_file));
        assert_eq!(
            resolver.resolve_import("main", &from_file),
            Some(root().join("main.py"))
        );
    }

    #[test]
    fn locality_needs_the_whole_dotted_path_not_one_segment() {
        let resolver = resolver_for(&["tools/run.py", "tools/decoder.py"]);
        let from_file = root().join("tools/run.py");

        assert!(!resolver.is_local(&absolute("json.decoder"), &from_file));
        assert_eq!(resolver.resolve_import("json.decoder", &from_file), None);
    }

    #[test]
    fn unknown_absolute_import_is_external() {
        let resolver = sample_project();

        assert!(!resolver.is_local(&absolute("requests"), &root().join("main.py")));
    }

    #[test]
    fn relative_imports_are_always_local() {
        let resolver = sample_project();
        let relative = Import::new(".missing".to_string(), true);

        assert!(resolver.is_local(&relative, &root().join("api/routes.py")));
    }

    #[test]
    fn src_layout_resolves_from_the_src_directory() {
        let resolver = resolver_for(&["src/mypkg/__init__.py", "src/mypkg/a.py", "src/mypkg/b.py"]);
        let from_file = root().join("src/mypkg/a.py");

        assert!(resolver.is_local(&absolute("mypkg.b"), &from_file));
        assert_eq!(
            resolver.resolve_import("mypkg.b", &from_file),
            Some(root().join("src/mypkg/b.py"))
        );
    }

    #[test]
    fn script_sibling_resolves_from_the_importing_directory() {
        let resolver = resolver_for(&["scripts/run.py", "scripts/util.py"]);
        let from_file = root().join("scripts/run.py");

        assert!(resolver.is_local(&absolute("util"), &from_file));
        assert_eq!(
            resolver.resolve_import("util", &from_file),
            Some(root().join("scripts/util.py"))
        );
    }

    #[test]
    fn project_root_wins_over_the_importing_directory() {
        let resolver = resolver_for(&["util.py", "scripts/run.py", "scripts/util.py"]);

        assert_eq!(
            resolver.resolve_import("util", &root().join("scripts/run.py")),
            Some(root().join("util.py"))
        );
    }

    #[test]
    fn namespace_package_is_local_but_has_no_file() {
        let resolver = resolver_for(&["main.py", "pkg/helpers.py"]);
        let from_file = root().join("main.py");

        assert!(resolver.is_local(&absolute("pkg"), &from_file));
        assert_eq!(resolver.resolve_import("pkg", &from_file), None);
    }
}
