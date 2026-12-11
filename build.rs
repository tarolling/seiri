//! Stamps each build with a hash of the parser sources.
//!
//! The parse cache is keyed by the crate version, which only changes for a
//! release. A development build mixes this fingerprint into its key too, so a
//! contributor who edits a parser never gets results from an older build.

use std::fs;
use std::path::{Path, PathBuf};

/// The sources whose contents decide what a parse produces.
const SOURCES: &[&str] = &["src/parsers.rs", "src/core/defs.rs"];

/// The directory holding one parser per language.
const PARSER_DIR: &str = "src/parsers";

/// Every source that changes what a parse produces, in a stable order.
fn parser_sources() -> Vec<PathBuf> {
    let mut sources: Vec<PathBuf> = SOURCES.iter().map(PathBuf::from).collect();
    if let Ok(entries) = fs::read_dir(PARSER_DIR) {
        let mut parsers: Vec<PathBuf> = entries
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
            .collect();
        parsers.sort();
        sources.extend(parsers);
    }
    sources
}

fn main() {
    // FNV-1a, the same hash the cache file name uses.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut mix = |bytes: &[u8]| {
        for byte in bytes {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };

    for path in parser_sources() {
        println!("cargo:rerun-if-changed={}", path.display());
        mix(path.to_string_lossy().as_bytes());
        if let Ok(bytes) = fs::read(&path) {
            mix(&bytes);
        }
    }
    if Path::new(PARSER_DIR).exists() {
        println!("cargo:rerun-if-changed={PARSER_DIR}");
    }

    println!("cargo:rustc-env=SEIRI_PARSER_FINGERPRINT={hash:016x}");
}
