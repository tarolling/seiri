# Installation

## Install script

The install script detects your platform and architecture and downloads the matching prebuilt binary from the latest [release](https://github.com/tarolling/seiri/releases/latest). It checks the archive against its published SHA-256 checksum, installs `seiri`, and stops with an error if no release supports your platform.

On Linux or macOS:

```sh
curl -fsSL https://raw.githubusercontent.com/tarolling/seiri/main/install.sh | sh
```

On Windows (PowerShell):

```powershell
irm https://raw.githubusercontent.com/tarolling/seiri/main/install.ps1 | iex
```

### Options

| `install.sh` | `install.ps1` | Environment variable | Default |
| --- | --- | --- | --- |
| `--version <VERSION>` | `-Version <VERSION>` | `SEIRI_VERSION` | Latest release |
| `--install-dir <DIR>` | `-InstallDir <DIR>` | `SEIRI_INSTALL_DIR` | `~/.local/bin` (Linux, macOS), `%LOCALAPPDATA%\Programs\seiri` (Windows) |
| | `-NoModifyPath` | `SEIRI_NO_MODIFY_PATH` | Off |

To pass options through a pipe:

```sh
curl -fsSL https://raw.githubusercontent.com/tarolling/seiri/main/install.sh | sh -s -- --version 0.4.3
```

```powershell
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/tarolling/seiri/main/install.ps1))) -Version 0.4.3
```

On Windows, the script adds the install directory to your user `PATH` unless you pass `-NoModifyPath`. On Linux and macOS, it prints the line to add to your shell profile if the directory is not on your `PATH` already.

The Linux binary needs glibc 2.35 or newer (Ubuntu 22.04 or later) and the GUI libraries listed under [Linux build dependencies](#linux-build-dependencies). On other platforms, such as Linux on ARM or musl-based distributions like Alpine, install [with cargo](#with-cargo) instead.

## Prebuilt binaries

Every [release](https://github.com/tarolling/seiri/releases/latest) ships archives for these targets:

| Platform | Archive |
| --- | --- |
| Linux (x86-64) | `seiri-x86_64-unknown-linux-gnu.tar.gz` |
| macOS (Apple silicon) | `seiri-aarch64-apple-darwin.tar.gz` |
| macOS (Intel) | `seiri-x86_64-apple-darwin.tar.gz` |
| Windows (x86-64) | `seiri-x86_64-pc-windows-msvc.zip` |
| Windows (x86) | `seiri-i686-pc-windows-msvc.zip` |
| Windows (ARM64) | `seiri-aarch64-pc-windows-msvc.zip` |

Each archive contains a single `seiri` (or `seiri.exe`) binary and is accompanied by a `.sha256` checksum file. Extract it and put the binary somewhere on your `PATH`.

## With cargo

```sh
cargo install seiri-cli
```

The installed binary is named `seiri`. Earlier versions installed it as `seiri-cli`; if you upgrade from one of those, you can delete the old `seiri-cli` binary from `~/.cargo/bin`.

## From source

Install the [Rust toolchain](https://rustup.rs), then:

```sh
git clone https://github.com/tarolling/seiri.git
cd seiri
cargo build --release
./target/release/seiri --path <path>
```

### Linux build dependencies

The GUI needs X11 and OpenGL development packages. On Debian or Ubuntu:

```sh
sudo apt-get install pkg-config libx11-dev libxcursor-dev libxrandr-dev \
  libxinerama-dev libxi-dev libgl1-mesa-dev libfontconfig-dev
```

## Updating

seiri checks for a newer release after each run and tells you when one is available. To update a prebuilt binary in place:

```sh
seiri update
```

If you installed with cargo, run `cargo install seiri-cli` again instead.
