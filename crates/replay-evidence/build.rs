//! The crate version alone does not distinguish revisions between releases.
//! Identify the workspace sources and locked dependencies even in a source
//! archive without Git metadata or after a rebuild on another platform.
#![forbid(unsafe_code)]

use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

fn sources(path: &Path, hash: &mut Sha256) -> io::Result<()> {
    if path.is_dir() {
        let mut files = fs::read_dir(path)?.collect::<io::Result<Vec<_>>>()?;
        files.sort_by_key(|entry| entry.file_name());
        for entry in files {
            if entry.file_type()?.is_symlink() {
                return Err(io::Error::other("Expected local source files"));
            }
            sources(&entry.path(), hash)?;
        }
    } else if matches!(
        path.extension().and_then(|s| s.to_str()),
        Some("rs" | "sql" | "toml" | "lock")
    ) {
        hash.update(path.to_string_lossy().replace('\\', "/"));
        hash.update([0]);
        hash.update(Sha256::digest(
            fs::read_to_string(path)?.replace("\r\n", "\n"),
        ));
    }
    Ok(())
}

fn main() -> io::Result<()> {
    let mut revision = Sha256::new();
    for path in [
        "Cargo.toml",
        "Cargo.lock",
        "build.rs",
        "src",
        "examples/workspace.rs",
        "examples/workspace",
    ] {
        println!("cargo::rerun-if-changed={path}");
        sources(Path::new(path), &mut revision)?;
    }
    println!(
        "cargo::rustc-env=REPLAY_SOURCE_SHA256={:x}",
        revision.finalize()
    );
    Ok(())
}
