#![allow(dead_code)]

use anyhow::{Context, Result, bail};
use std::{
    env,
    fs::{self, File, Metadata, OpenOptions},
    io::{ErrorKind, Read},
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt, fchown},
    },
    path::{Component, Path, PathBuf},
};
use tracing::{debug, trace};

pub fn path_exists(target_path: &Path) -> Result<bool> {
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
            debug!(path = %dir.display(), "Directory is available");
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
            let metadata = fs::symlink_metadata(target_path)
                .with_context(|| format!("Failed to inspect path at {}", target_path.display()))?;

            if !metadata.file_type().is_file() {
                bail!("Expected {} to be a regular file", target_path.display());
            }

            debug!(path = %target_path.display(), "File already exists");
        }
        Err(error) => {
            return Err(error)
                .with_context(|| format!("Failed to create file at {}", target_path.display()));
        }
    }

    Ok(())
}

pub fn check_perm(
    target_path: &Path,
    expected_mode: u32,
    expected_uid: Option<u32>,
    expected_gid: Option<u32>,
) -> Result<()> {
    if target_path.as_os_str().is_empty() {
        bail!("Target path cannot be empty");
    }

    if expected_mode & !0o7777 != 0 {
        bail!("Invalid expected permission mode: {:o}", expected_mode);
    }

    let full_path = if target_path.is_absolute() {
        target_path.to_path_buf()
    } else {
        env::current_dir()
            .context("Failed to determine current directory")?
            .join(target_path)
    };

    if full_path == Path::new("/") {
        bail!("Root directory cannot be used as a target");
    }

    let mut current_path = PathBuf::new();
    let mut components = full_path.components().peekable();
    let trusted_uid = expected_uid.unwrap_or_else(|| unsafe { libc::geteuid() });

    while let Some(component) = components.next() {
        match component {
            Component::RootDir => current_path.push("/"),
            Component::Normal(name) => current_path.push(name),
            Component::CurDir => continue,
            Component::ParentDir => bail!(
                "Parent directory components are not allowed: {}",
                full_path.display()
            ),
            Component::Prefix(_) => bail!("Unsupported path component"),
        }

        let is_target = components.peek().is_none();

        let metadata = fs::symlink_metadata(&current_path).with_context(|| {
            format!(
                "Failed to inspect path component at {}",
                current_path.display()
            )
        })?;

        if metadata.file_type().is_symlink() {
            bail!(
                "Symbolic link detected in path component: {}",
                current_path.display()
            );
        }

        let mode = metadata.mode() & 0o7777;
        let uid = metadata.uid();
        let gid = metadata.gid();

        if is_target {
            if !metadata.is_file() && !metadata.is_dir() {
                bail!(
                    "Unsupported filesystem object at {}",
                    current_path.display()
                );
            }

            if mode != expected_mode {
                bail!(
                    "Incorrect permissions at {}: expected {:04o}, found {:04o}",
                    current_path.display(),
                    expected_mode,
                    mode
                );
            }

            if let Some(expected) = expected_uid
                && uid != expected
            {
                bail!(
                    "Incorrect ownership at {}: expected UID {}, found UID {}",
                    current_path.display(),
                    expected,
                    uid
                );
            }

            if let Some(expected) = expected_gid
                && gid != expected
            {
                bail!(
                    "Incorrect group ownership at {}: expected GID {}, found GID {}",
                    current_path.display(),
                    expected,
                    gid
                );
            }

            debug!(
                path = %current_path.display(),
                mode = format_args!("{:04o}", mode),
                uid,
                gid,
                "Filesystem permissions validated"
            );
        } else {
            if !metadata.is_dir() {
                bail!(
                    "Expected path component {} to be a directory",
                    current_path.display()
                );
            }

            if mode & 0o022 != 0 {
                bail!(
                    "Insecure directory permissions at {}: {:04o}",
                    current_path.display(),
                    mode
                );
            }

            if uid != 0 && uid != trusted_uid {
                bail!(
                    "Untrusted directory owner at {}: UID {}",
                    current_path.display(),
                    uid
                );
            }

            trace!(
                path = %current_path.display(),
                mode = format_args!("{:04o}", mode),
                uid,
                gid,
                "Ancestor directory validated"
            );
        }
    }

    Ok(())
}

pub fn set_perm(target_path: &Path, mode: u32, uid: Option<u32>, gid: Option<u32>) -> Result<()> {
    if target_path.as_os_str().is_empty() {
        bail!("Target path cannot be empty");
    }
    if mode & !0o7777 != 0 {
        bail!("Invalid permission mode: {:o}", mode);
    }

    let full_path = if target_path.is_absolute() {
        target_path.to_path_buf()
    } else {
        env::current_dir()
            .context("Failed to determine current directory")?
            .join(target_path)
    };

    if full_path == Path::new("/") {
        bail!("Root directory cannot be used as a target");
    }

    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&full_path)
        .with_context(|| format!("Failed to open {} (symlink?)", full_path.display()))?;

    let md = file
        .metadata()
        .with_context(|| format!("Failed to stat {}", full_path.display()))?;

    if !md.is_file() && !md.is_dir() {
        bail!("Unsupported filesystem object at {}", full_path.display());
    }
    if md.is_file() && md.nlink() > 1 {
        bail!(
            "Refusing to modify hard-linked file {}",
            full_path.display()
        );
    }

    if uid.is_some() || gid.is_some() {
        fchown(&file, uid, gid)
            .with_context(|| format!("Failed to change ownership of {}", full_path.display()))?;
    }

    file.set_permissions(fs::Permissions::from_mode(mode))
        .with_context(|| format!("Failed to set mode {:04o} on {}", mode, full_path.display()))?;

    debug!(path = %full_path.display(), mode = format_args!("{:04o}", mode), "Permissions applied");
    Ok(())
}

