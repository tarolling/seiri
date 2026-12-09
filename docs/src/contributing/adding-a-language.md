# Adding a Language

Adding a language touches every stage of the [pipeline](architecture.md). Start each step with a failing test.

1. **`Language` variant** (`src/core/defs.rs`): add the variant and extend `extensions()`, `from_file`, `color()`, `color_rgba()`, and `to_string()` (the display name).
2. **Parser** (`src/parsers/<lang>.rs`): add the tree-sitter grammar crate to `Cargo.toml` and write a `parse_<lang>_file` function that builds a `FileNode`: lines of code, imports (marked local or external), functions, containers, and external references. Walk the tree with the shared cursor helpers in `src/parsers.rs` and match on numeric node kind ids.
3. **Dispatch** (`src/parsers.rs`): add the language to `parse_file`.
4. **Resolver** (`src/core/resolvers/<lang>.rs`): implement `LanguageResolver` (`build_module_map`, `resolve_import`, `resolve_external_references`). Only return paths inside the project.
5. **Registration** (`src/core/resolvers.rs`): register the resolver in `GraphBuilder::new()`.
6. **Benchmark** (`benches/parsing.rs`): add the language to the benchmarked list and a `--<lang> <path>` flag.
7. **Docs**: add the language, its extensions, and its resolution rules to [Supported Languages](../user-guide/languages.md), and update the README.
