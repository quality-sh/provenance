use crate::wiki::publish::PublishError;
use camino::Utf8Path;
use std::fs::File;
use std::path::{Component, Path, PathBuf};

/// Normalize only fixed OS-level root prefixes before the no-follow descent.
///
/// On macOS the system temp area lives under `/var -> private/var` (and
/// similarly `/tmp` and `/etc`), so rewriting only those root-level OS symlinks
/// preserves standard temp paths without following any user-created symlink
/// ancestor.
#[cfg(target_os = "macos")]
pub(super) fn normalize_parent_for_walk(parent: &Path) -> PathBuf {
    let mut components = parent.components();
    if !matches!(components.next(), Some(Component::RootDir)) {
        return parent.to_path_buf();
    }
    let Some(Component::Normal(first)) = components.next() else {
        return parent.to_path_buf();
    };
    let Some(name) = first.to_str() else {
        return parent.to_path_buf();
    };
    if !matches!(name, "var" | "tmp" | "etc") {
        return parent.to_path_buf();
    }
    let root_entry = Path::new("/").join(name);
    let expected_target = Path::new("private").join(name);
    let Ok(target) = std::fs::read_link(&root_entry) else {
        return parent.to_path_buf();
    };
    if target != expected_target && target != Path::new("/private").join(name) {
        return parent.to_path_buf();
    }
    let mut normalized = PathBuf::from("/private");
    normalized.push(name);
    normalized.extend(components);
    normalized
}

#[cfg(windows)]
pub(super) fn normalize_parent_for_walk(parent: &Path) -> PathBuf {
    normalize_verbatim_prefix_for_walk(parent)
}

#[cfg(not(any(target_os = "macos", windows)))]
pub(super) fn normalize_parent_for_walk(parent: &Path) -> PathBuf {
    parent.to_path_buf()
}

#[cfg(windows)]
fn normalize_verbatim_prefix_for_walk(path: &Path) -> PathBuf {
    use std::ffi::OsString;
    use std::path::Prefix;

    let mut components = path.components();
    let Some(Component::Prefix(prefix)) = components.next() else {
        return path.to_path_buf();
    };
    let mut normalized = match prefix.kind() {
        Prefix::VerbatimDisk(drive) => PathBuf::from(format!("{}:", char::from(drive))),
        Prefix::VerbatimUNC(server, share) => {
            let mut root = OsString::from(r"\\");
            root.push(server);
            root.push(r"\");
            root.push(share);
            PathBuf::from(root)
        }
        _ => return path.to_path_buf(),
    };
    normalized.extend(components);
    normalized
}

pub(super) fn open_or_create_parent(
    parent: &Utf8Path,
    output: &Utf8Path,
) -> Result<File, PublishError> {
    let parent_for_walk = normalize_parent_for_walk(parent.as_std_path());
    let mut components = parent_for_walk.components().peekable();
    let mut current_path = PathBuf::new();
    let mut current = match components.peek().copied() {
        Some(Component::Prefix(prefix)) => {
            current_path.push(prefix.as_os_str());
            components.next();
            if matches!(components.peek(), Some(Component::RootDir)) {
                current_path.push(std::path::MAIN_SEPARATOR_STR);
                components.next();
            } else {
                return Err(PublishError::InvalidOutputPath {
                    path: output.to_path_buf(),
                    detail: "drive-relative output paths are unsupported".to_string(),
                });
            }
            open_directory_no_follow(&current_path)
                .map_err(|error| PublishError::io("open output parent root", parent, error))?
        }
        Some(Component::RootDir) => {
            current_path.push(std::path::MAIN_SEPARATOR_STR);
            components.next();
            open_directory_no_follow(&current_path)
                .map_err(|error| PublishError::io("open output parent root", parent, error))?
        }
        _ => {
            current_path.push(".");
            open_directory_no_follow(&current_path)
                .map_err(|error| PublishError::io("open current directory", parent, error))?
        }
    };

    for component in components {
        let leaf = match component {
            Component::CurDir => continue,
            Component::ParentDir => "..",
            Component::Normal(leaf) => {
                leaf.to_str().ok_or_else(|| PublishError::InvalidOutputPath {
                    path: output.to_path_buf(),
                    detail: "output parent contains a non-UTF-8 path component".to_string(),
                })?
            }
            Component::Prefix(_) | Component::RootDir => {
                return Err(PublishError::InvalidOutputPath {
                    path: output.to_path_buf(),
                    detail: "output parent contains an invalid path component".to_string(),
                })
            }
        };
        current_path.push(leaf);
        match open_child_directory_no_follow(&current, leaf) {
            Ok(next) => current = next,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let display_path = Utf8Path::from_path(&current_path).unwrap_or(parent);
                match fs_at::OpenOptions::default().mkdir_at(&current, leaf) {
                    Ok(_) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(error) => {
                        return Err(PublishError::io(
                            "create output parent directory",
                            display_path,
                            error,
                        ));
                    }
                }
                current = open_child_directory_no_follow(&current, leaf).map_err(|error| {
                    PublishError::io("open created output parent directory", display_path, error)
                })?;
            }
            Err(_) => {
                return Err(PublishError::InvalidOutputPath {
                    path: output.to_path_buf(),
                    detail: format!(
                        "output parent ancestor {} must be a real directory",
                        current_path.display()
                    ),
                });
            }
        }
    }
    Ok(current)
}

