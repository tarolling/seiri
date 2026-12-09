# Development Setup

Contributions are welcome. Before starting on a larger change, open an issue to discuss it. The contribution policy, code of conduct, and bug-hunting terminology live in [CONTRIBUTING.md](https://github.com/tarolling/seiri/blob/main/.github/CONTRIBUTING.md).

## Prerequisites

- The stable [Rust toolchain](https://rustup.rs) with `rustfmt` and `clippy`.
- On Linux, the GUI's [build dependencies](../user-guide/installation.md#linux-build-dependencies).

## Common commands

```sh
# Build and run
cargo build
cargo run -- [--path <path>] [-v|--verbose] [--no-gitignore]   # GUI
cargo run -- export <file> [--path <path>] [-f|--force]          # image or .json export
cargo run -- check --baseline <file.json> [--path <path>] [--fail-on-new-cycles]

# Format and lint (CI fails on any warning)
cargo fmt --all -- --check
cargo clippy -- -D warnings

# Tests
cargo test
cargo test <test_name>   # run tests whose name contains <test_name>

# Parsing throughput benchmark, one row per language
cargo bench
cargo bench -- --rust ~/src/serde --python ~/src/django \
               --typescript ~/src/vscode --cpp ~/src/llvm-project
```

## Coverage

CI requires at least 70% line coverage, measured with `cargo-tarpaulin`:

```sh
cargo install cargo-tarpaulin
cargo tarpaulin --verbose --all-features --workspace --timeout 120 \
  --exclude-files src/main.rs --exclude-files 'benches/*' --fail-under 70
```

## Documentation site

This site is built with [mdBook](https://rust-lang.github.io/mdBook/) from the `docs/` directory and deployed to GitHub Pages when changes reach `main`.

```sh
cargo install mdbook mdbook-mermaid
mdbook-mermaid install docs   # generates the mermaid scripts (not committed)
mdbook serve docs --open
```

## Expectations

- **Test first.** Write a failing test that captures the expected behavior, then make it pass. Bug fixes start with a test that reproduces the failure.
- **Keep boundaries clear.** Parsing, resolution, analysis, layout, and rendering are separate stages; see [Architecture](architecture.md).
- **CI must pass.** Pull requests to `main` run formatting, clippy with `-D warnings`, `cargo check --all-features`, the tests with the coverage threshold, and an informational benchmark.
- **Small, focused commits.**

## Doc comment style

- Use American English spelling ("color", "analyze").
- Prefer commas or parentheses to em-dashes.
- Describe what an item does, not why or how. Implementation details belong in inline comments.
- Name tests so they explain themselves, without "Test T0XX:" or issue-number prefixes.
