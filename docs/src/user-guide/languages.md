# Supported Languages

| Language | Extensions | Color |
| --- | --- | --- |
| Rust | `.rs` | <span style="color:#DEA584">●</span> `#DEA584` |
| Python | `.py` | <span style="color:#FFD43B">●</span> `#FFD43B` |
| TypeScript | `.ts` | <span style="color:#007ACC">●</span> `#007ACC` |
| C++ | `.cpp` `.cc` `.cxx` `.c++` `.h` `.hpp` `.hxx` `.h++` | <span style="color:#00599C">●</span> `#00599C` |
| Java | `.java` | <span style="color:#B07219">●</span> `#B07219` |

Projects can mix languages; every supported file found becomes a node.

## Local and external imports

seiri classifies each import as **local** (a file inside the project) or **external** (a standard library or third-party package). Only local imports that resolve to a file inside the project become edges in the graph. External imports are still listed in the GUI's details panel.

## How imports are resolved

### Rust

seiri builds a map from module paths to files (for example `src/parser/rust.rs` is `crate::parser::rust`, and `foo/mod.rs` is `crate::foo`), then resolves `use` paths through it:

- `crate::…` paths are looked up from the crate root.
- `super::…` and `self::…` paths are resolved relative to the importing module.
- `mod foo;` declarations resolve to `foo.rs` or `foo/mod.rs` next to the declaring file.

### Python

- Absolute imports such as `import my_app.utils` resolve to `my_app/utils.py` or the package `my_app/utils/__init__.py`. seiri looks from the project root first, then `src/`, then the importing file's folder, and uses the first match.
- The whole dotted path must match: `import json.decoder` is external even if a `decoder.py` sits next to the importing file.
- Folders without `__init__.py` (namespace packages) count as packages, so `import my_app.utils` works with or without `my_app/__init__.py`. Importing such a folder itself (`import my_app`) is local but adds no edge, because there is no file to point to.
- Relative imports such as `from .utils import x` or `from ..api import routes` walk up one directory per leading dot, then resolve the same way. They are always local.
- Only files seiri scans count: an import of a gitignored file is treated as external.

### TypeScript

- Relative imports (starting with `.`) resolve to a `.ts` file, or to `index.ts` inside a directory.
- Bare specifiers such as `react` are treated as external.

### C++

- `#include "file.h"` is searched for next to the including file, at the project root, and in common include directories: `include`, `include/public`, `include/internal`, `src`, `src/include`, `public`, `private`, `headers`, and `inc`.
- `#include <file.h>` is treated as a system or library include and left out of the graph.

Known limitations:

- Macro expansion is limited to recognized patterns.
- Complex template instantiations are not fully analyzed.
- Some advanced preprocessor directives may not be captured.

### Java

seiri finds a class by matching its package against the folders inside the project: `com.example.model.User` resolves to any `com/example/model/User.java`. This works with Maven and Gradle layouts (`src/main/java`, `src/test/java`) and with any other source folder.

- `import com.example.model.User;` is an edge to `User.java`.
- Nested classes and static imports resolve to the file that declares them: `import com.example.model.User.Role;` and `import static com.example.util.Strings.join;` point to `User.java` and `Strings.java`.
- Classes in the same package need no import, so using one (`new Service()`, a field of type `Service`, `Service.start()`) is an edge too. Test classes reach the main classes in the same package this way.
- `import com.example.model.*;` adds an edge to each class from that package that the file actually uses, not to every file in the package.
- Imports from outside the project, such as `java.util.List`, are external.
- When several modules declare the same class, the one closest to the importing file wins.

Known limitations:

- A class name is recognized by where it appears: types, annotations, and capitalized names before a `.` (such as `Util.run()`). Classes reached only through reflection or a fully qualified call such as `com.example.Util.run()` add no edge.
- If a class in the same package and a class from a wildcard import share a name, both get an edge, although Java uses the one from the same package.