#[cfg(unix)]
pub(in crate::wiki::publish) fn open_child_directory_no_follow(
    parent: &File,
    leaf: &str,
) -> std::io::Result<File> {
    rustix::fs::openat(
        parent,
        leaf,
        rustix::fs::OFlags::RDONLY
            | rustix::fs::OFlags::DIRECTORY
            | rustix::fs::OFlags::NOFOLLOW
            | rustix::fs::OFlags::CLOEXEC,
        rustix::fs::Mode::empty(),
    )
    .map(File::from)
    .map_err(std::io::Error::from)
}

#[cfg(windows)]
pub(in crate::wiki::publish) fn open_child_directory_no_follow(
    parent: &File,
    leaf: &str,
) -> std::io::Result<File> {
    use std::os::windows::fs::MetadataExt;

    let mut options = fs_at::OpenOptions::default();
    options.read(true).follow(false);
    let directory = options.open_dir_at(parent, leaf)?;
    if directory.metadata()?.file_attributes() & 0x0000_0400 != 0 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "directory is a reparse point",
        ));
    }
    Ok(directory)
}

#[cfg(not(any(unix, windows)))]
pub(in crate::wiki::publish) fn open_child_directory_no_follow(
    parent: &File,
    leaf: &str,
) -> std::io::Result<File> {
    let mut options = fs_at::OpenOptions::default();
    options.follow(false);
    options.open_dir_at(parent, leaf)
}

#[cfg(unix)]
pub(in crate::wiki::publish) fn open_directory_no_follow(path: &Path) -> std::io::Result<File> {
    rustix::fs::openat(
        rustix::fs::CWD,
        path,
        rustix::fs::OFlags::RDONLY
            | rustix::fs::OFlags::DIRECTORY
            | rustix::fs::OFlags::NOFOLLOW
            | rustix::fs::OFlags::CLOEXEC,
        rustix::fs::Mode::empty(),
    )
    .map(File::from)
    .map_err(std::io::Error::from)
}

#[cfg(windows)]
pub(in crate::wiki::publish) fn open_directory_no_follow(path: &Path) -> std::io::Result<File> {
    use std::os::windows::fs::MetadataExt;
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    let directory = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0x1 | 0x2 | 0x4)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
    if directory.metadata()?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "output parent is a reparse point",
        ));
    }
    Ok(directory)
}

#[cfg(not(any(unix, windows)))]
pub(in crate::wiki::publish) fn open_directory_no_follow(path: &Path) -> std::io::Result<File> {
    File::open(path)
}
