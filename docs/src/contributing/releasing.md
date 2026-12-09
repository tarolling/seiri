# Releasing

1. Bump `version` in [`Cargo.toml`](https://github.com/tarolling/seiri/blob/main/Cargo.toml).
2. Rebuild to make sure nothing else changes (for example `Cargo.lock`).
3. Commit with the message `Bump version to X.Y.Z` and push.
4. Tag the commit and push the tag:

   ```sh
   git tag -a vX.Y.Z -m "Release vX.Y.Z"
   git push origin vX.Y.Z
   ```

Pushing a `v*` tag triggers the release workflow. The tag must match the `Cargo.toml` version (`v1.0.0` for `1.0.0`), or the workflow fails before building anything. It then:

- creates a GitHub release,
- builds binaries for Linux, macOS, and Windows and uploads them with their checksums, and
- publishes the crate to crates.io.

Releases are listed at <https://github.com/tarolling/seiri/releases>.

The install scripts (`install.sh`, `install.ps1`) and `seiri --update` depend on the archive names (`seiri-<target>.tar.gz` or `.zip`), the archive layouts, and the `.sha256` files. If you add a target or change how archives are packaged, update the scripts and their tests in `tests/install` too.

## Dry runs

The workflow can also be started manually from the Actions tab with a tag as input. Use `dry-run` as the tag to build everything as a draft release and run `cargo publish --dry-run` without publishing.

## Documentation

The documentation site deploys separately: the docs workflow publishes it to GitHub Pages whenever changes under `docs/` reach `main`.
