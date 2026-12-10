use crate::core::defs::{FileNode, Import, Language};
use crate::parsers::{advance, get_text, skip_children};
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::LazyLock;
use tree_sitter::{Node, Parser};
use tree_sitter_java as ts_java;

/// Node kinds this parser acts on, as numeric ids so the tree walk compares
/// `u16`s instead of node kind names.
struct JavaKinds {
    identifier: u16,
    type_identifier: u16,
    scoped_identifier: u16,
    scoped_type_identifier: u16,
    generic_type: u16,
    package_declaration: u16,
    import_declaration: u16,
    asterisk: u16,
    static_keyword: u16,
    class_declaration: u16,
    interface_declaration: u16,
    enum_declaration: u16,
    record_declaration: u16,
    annotation_type_declaration: u16,
    method_declaration: u16,
    type_parameter: u16,
    modifiers: u16,
    private_keyword: u16,
    method_invocation: u16,
    field_access: u16,
    annotation: u16,
    marker_annotation: u16,
}

impl JavaKinds {
    fn new() -> Self {
        let language: tree_sitter::Language = ts_java::LANGUAGE.into();
        let id = |kind: &str| language.id_for_node_kind(kind, true);
        let keyword = |kind: &str| language.id_for_node_kind(kind, false);
        JavaKinds {
            identifier: id("identifier"),
            type_identifier: id("type_identifier"),
            scoped_identifier: id("scoped_identifier"),
            scoped_type_identifier: id("scoped_type_identifier"),
            generic_type: id("generic_type"),
            package_declaration: id("package_declaration"),
            import_declaration: id("import_declaration"),
            asterisk: id("asterisk"),
            static_keyword: keyword("static"),
            class_declaration: id("class_declaration"),
            interface_declaration: id("interface_declaration"),
            enum_declaration: id("enum_declaration"),
            record_declaration: id("record_declaration"),
            annotation_type_declaration: id("annotation_type_declaration"),
            method_declaration: id("method_declaration"),
            type_parameter: id("type_parameter"),
            modifiers: id("modifiers"),
            private_keyword: keyword("private"),
            method_invocation: id("method_invocation"),
            field_access: id("field_access"),
            annotation: id("annotation"),
            marker_annotation: id("marker_annotation"),
        }
    }
}

/// Resolved once per process: looking ids up walks the grammar's symbol tables.
static KINDS: LazyLock<JavaKinds> = LazyLock::new(JavaKinds::new);

fn starts_uppercase(name: &str) -> bool {
    name.chars().next().is_some_and(char::is_uppercase)
}

/// Joins an `identifier` or `scoped_identifier` into a dotted name.
fn dotted_name(node: Node, code: &str, kinds: &JavaKinds) -> String {
    if node.kind_id() != kinds.scoped_identifier {
        return get_text(node, code);
    }
    let scope = node
        .child_by_field_name("scope")
        .map(|scope| dotted_name(scope, code, kinds))
        .unwrap_or_default();
    let name = node
        .child_by_field_name("name")
        .map(|name| get_text(name, code))
        .unwrap_or_default();
    if scope.is_empty() {
        name
    } else {
        format!("{scope}.{name}")
    }
}

/// Collects the type name segments of a `scoped_type_identifier`, skipping type arguments.
fn type_segments(node: Node, code: &str, kinds: &JavaKinds, segments: &mut Vec<String>) {
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        let id = child.kind_id();
        if id == kinds.type_identifier {
            segments.push(get_text(child, code));
        } else if id == kinds.scoped_type_identifier || id == kinds.generic_type {
            type_segments(child, code, kinds, segments);
        }
    }
}

/// One `import` line.
struct ImportDeclaration {
    /// The imported name as written, with a trailing `.*` for wildcards.
    path: String,
    is_static: bool,
    is_wildcard: bool,
}

fn import_declaration(node: Node, code: &str, kinds: &JavaKinds) -> Option<ImportDeclaration> {
    let mut name = None;
    let mut is_static = false;
    let mut is_wildcard = false;

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        let id = child.kind_id();
        if id == kinds.identifier || id == kinds.scoped_identifier {
            name = Some(dotted_name(child, code, kinds));
        } else if id == kinds.static_keyword {
            is_static = true;
        } else if id == kinds.asterisk {
            is_wildcard = true;
        }
    }

    let name = name.filter(|name| !name.is_empty())?;
    let path = if is_wildcard {
        format!("{name}.*")
    } else {
        name
    };
    Some(ImportDeclaration {
        path,
        is_static,
        is_wildcard,
    })
}

