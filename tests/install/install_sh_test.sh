#!/bin/sh
# Unit tests for install.sh. Run with: sh tests/install/install_sh_test.sh
set -u

script_dir=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
repo_root=$(CDPATH='' cd -- "$script_dir/../.." && pwd)

SEIRI_INSTALL_SOURCE_ONLY=1
export SEIRI_INSTALL_SOURCE_ONLY
# shellcheck source=install.sh
. "$repo_root/install.sh"

failures=0
passes=0

pass() {
    passes=$((passes + 1))
}

fail() {
    failures=$((failures + 1))
    printf 'FAIL: %s\n' "$1" >&2
}

assert_eq() {
    if [ "$2" = "$3" ]; then
        pass
    else
        fail "$1: expected '$2', got '$3'"
    fi
}

assert_target() {
    actual=$(detect_target "$1" "$2" 2>/dev/null) || {
        fail "detect_target $1 $2: expected '$3', got failure"
        return
    }
    assert_eq "detect_target $1 $2" "$3" "$actual"
}

assert_unsupported() {
    if detect_target "$1" "$2" >/dev/null 2>&1; then
        fail "detect_target $1 $2: expected failure, got success"
    else
        pass
    fi
}

# Supported targets
assert_target Linux x86_64 x86_64-unknown-linux-gnu
assert_target Linux amd64 x86_64-unknown-linux-gnu
assert_target Darwin x86_64 x86_64-apple-darwin
assert_target Darwin arm64 aarch64-apple-darwin
assert_target Darwin aarch64 aarch64-apple-darwin

# Unsupported targets
assert_unsupported Linux aarch64
assert_unsupported Linux i686
assert_unsupported FreeBSD amd64
assert_unsupported MINGW64_NT-10.0-19045 x86_64
assert_unsupported MSYS_NT-10.0 x86_64
assert_unsupported CYGWIN_NT-10.0 x86_64

# Windows shells are pointed at install.ps1
message=$(detect_target MINGW64_NT-10.0-19045 x86_64 2>&1)
case $message in
    *install.ps1*) pass ;;
    *) fail "detect_target on MINGW should mention install.ps1, got: $message" ;;
esac

# Download URLs
base=https://github.com/tarolling/seiri/releases
assert_eq "asset_url latest (empty)" \
    "$base/latest/download/seiri-x86_64-apple-darwin.tar.gz" \
    "$(asset_url x86_64-apple-darwin '')"
assert_eq "asset_url latest" \
    "$base/latest/download/seiri-x86_64-apple-darwin.tar.gz" \
    "$(asset_url x86_64-apple-darwin latest)"
assert_eq "asset_url pinned without v" \
    "$base/download/v0.4.3/seiri-x86_64-unknown-linux-gnu.tar.gz" \
    "$(asset_url x86_64-unknown-linux-gnu 0.4.3)"
assert_eq "asset_url pinned with v" \
    "$base/download/v0.4.3/seiri-x86_64-unknown-linux-gnu.tar.gz" \
    "$(asset_url x86_64-unknown-linux-gnu v0.4.3)"

# Checksum verification
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
printf 'hello\n' > "$tmp/archive.tar.gz"
# SHA-256 of "hello\n"
good=5891b5b522d5df086d0ff0b110fbd9d21bb4fc7163af34d08286a2e846f6be03
printf '%s  archive.tar.gz\n' "$good" > "$tmp/good.sha256"
printf '%s  archive.tar.gz\n' \
    0000000000000000000000000000000000000000000000000000000000000000 > "$tmp/bad.sha256"

if verify_checksum "$tmp/archive.tar.gz" "$tmp/good.sha256" 2>/dev/null; then
    pass
else
    fail "verify_checksum should accept a matching digest"
fi

if verify_checksum "$tmp/archive.tar.gz" "$tmp/bad.sha256" 2>/dev/null; then
    fail "verify_checksum should reject a mismatched digest"
else
    pass
fi

# Post-install check
printf '#!/bin/sh\necho "seiri-cli | version 0.4.3"\n' > "$tmp/working"
printf '#!/bin/sh\necho "error while loading shared libraries" >&2\nexit 127\n' > "$tmp/broken"
chmod +x "$tmp/working" "$tmp/broken"

assert_eq "check_installed reports the version" \
    "seiri-cli | version 0.4.3" "$(check_installed "$tmp/working" 2>/dev/null)"

if check_installed "$tmp/broken" >/dev/null 2>&1; then
    fail "check_installed should fail when the binary cannot run"
else
    pass
fi

printf '%d passed, %d failed\n' "$passes" "$failures"
[ "$failures" -eq 0 ]
