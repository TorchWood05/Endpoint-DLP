#![allow(dead_code)]

use anyhow::{Context, Result, bail};
use std::fs::{self, OpenOptions};
use std::io::ErrorKind;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;
use tracing::debug;

pub fn validate_path(target_path: &Path) -> Result<bool> {
    target_path
        .try_exists()
        .with_context(|| format!("Failed to verify path at {}", target_path.display()))
}

pub fn create_path(target_path: &Path, expects_file: bool) -> Result<()> {
    let dir = if expects_file {
        target_path.parent().filter(|p| !p.as_os_str().is_empty())
    } else {
        Some(target_path)
    };

    if let Some(dir) = dir {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
            .with_context(|| format!("Failed to create directory at {}", dir.display()))?;

        let md = fs::symlink_metadata(dir)
            .with_context(|| format!("Failed to inspect path at {}", dir.display()))?;
        if !md.is_dir() {
            bail!("Expected {} to be a real directory", dir.display());
        }

        if !expects_file {
            debug!(path = %dir.display(), "Directory created");
            return Ok(());
        }
    }

    match OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(target_path)
    {
        Ok(_) => {
            debug!(path = %target_path.display(), "File created successfully");
        }
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            let metadata = fs::symlink_metadata(target_path).with_context(|| {
                format!("Failed to inspect path at {}", target_path.display())
            })?;

            if !metadata.file_type().is_file() {
                bail!("Expected {} to be a regular file", target_path.display());
            }

            debug!(path = %target_path.display(), "File already exists");
        }
        Err(error) => {
            return Err(error).with_context(|| {
                format!("Failed to create file at {}", target_path.display())
            });
        }
    }

    Ok(())
}

