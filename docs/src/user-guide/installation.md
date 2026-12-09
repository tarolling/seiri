# Installation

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

The installed binary is named `seiri-cli`.

## From source

Install the [Rust toolchain](https://rustup.rs), then:

```sh
git clone https://github.com/tarolling/seiri.git
cd seiri
cargo build --release
./target/release/seiri-cli <path>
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
seiri --update
```

If you installed with cargo, run `cargo install seiri-cli` again instead.
