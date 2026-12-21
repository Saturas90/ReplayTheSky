use super::digest;
use crate::app::{MAX_DATA_BYTES, Result, StoreError};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub(super) fn path(dir: &Path, hash: &str) -> Result<PathBuf> {
    if hash.len() != 64
        || !hash.bytes().all(|b| b.is_ascii_hexdigit())
        || !fs::symlink_metadata(dir)?.is_dir()
    {
        return Err(StoreError::InvalidRecord);
    }
    Ok(dir.join(hash))
}

fn file_size(path: &Path) -> Result<usize> {
    let metadata = fs::symlink_metadata(path).map_err(|_| StoreError::Unavailable)?;
    if !metadata.is_file() || metadata.len() > MAX_DATA_BYTES as u64 {
        return Err(StoreError::Unavailable);
    }
    Ok(metadata.len() as usize)
}

pub(super) fn size(dir: &Path, hash: &str) -> Result<usize> {
    file_size(&path(dir, hash)?)
}

fn read_verified(path: &Path, hash: &str) -> Result<Vec<u8>> {
    let size = file_size(path)?;
    let mut bytes = Vec::with_capacity(size + 1);
    File::open(path)
        .and_then(|f| f.take(size as u64 + 1).read_to_end(&mut bytes))
        .map_err(|_| StoreError::Unavailable)?;
    if bytes.len() != size || digest(&bytes) != hash {
        return Err(StoreError::Unavailable);
    }
    Ok(bytes)
}

pub(super) fn read(dir: &Path, hash: &str) -> Result<Vec<u8>> {
    read_verified(&path(dir, hash)?, hash)
}

pub(super) fn publish(dir: &Path, hash: &str, nonce: &str, bytes: &[u8]) -> Result<()> {
    let target = path(dir, hash)?;
    if read_verified(&target, hash).is_ok() {
        return Ok(());
    }
    let staging = dir.join(format!(".{nonce}.part"));
    let mut file = File::create_new(&staging)?;
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        read_verified(&staging, hash)?;
        // A newly acquired, verified copy may repair a corrupt regular file.
        // Never follow a link at the destination or mutate a good file in place.
        if let Ok(existing) = fs::symlink_metadata(&target) {
            if !existing.is_file() {
                return Err(StoreError::Unavailable);
            }
            if read_verified(&target, hash).is_ok() {
                return Ok(());
            }
        }
        fs::rename(&staging, &target)?;
        #[cfg(unix)]
        File::open(dir)?.sync_all()?;
        read_verified(&target, hash)?;
        Ok(())
    })();
    // Only the private staging name owned by this invocation can be removed.
    let _ = fs::remove_file(staging);
    result
}
