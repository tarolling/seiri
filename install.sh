#!/bin/sh
# Installs a prebuilt seiri binary from GitHub Releases on Linux and macOS.
#
#   curl -fsSL https://raw.githubusercontent.com/tarolling/seiri/main/install.sh | sh
#   curl -fsSL https://raw.githubusercontent.com/tarolling/seiri/main/install.sh | sh -s -- --version 0.4.3
#
# On Windows, use install.ps1 instead.

REPO_URL=https://github.com/tarolling/seiri
SUPPORTED_TARGETS="x86_64-unknown-linux-gnu, x86_64-apple-darwin, aarch64-apple-darwin"

usage() {
    cat <<EOF
Install seiri from GitHub Releases.

Usage: install.sh [OPTIONS]

Options:
  --version <VERSION>    Install a specific release, e.g. 0.4.3 (default: latest)
  --install-dir <DIR>    Directory to install into (default: \$HOME/.local/bin)
  -h, --help             Print this help

Environment variables SEIRI_VERSION and SEIRI_INSTALL_DIR set the same options.
EOF
}

say() {
    printf 'seiri-install: %s\n' "$1"
}

err() {
    printf 'seiri-install: error: %s\n' "$1" >&2
}

unsupported() {
    err "no prebuilt seiri release for $1."
    err "supported targets: $SUPPORTED_TARGETS"
    err "you can build from source instead: cargo install seiri-cli"
}

# Maps `uname -s` and `uname -m` output to a release target triple.
detect_target() {
    os=$1
    arch=$2

    case $os in
        Linux)
            case $arch in
                x86_64 | amd64)
                    echo x86_64-unknown-linux-gnu
                    return 0
                    ;;
            esac
            ;;
        Darwin)
            case $arch in
                x86_64)
                    echo x86_64-apple-darwin
                    return 0
                    ;;
                arm64 | aarch64)
                    echo aarch64-apple-darwin
                    return 0
                    ;;
            esac
            ;;
        MINGW* | MSYS* | CYGWIN*)
            err "this script is for Linux and macOS; on Windows, run install.ps1 from PowerShell:"
            err "  irm https://raw.githubusercontent.com/tarolling/seiri/main/install.ps1 | iex"
            return 1
            ;;
    esac

    unsupported "$os $arch"
    return 1
}

# Prints the download URL of the release archive for a target and version.
asset_url() {
    target=$1
    version=${2:-latest}
    asset="seiri-$target.tar.gz"

    if [ "$version" = latest ]; then
        echo "$REPO_URL/releases/latest/download/$asset"
    else
        echo "$REPO_URL/releases/download/v${version#v}/$asset"
    fi
}

# Checks a file against the first field of a `.sha256` file.
verify_checksum() {
    file=$1
    sha_file=$2

    read -r expected _ < "$sha_file" || {
        err "could not read checksum file $sha_file"
        return 1
    }

    if command -v sha256sum >/dev/null 2>&1; then
        actual=$(sha256sum "$file")
    elif command -v shasum >/dev/null 2>&1; then
        actual=$(shasum -a 256 "$file")
    else
        say "warning: neither sha256sum nor shasum found, skipping checksum verification"
        return 0
    fi
    actual=${actual%% *}

    expected=$(printf '%s' "$expected" | tr 'A-F' 'a-f')
    actual=$(printf '%s' "$actual" | tr 'A-F' 'a-f')

    if [ "$expected" != "$actual" ]; then
        err "checksum mismatch for $(basename "$file")"
        err "  expected: $expected"
        err "  actual:   $actual"
        return 1
    fi
}

# Runs the installed binary and prints its version, failing if it cannot start.
check_installed() {
    bin=$1

    if ! output=$("$bin" --version 2>&1); then
        err "installed $bin, but it failed to run:"
        err "  $output"
        err "the GUI needs X11, OpenGL and fontconfig libraries; see"
        err "  https://tarolling.github.io/seiri/user-guide/installation.html"
        return 1
    fi

    echo "$output"
}

download() {
    url=$1
    dest=$2

    if command -v curl >/dev/null 2>&1; then
        curl --proto '=https' --tlsv1.2 -fsSL "$url" -o "$dest"
    elif command -v wget >/dev/null 2>&1; then
        wget --https-only -q "$url" -O "$dest"
    else
        err "curl or wget is required to download seiri"
        return 1
    fi
}

# Prints the host's target triple, accounting for Rosetta and musl.
host_target() {
    os=$(uname -s)
    arch=$(uname -m)

    # An x86_64 shell under Rosetta still runs on Apple silicon.
    if [ "$os" = Darwin ] && [ "$arch" = x86_64 ] &&
        [ "$(sysctl -n sysctl.proc_translated 2>/dev/null)" = 1 ]; then
        arch=arm64
    fi

    # Only a glibc build is released for Linux.
    if [ "$os" = Linux ] && ldd --version 2>&1 | grep -qi musl; then
        unsupported "Linux $arch (musl libc)"
        return 1
    fi

    detect_target "$os" "$arch"
}

main() {
    set -eu

    version=${SEIRI_VERSION:-latest}
    install_dir=${SEIRI_INSTALL_DIR:-${HOME:?HOME is not set}/.local/bin}

    while [ $# -gt 0 ]; do
        case $1 in
            --version)
                [ $# -ge 2 ] || { err "--version needs a value"; exit 1; }
                version=$2
                shift 2
                ;;
            --install-dir)
                [ $# -ge 2 ] || { err "--install-dir needs a value"; exit 1; }
                install_dir=$2
                shift 2
                ;;
            -h | --help)
                usage
                exit 0
                ;;
            *)
                err "unknown option: $1"
                usage >&2
                exit 1
                ;;
        esac
    done

    target=$(host_target) || exit 1
    url=$(asset_url "$target" "$version")
    archive="seiri-$target.tar.gz"

    tmp=$(mktemp -d 2>/dev/null || mktemp -d -t seiri-install)
    trap 'rm -rf "$tmp"' EXIT INT TERM

    say "downloading $url"
    if ! download "$url" "$tmp/$archive"; then
        err "could not download $archive for release '$version'."
        err "the release may not include a build for $target, or the version may not exist."
        err "see $REPO_URL/releases"
        exit 1
    fi

    if download "$url.sha256" "$tmp/$archive.sha256"; then
        verify_checksum "$tmp/$archive" "$tmp/$archive.sha256" || exit 1
    else
        say "warning: no checksum published for $archive, skipping verification"
    fi

    tar -xzf "$tmp/$archive" -C "$tmp"
    mkdir -p "$install_dir"
    cp "$tmp/seiri-$target/seiri" "$install_dir/seiri"
    chmod +x "$install_dir/seiri"

    installed_version=$(check_installed "$install_dir/seiri") || exit 1
    say "installed $installed_version to $install_dir/seiri"

    case ":$PATH:" in
        *":$install_dir:"*) ;;
        *)
            say "$install_dir is not on your PATH. Add it with:"
            say "  export PATH=\"$install_dir:\$PATH\""
            ;;
    esac
}

if [ -z "${SEIRI_INSTALL_SOURCE_ONLY:-}" ]; then
    main "$@"
fi
