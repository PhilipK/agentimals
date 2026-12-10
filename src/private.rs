//! Files and folders only their owner can read or write.

use std::io::Write;
use std::path::{Path, PathBuf};

/// The file to replace for `path`, which may be a link into someone's dotfiles and stays one.
pub fn behind_links(path: &Path) -> PathBuf {
    match std::fs::canonicalize(path) {
        Ok(real) => real,
        Err(_) => std::fs::read_link(path).map_or(path.to_path_buf(), |to| path.with_file_name(to)),
    }
}

/// Write a new file only this user can read. Fails when `path` exists, even as a link, so nobody
/// can have put something there for us to write into.
pub fn create(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut open = std::fs::OpenOptions::new();
    open.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    let mut file = open.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// Make a folder of our own (and those above it) that only this user can enter, also when an
/// older version left it open.
#[cfg(unix)]
pub fn create_dir(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
}

/// Make a folder (and those above it). On Windows it is in the user's own profile, which others
/// cannot enter already.
#[cfg(not(unix))]
pub fn create_dir(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)
}

/// Whether a folder is this user's, and nobody else can put anything in it.
#[cfg(target_os = "linux")]
pub fn is_dir(dir: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    dir.is_absolute()
        && std::fs::metadata(dir)
            .is_ok_and(|m| m.is_dir() && m.uid() == unsafe { libc::geteuid() } && m.mode() & 0o022 == 0)
}

/// Like `create`, in place of whatever is there.
#[cfg(target_os = "linux")]
pub fn replace(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => create(path, bytes),
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn nothing_is_written_through_a_link() {
        let dir = std::env::temp_dir().join(format!("agentimals-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir(&dir).unwrap();
        let (other, path) = (dir.join("other"), dir.join("script.js"));
        std::fs::write(&other, "other").unwrap();
        symlink(&other, &path).unwrap();
        assert!(super::create(&path, b"ours").is_err());
        super::replace(&path, b"ours").unwrap();
        assert_eq!(std::fs::read_to_string(&other).unwrap(), "other");
        let meta = std::fs::symlink_metadata(&path).unwrap();
        assert!(meta.is_file());
        assert_eq!(meta.permissions().mode() & 0o777, 0o600);
        // And again, over its own.
        super::replace(&path, b"more").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "more");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