pub fn lstat(target_path: &Path) -> Result<Option<Metadata>> {
    match fs::symlink_metadata(target_path) {
        Ok(md) => Ok(Some(md)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("Failed to lstat {}", target_path.display())),
    }
}

pub fn is_file(target_path: &Path) -> Result<bool> {
    Ok(lstat(target_path)?.is_some_and(|md| md.file_type().is_file()))
}

pub fn is_directory(target_path: &Path) -> Result<bool> {
    Ok(lstat(target_path)?.is_some_and(|md| md.file_type().is_dir()))
}

pub fn is_symlink(target_path: &Path) -> Result<bool> {
    Ok(lstat(target_path)?.is_some_and(|md| md.file_type().is_symlink()))
}

pub fn validate_path(target_path: &Path) -> Result<PathBuf> {
    let raw = target_path.as_os_str();

    if raw.is_empty() {
        bail!("Target path cannot be empty");
    }
    if raw.as_bytes().contains(&0) {
        bail!("Target path contains a NUL byte");
    }

    let absolute = if target_path.is_absolute() {
        target_path.to_path_buf()
    } else {
        env::current_dir()
            .context("Failed to determine current directory")?
            .join(target_path)
    };

    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::RootDir => normalized.push("/"),
            Component::Normal(name) => normalized.push(name),
            Component::CurDir => {}
            Component::ParentDir => bail!(
                "Parent directory components are not allowed: {}",
                absolute.display()
            ),
            Component::Prefix(_) => bail!("Unsupported path component"),
        }
    }

    if normalized == Path::new("/") {
        bail!("Root directory cannot be used as a target");
    }

    let mut current = PathBuf::new();
    let mut components = normalized.components().peekable();

    while let Some(component) = components.next() {
        current.push(component.as_os_str());
        let is_last = components.peek().is_none();

        let Some(md) = lstat(&current)? else {
            break;
        };

        if md.file_type().is_symlink() {
            bail!(
                "Symbolic link detected in path component: {}",
                current.display()
            );
        }
        if !is_last && !md.is_dir() {
            bail!(
                "Expected path component {} to be a directory",
                current.display()
            );
        }
    }

    Ok(normalized)
}

pub fn ensure_dir(target_path: &Path, mode: u32, uid: Option<u32>, gid: Option<u32>) -> Result<()> {
    if mode & !0o7777 != 0 {
        bail!("Invalid permission mode: {:o}", mode);
    }

    let path = validate_path(target_path)?;

    create_path(&path, false)?;

    if !is_directory(&path)? {
        bail!("Expected {} to be a real directory", path.display());
    }

    set_perm(&path, mode, uid, gid)?;
    check_perm(&path, mode, uid, gid)
}

pub fn ensure_file(
    target_path: &Path,
    mode: u32,
    uid: Option<u32>,
    gid: Option<u32>,
) -> Result<()> {
    if mode & !0o7777 != 0 {
        bail!("Invalid permission mode: {:o}", mode);
    }

    let path = validate_path(target_path)?;

    create_path(&path, true)?;

    if !is_file(&path)? {
        bail!("Expected {} to be a regular file", path.display());
    }

    set_perm(&path, mode, uid, gid)?;
    check_perm(&path, mode, uid, gid)
}

pub fn check_owner(target_path: &Path, uid: u32, gid: Option<u32>) -> Result<()> {
    let path = validate_path(target_path)?;

    let Some(md) = lstat(&path)? else {
        bail!("Path does not exist: {}", path.display());
    };

    if md.file_type().is_symlink() {
        bail!("Symbolic link detected at {}", path.display());
    }

    if md.uid() != uid {
        bail!(
            "Incorrect ownership at {}: expected UID {}, found UID {}",
            path.display(),
            uid,
            md.uid()
        );
    }

    if let Some(expected) = gid
        && md.gid() != expected
    {
        bail!(
            "Incorrect group ownership at {}: expected GID {}, found GID {}",
            path.display(),
            expected,
            md.gid()
        );
    }

    Ok(())
}

pub fn read_file(target_path: &Path, max_size: u64) -> Result<Vec<u8>> {
    let path = validate_path(target_path)?;

    let file: File = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY | libc::O_CLOEXEC)
        .open(&path)
        .with_context(|| format!("Failed to open {} (symlink?)", path.display()))?;

    let md = file
        .metadata()
        .with_context(|| format!("Failed to stat {}", path.display()))?;

    if !md.is_file() {
        bail!("Expected {} to be a regular file", path.display());
    }
    if md.len() > max_size {
        bail!(
            "File {} is too large: {} bytes (max {})",
            path.display(),
            md.len(),
            max_size
        );
    }

    let capacity = usize::try_from(md.len().min(max_size)).unwrap_or(0);
    let mut buf = Vec::with_capacity(capacity);

    file.take(max_size.saturating_add(1))
        .read_to_end(&mut buf)
        .with_context(|| format!("Failed to read {}", path.display()))?;

    if buf.len() as u64 > max_size {
        bail!(
            "File {} exceeded the maximum size of {} bytes while reading",
            path.display(),
            max_size
        );
    }

    debug!(path = %path.display(), bytes = buf.len(), "File read");
    Ok(buf)
}