fn is_private(method: Node, kinds: &JavaKinds) -> bool {
    let mut cursor = method.walk();
    let Some(modifiers) = method
        .children(&mut cursor)
        .find(|child| child.kind_id() == kinds.modifiers)
    else {
        return false;
    };
    let mut cursor = modifiers.walk();
    modifiers
        .children(&mut cursor)
        .any(|modifier| modifier.kind_id() == kinds.private_keyword)
}

/// Type names a file uses, before they are qualified.
#[derive(Default)]
struct TypeUses {
    /// Unqualified names, such as `User`.
    simple: HashSet<String>,
    /// Dotted names, such as `com.example.User` or `Map.Entry`.
    qualified: HashSet<String>,
}

impl TypeUses {
    /// Records a name split into its dotted segments.
    fn add(&mut self, segments: &[String]) {
        match segments {
            [] => {}
            [name] => {
                self.simple.insert(name.clone());
            }
            [first, ..] => {
                self.qualified.insert(segments.join("."));
                // the first segment is a package (`com`) or an outer type (`Map`)
                if starts_uppercase(first) {
                    self.simple.insert(first.clone());
                }
            }
        }
    }
}

/// Qualifies the simple names a file uses by Java's scoping rules.
///
/// Names declared in the file or imported by a single-type import are dropped.
/// Every other simple name is qualified with the file's package (left bare in the
/// default package) and with each type-import-on-demand (`a.b.*`) package.
fn qualify(
    uses: TypeUses,
    package: Option<&str>,
    declared: &HashSet<String>,
    imported: &HashSet<String>,
    wildcard_packages: &HashSet<String>,
) -> HashSet<String> {
    let mut references = uses.qualified;
    for name in uses.simple {
        if declared.contains(&name) || imported.contains(&name) {
            continue;
        }
        for wildcard in wildcard_packages {
            references.insert(format!("{wildcard}.{name}"));
        }
        match package {
            Some(package) => references.insert(format!("{package}.{name}")),
            None => references.insert(name),
        };
    }
    references
}

