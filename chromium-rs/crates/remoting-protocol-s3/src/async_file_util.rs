// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/async_file_util.h` and `remoting/base/async_file_util.cc`,
//! for the blocking part of each operation.
//!
//! The C++ functions post the blocking work to a thread pool and call back with
//! the result. This port has no thread pool in this crate, so the `*Async`
//! entry points are not ported. The work they post is here as the functions
//! below, which block and return the result. A `FileErrorOr<T>` is a
//! `Result<T, std::io::Error>`.

use std::collections::hash_map::RandomState;
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// `WriteFileAsync`'s work: writes `content` to `file`, creating or truncating it.
/// The file gets the default permissions, as `base::WriteFile` gives it.
pub fn write_file(file: &Path, content: &[u8]) -> io::Result<()> {
    fs::write(file, content)
}

/// The work of `WriteImportantFileAndEnsureParentDirAsync`: creates the parent
/// directory of `file` if it is missing, then writes the file atomically.
///
/// As `base::ImportantFileWriter::WriteFileAtomically` does, the content goes to
/// a temporary file in the same directory, which is flushed to disk and then
/// renamed over `file`. The temporary file has a unique name, and it is created
/// with mode 0600 on Unix, as `mkstemp` creates it, so the file that replaces
/// `file` is private. The parent directory is created with the default
/// permissions, as `CreateDirectoryAndGetError` does.
pub fn write_important_file_and_ensure_parent_dir(file: &Path, content: &[u8]) -> io::Result<()> {
    if let Some(parent) = file.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let (temp, mut out) = create_temporary_file_next_to(file)?;
    let result = (|| -> io::Result<()> {
        out.write_all(content)?;
        out.sync_all()?;
        drop(out);
        fs::rename(&temp, file)
    })();
    if result.is_err() {
        // Best effort: do not leave the temporary file behind.
        let _ = fs::remove_file(&temp);
    }
    result
}

/// Creates a new temporary file next to `file`, with a name that is not in use.
/// The name is `<file name>.<random hex>.tmp`. The random part comes from the
/// hash seed of the standard library, which is random for each process and for
/// each call.
fn create_temporary_file_next_to(file: &Path) -> io::Result<(PathBuf, fs::File)> {
    const ATTEMPTS: u32 = 100;
    let base_name = file.file_name().unwrap_or_default().to_os_string();
    for _ in 0..ATTEMPTS {
        let mut name = base_name.clone();
        name.push(format!(".{:016x}.tmp", random_u64()));
        let temp = file.with_file_name(name);
        match open_new_private(&temp) {
            Ok(out) => return Ok((temp, out)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free name for the temporary file",
    ))
}

/// A random 64-bit value, from the hash seed of the standard library.
fn random_u64() -> u64 {
    RandomState::new().build_hasher().finish()
}

/// Creates `path`, which must not exist yet, with mode 0600 on Unix.
#[cfg(unix)]
fn open_new_private(path: &Path) -> io::Result<fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
}

/// Creates `path`, which must not exist yet.
#[cfg(not(unix))]
fn open_new_private(path: &Path) -> io::Result<fs::File> {
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
}

/// The work of `WriteFileWithPermissionsAsync` (POSIX only): creates or
/// truncates `file` with the mode `permissions`, as `creat()` does. The mode is
/// masked by the umask, and it only applies when the file is created.
///
/// A failure of the final `close()` is not reported, because the file is closed
/// when it is dropped.
#[cfg(unix)]
pub fn write_file_with_permissions(
    file: &Path,
    content: &[u8],
    permissions: u32,
) -> io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut out = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(permissions)
        .open(file)?;
    out.write_all(content)?;
    Ok(())
}

/// The work of `ReadFileAsync`: reads the whole file as bytes. The C++ code
/// reads into a `std::string`, which can hold any bytes, so this returns bytes.
pub fn read_file(file: &Path) -> io::Result<Vec<u8>> {
    fs::read(file)
}

/// The work of `DeleteFileAsync`: `base::DeleteFile`, which is not recursive. A
/// symbolic link is removed, not its target. An empty directory is removed, and a
/// directory with entries is an error. A path that does not exist is deleted
/// already, so it is not an error, as in the C++ code.
pub fn delete_file(file: &Path) -> io::Result<()> {
    let metadata = match fs::symlink_metadata(file) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    let result = if metadata.is_dir() {
        fs::remove_dir(file)
    } else {
        fs::remove_file(file)
    };
    match result {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// The work of `FileExistsAsync`: `base::PathExists`. It is true when the path
/// can be seen, whatever its type. Symbolic links are followed, so a dangling
/// link is `false`. A failed lookup is `false`, as in the C++ code, which does
/// not report why.
pub fn file_exists(file: &Path) -> bool {
    fs::metadata(file).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "remoting-protocol-s3-{}-{}",
            name,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create scratch dir");
        dir
    }

    #[test]
    fn write_then_read_round_trips_bytes() {
        let dir = scratch_dir("round-trip");
        let file = dir.join("a.txt");
        write_file(&file, &[0xff, 0x00, b'x']).expect("write");
        assert_eq!(read_file(&file).expect("read"), vec![0xff, 0x00, b'x']);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn important_write_creates_parent_and_leaves_no_temp_file() {
        let dir = scratch_dir("important");
        let file = dir.join("nested").join("config.json");
        write_important_file_and_ensure_parent_dir(&file, b"{}").expect("write");
        assert_eq!(read_file(&file).expect("read"), b"{}".to_vec());
        let names: Vec<_> = fs::read_dir(dir.join("nested"))
            .expect("list")
            .map(|entry| entry.expect("entry").file_name())
            .collect();
        assert_eq!(names, vec![std::ffi::OsString::from("config.json")]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn important_write_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch_dir("important-mode");
        let file = dir.join("config.json");
        write_important_file_and_ensure_parent_dir(&file, b"secret").expect("write");
        let mode = fs::metadata(&file).expect("meta").permissions().mode();
        assert_eq!(mode & 0o077, 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn delete_then_exists_is_false() {
        let dir = scratch_dir("delete");
        let file = dir.join("b.txt");
        write_file(&file, b"x").expect("write");
        assert!(file_exists(&file));
        delete_file(&file).expect("delete");
        assert!(!file_exists(&file));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn delete_missing_file_is_not_an_error() {
        let dir = scratch_dir("delete-missing");
        assert!(delete_file(&dir.join("missing")).is_ok());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn delete_removes_an_empty_directory_only() {
        let dir = scratch_dir("delete-dir");
        let empty = dir.join("empty");
        fs::create_dir(&empty).expect("mkdir");
        delete_file(&empty).expect("delete empty directory");
        assert!(!file_exists(&empty));
        let full = dir.join("full");
        fs::create_dir(&full).expect("mkdir");
        write_file(&full.join("x"), b"x").expect("write");
        assert!(delete_file(&full).is_err());
        assert!(file_exists(&full));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_missing_file_is_an_error_not_empty() {
        let dir = scratch_dir("missing");
        assert!(read_file(&dir.join("missing")).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn write_with_permissions_creates_file_with_mode() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch_dir("perm");
        let file = dir.join("secret");
        write_file_with_permissions(&file, b"key", 0o600).expect("write");
        let mode = fs::metadata(&file).expect("meta").permissions().mode();
        // The umask can only remove bits, so the owner bits are always present.
        assert_eq!(mode & 0o600, 0o600);
        assert_eq!(mode & 0o077, 0);
        let _ = fs::remove_dir_all(&dir);
    }
}