pub fn parse_java_file<P: AsRef<Path>>(path: P) -> Option<FileNode> {
    let code = fs::read_to_string(&path).ok()?;
    let loc = code.matches("\n").count() as u32 + 1;

    let mut parser = Parser::new();
    parser.set_language(&ts_java::LANGUAGE.into()).ok()?;
    let tree = parser.parse(&code, None)?;

    let mut package = None;
    let mut imports = HashSet::new();
    let mut imported_names = HashSet::new();
    let mut wildcard_packages = HashSet::new();
    let mut functions = HashSet::new();
    let mut containers = HashSet::new();
    let mut type_parameters = HashSet::new();
    let mut uses = TypeUses::default();

    let kinds = &*KINDS;
    let mut cursor = tree.root_node().walk();

    loop {
        let node = cursor.node();
        let id = node.kind_id();
        let mut visit_children = true;

        if id == kinds.package_declaration {
            let mut children = node.walk();
            package = node
                .children(&mut children)
                .find(|child| {
                    child.kind_id() == kinds.identifier
                        || child.kind_id() == kinds.scoped_identifier
                })
                .map(|name| dotted_name(name, &code, kinds));
            visit_children = false;
        } else if id == kinds.import_declaration {
            if let Some(import) = import_declaration(node, &code, kinds) {
                if import.is_wildcard && !import.is_static {
                    wildcard_packages.insert(import.path.trim_end_matches(".*").to_string());
                } else if !import.is_wildcard && !import.is_static {
                    let name = import.path.rsplit('.').next().unwrap_or_default();
                    imported_names.insert(name.to_string());
                }
                imports.insert(Import::new(import.path, false));
            }
            visit_children = false;
        } else if id == kinds.class_declaration
            || id == kinds.interface_declaration
            || id == kinds.enum_declaration
            || id == kinds.record_declaration
            || id == kinds.annotation_type_declaration
        {
            if let Some(name) = node.child_by_field_name("name") {
                containers.insert(get_text(name, &code));
            }
        } else if id == kinds.method_declaration {
            if let Some(name) = node.child_by_field_name("name")
                && !is_private(node, kinds)
            {
                functions.insert(get_text(name, &code));
            }
        } else if id == kinds.type_parameter {
            let mut children = node.walk();
            if let Some(name) = node
                .children(&mut children)
                .find(|child| child.kind_id() == kinds.type_identifier)
            {
                type_parameters.insert(get_text(name, &code));
            }
        } else if id == kinds.type_identifier {
            uses.add(&[get_text(node, &code)]);
        } else if id == kinds.scoped_type_identifier {
            let mut segments = Vec::new();
            type_segments(node, &code, kinds, &mut segments);
            uses.add(&segments);
            visit_children = false;
        } else if id == kinds.method_invocation || id == kinds.field_access {
            // `Util.run()` or `Limits.MAX`: a capitalized target is a type, not a variable
            if let Some(object) = node.child_by_field_name("object")
                && object.kind_id() == kinds.identifier
            {
                let name = get_text(object, &code);
                if starts_uppercase(&name) {
                    uses.add(&[name]);
                }
            }
        } else if (id == kinds.annotation || id == kinds.marker_annotation)
            && let Some(name) = node.child_by_field_name("name")
        {
            let name = dotted_name(name, &code, kinds);
            let segments: Vec<String> = name.split('.').map(str::to_string).collect();
            uses.add(&segments);
        }

        let more = if visit_children {
            advance(&mut cursor)
        } else {
            skip_children(&mut cursor)
        };
        if !more {
            break;
        }
    }

    let declared: HashSet<String> = containers.union(&type_parameters).cloned().collect();
    let external_references = qualify(
        uses,
        package.as_deref(),
        &declared,
        &imported_names,
        &wildcard_packages,
    );

    Some(FileNode::new(
        path.as_ref().to_path_buf(),
        loc,
        Language::Java,
        imports,
        functions,
        containers,
        external_references,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    /// Parses `content` as a Java file.
    fn parse(content: &str) -> FileNode {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("Test.java");
        fs::write(&path, content).unwrap();
        parse_java_file(&path).unwrap()
    }

    fn imports(node: &FileNode) -> Vec<&str> {
        let mut paths: Vec<&str> = node.imports().iter().map(|i| i.path()).collect();
        paths.sort();
        paths
    }

    fn references(node: &FileNode) -> Vec<&str> {
        let mut refs: Vec<&str> = node
            .external_references()
            .iter()
            .map(String::as_str)
            .collect();
        refs.sort();
        refs
    }

    fn set(items: &[&str]) -> HashSet<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn every_dispatched_node_kind_resolves_to_an_id() {
        // an unknown kind would resolve to 0 and silently collide with the others
        for id in [
            KINDS.identifier,
            KINDS.type_identifier,
            KINDS.scoped_identifier,
            KINDS.scoped_type_identifier,
            KINDS.generic_type,
            KINDS.package_declaration,
            KINDS.import_declaration,
            KINDS.asterisk,
            KINDS.static_keyword,
            KINDS.class_declaration,
            KINDS.interface_declaration,
            KINDS.enum_declaration,
            KINDS.record_declaration,
            KINDS.annotation_type_declaration,
            KINDS.method_declaration,
            KINDS.type_parameter,
            KINDS.modifiers,
            KINDS.private_keyword,
            KINDS.method_invocation,
            KINDS.field_access,
            KINDS.annotation,
            KINDS.marker_annotation,
        ] {
            assert_ne!(id, 0);
        }
    }

    #[test]
    fn imports_are_recorded_as_written_and_left_for_the_resolver() {
        let node = parse(
            "package app;\n\
             import com.example.model.User;\n\
             import com.example.util.*;\n\
             import static com.example.Strings.join;\n\
             import static com.example.Numbers.*;\n\
             class Test {}\n",
        );

        assert_eq!(
            imports(&node),
            [
                "com.example.Numbers.*",
                "com.example.Strings.join",
                "com.example.model.User",
                "com.example.util.*",
            ]
        );
        assert!(node.imports().iter().all(|i| !i.is_local()));
    }

    #[test]
    fn every_kind_of_type_declaration_is_a_container() {
        let node = parse(
            "class Outer {\n\
             \x20   static class Inner {}\n\
             \x20   interface Callback {}\n\
             }\n\
             enum Color { RED }\n\
             record Point(int x, int y) {}\n\
             @interface Marker {}\n",
        );

        assert_eq!(
            node.containers(),
            &set(&["Outer", "Inner", "Callback", "Color", "Point", "Marker"])
        );
    }

    #[test]
    fn private_methods_are_not_functions() {
        let node = parse(
            "class Test {\n\
             \x20   public void open() {}\n\
             \x20   void close() {}\n\
             \x20   static int count() { return 0; }\n\
             \x20   private void helper() {}\n\
             }\n",
        );

        assert_eq!(node.functions(), &set(&["open", "close", "count"]));
    }

    #[test]
    fn simple_type_names_are_qualified_with_the_files_package() {
        let node = parse(
            "package com.example.app;\n\
             class Test {\n\
             \x20   Service service = new Service();\n\
             \x20   Result run(Request request) { return null; }\n\
             }\n",
        );

        assert_eq!(
            references(&node),
            [
                "com.example.app.Request",
                "com.example.app.Result",
                "com.example.app.Service",
            ]
        );
    }

    #[test]
    fn default_package_type_names_stay_bare() {
        let node = parse("class Test { Helper helper; }\n");

        assert_eq!(references(&node), ["Helper"]);
    }

    #[test]
    fn single_type_imports_shadow_same_package_names() {
        let node = parse(
            "package app;\n\
             import com.example.model.User;\n\
             class Test { User user; Account account; }\n",
        );

        // `User` is the imported class, already an import edge
        assert_eq!(references(&node), ["app.Account"]);
    }

    #[test]
    fn wildcard_imports_expand_every_simple_name() {
        let node = parse(
            "package app;\n\
             import com.example.model.*;\n\
             import static com.example.Numbers.*;\n\
             class Test { User user; }\n",
        );

        // static wildcards import members, not types, so they don't expand
        assert_eq!(references(&node), ["app.User", "com.example.model.User"]);
    }

    #[test]
    fn qualified_type_names_are_kept_whole_with_an_outer_type_as_a_simple_name() {
        let node = parse(
            "package app;\n\
             class Test {\n\
             \x20   com.example.model.User user;\n\
             \x20   Map.Entry<String, Integer> entry;\n\
             }\n",
        );

        // `Map` may be a same-package outer class; `com` is a package, not a type
        assert_eq!(
            references(&node),
            [
                "Map.Entry",
                "app.Integer",
                "app.Map",
                "app.String",
                "com.example.model.User",
            ]
        );
    }

    #[test]
    fn capitalized_call_and_field_targets_are_type_references() {
        let node = parse(
            "package app;\n\
             class Test {\n\
             \x20   int run() {\n\
             \x20       helper.go();\n\
             \x20       Util.go();\n\
             \x20       return Limits.MAX;\n\
             \x20   }\n\
             }\n",
        );

        // `helper` is a variable, not a type
        assert_eq!(references(&node), ["app.Limits", "app.Util"]);
    }

    #[test]
    fn annotations_are_type_references() {
        let node = parse(
            "package app;\n\
             @Audited\n\
             class Test {\n\
             \x20   @com.example.Tracked(level = 1) void run() {}\n\
             }\n",
        );

        assert_eq!(references(&node), ["app.Audited", "com.example.Tracked"]);
    }

    #[test]
    fn types_and_type_parameters_declared_in_the_file_are_not_references() {
        let node = parse(
            "package app;\n\
             class Test<T> {\n\
             \x20   static class Node { Node next; }\n\
             \x20   Test self;\n\
             \x20   <R extends T> R map(T value) { return null; }\n\
             }\n",
        );

        assert!(references(&node).is_empty());
    }

    #[test]
    fn package_and_import_lines_are_not_references() {
        let node = parse(
            "package com.example;\n\
             import com.example.model.User;\n\
             class Test {}\n",
        );

        assert!(references(&node).is_empty());
    }

    #[test]
    fn lines_of_code_count_every_line() {
        let node = parse("package app;\n\nclass Test {\n}\n");

        assert_eq!(node.loc(), 5);
    }
}
