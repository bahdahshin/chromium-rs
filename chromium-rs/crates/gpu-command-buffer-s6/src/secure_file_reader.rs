// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Reads files that privileged processes rely on, after checking that the file
//! and its parent directory are secure. Ports `remoting/base/secure_file_reader.{h,cc}`.
//!
//! The checks use `O_NOFOLLOW` and `O_DIRECTORY`, with the Linux values, which
//! differ between processor architectures. These values were not compared with
//! a kernel header in the source tree, including the aarch64 values. The file is
//! opened relative to the
//! checked directory through `/proc/self/fd/<fd>/<name>`, since std has no
//! `openat`. This needs `/proc` to be mounted, and reading fails without it.

use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};

use remoting_base_s1::loggable::{Location, Loggable};

/// Whether Linux uses its own values for `O_DIRECTORY` and `O_NOFOLLOW` on this
/// architecture, in place of the generic ones.
const HAS_OWN_OPEN_FLAGS: bool = cfg!(any(
    target_arch = "arm",
    target_arch = "aarch64",
    target_arch = "powerpc",
    target_arch = "powerpc64"
));
/// `O_DIRECTORY` on Linux.
const O_DIRECTORY: i32 = if HAS_OWN_OPEN_FLAGS {
    0o40000
} else {
    0o200000
};
/// `O_NOFOLLOW` on Linux.
const O_NOFOLLOW: i32 = if HAS_OWN_OPEN_FLAGS {
    0o100000
} else {
    0o400000
};
/// `O_NONBLOCK` on Linux. It stops a FIFO from blocking the open. It has no
/// effect on regular files.
const O_NONBLOCK: i32 = 0o4000;
/// `ELOOP` on Linux.
const ELOOP: i32 = 40;
/// `ENOTDIR` on Linux.
const ENOTDIR: i32 = 20;
/// `ENOENT` on Linux.
const ENOENT: i32 = 2;

/// Builds a `Loggable` for a failed system call, as `ErrnoLoggable()` in C++.
/// A symbolic link is reported as such, whatever the operation was.
fn errno_loggable(
    from_here: Location,
    operation: &str,
    path: &Path,
    error: &io::Error,
) -> Loggable {
    if error.raw_os_error() == Some(ELOOP) {
        return Loggable::new(
            from_here,
            format!(
                "'{}' is a symbolic link, which is not allowed.",
                path.display()
            ),
        );
    }
    // The text of the error comes from std, which adds the error number.
    Loggable::new(
        from_here,
        format!("Failed to {operation} '{}': {error}", path.display()),
    )
}

/// Checks that a file or directory, described by `metadata`, is owned by
/// `expected_owner_uid` and is not writable by group or others.
fn check_owner_and_mode(
    metadata: &fs::Metadata,
    path: &Path,
    expected_owner_uid: u32,
) -> Result<(), Loggable> {
    if metadata.uid() != expected_owner_uid {
        return Err(Loggable::new(
            remoting_base_s1::from_here!(),
            format!(
                "'{}' has owner UID {} (expected {expected_owner_uid}).",
                path.display(),
                metadata.uid()
            ),
        ));
    }
    let mode = metadata.mode() & 0o7777;
    if mode & 0o022 != 0 {
        return Err(Loggable::new(
            remoting_base_s1::from_here!(),
            format!(
                "'{}' is writable by group or others (mode: 0{mode:o}).",
                path.display()
            ),
        ));
    }
    Ok(())
}

/// Opens `path` as a directory without following symbolic links, and checks
/// that it is owned by `expected_owner_uid` and is not writable by group or
/// others. `None` if the directory does not exist.
fn open_secure_directory(path: &Path, expected_owner_uid: u32) -> Result<Option<File>, Loggable> {
    let directory = match OpenOptions::new()
        .read(true)
        .custom_flags(O_DIRECTORY | O_NOFOLLOW)
        .open(path)
    {
        Ok(directory) => directory,
        Err(error) => {
            if error.raw_os_error() == Some(ENOENT) {
                return Ok(None);
            }
            // With O_DIRECTORY, a symlink fails with ENOTDIR rather than ELOOP.
            let error = if error.raw_os_error() == Some(ENOTDIR)
                && fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
            {
                io::Error::from_raw_os_error(ELOOP)
            } else {
                error
            };
            return Err(errno_loggable(
                remoting_base_s1::from_here!(),
                "open directory",
                path,
                &error,
            ));
        }
    };
    let metadata = directory
        .metadata()
        .map_err(|error| errno_loggable(remoting_base_s1::from_here!(), "stat", path, &error))?;
    check_owner_and_mode(&metadata, path, expected_owner_uid)?;
    Ok(Some(directory))
}

/// Removes the separators at the end of `bytes`, as `FilePath` does. A path that
/// is only separators keeps one of them.
fn strip_trailing_separators(bytes: &[u8]) -> &[u8] {
    let end = bytes
        .iter()
        .rposition(|&byte| byte != b'/')
        .map_or(0, |index| index + 1);
    if end == 0 && !bytes.is_empty() {
        &bytes[..1]
    } else {
        &bytes[..end]
    }
}

/// The directory that holds `path`, as `base::FilePath::DirName`. Unlike
/// `Path::parent`, a `.` at the end is kept, so `a/.` is in `a`.
fn dir_name(path: &Path) -> PathBuf {
    let stripped = strip_trailing_separators(path.as_os_str().as_bytes());
    let Some(separator) = stripped.iter().rposition(|&byte| byte == b'/') else {
        return PathBuf::from(".");
    };
    let directory = strip_trailing_separators(&stripped[..=separator]);
    PathBuf::from(OsStr::from_bytes(directory))
}

/// The last component of `path`, as `base::FilePath::BaseName`. Unlike
/// `Path::file_name`, `.` and `..` are returned as they are.
fn base_name(path: &Path) -> OsString {
    let stripped = strip_trailing_separators(path.as_os_str().as_bytes());
    let name = match stripped.iter().rposition(|&byte| byte == b'/') {
        Some(separator) if separator + 1 < stripped.len() => &stripped[separator + 1..],
        _ => stripped,
    };
    OsString::from_vec(name.to_vec())
}

/// Reads the file at `path` after checking that it and its parent directory
/// are secure:
///
/// - Neither the file nor its parent directory is a symbolic link. Only the
///   immediate parent directory is checked; its ancestors are not, so `path`
///   should be in a trusted hierarchy.
/// - Both are owned by `expected_owner_uid` and are not writable by group or
///   others.
/// - The file is a regular file of at most `max_size_bytes`.
///
/// Returns `Ok(None)` if the parent directory or the file does not exist.
/// Returns an error if a check fails, including when the parent directory is
/// insecure but the file does not exist, or if the file cannot be read.
/// Performs blocking file I/O.
pub fn read_secure_file(
    path: &Path,
    expected_owner_uid: u32,
    max_size_bytes: usize,
) -> Result<Option<Vec<u8>>, Loggable> {
    let directory_path = dir_name(path);
    let Some(directory) = open_secure_directory(&directory_path, expected_owner_uid)? else {
        return Ok(None);
    };
    // Opens the file relative to the checked directory, without following a
    // symbolic link in the last component.
    let directory_link = PathBuf::from(format!("/proc/self/fd/{}", directory.as_raw_fd()));
    // Without `/proc`, the open below would fail as if the file did not exist.
    fs::symlink_metadata(&directory_link)
        .map_err(|error| errno_loggable(remoting_base_s1::from_here!(), "open", path, &error))?;
    // As `openat`, an absolute name replaces the directory, as in C++.
    let file_path = directory_link.join(base_name(path));
    let file = match OpenOptions::new()
        .read(true)
        .custom_flags(O_NOFOLLOW | O_NONBLOCK)
        .open(&file_path)
    {
        Ok(file) => file,
        Err(error) => {
            if error.raw_os_error() == Some(ENOENT) {
                return Ok(None);
            }
            return Err(errno_loggable(
                remoting_base_s1::from_here!(),
                "open",
                path,
                &error,
            ));
        }
    };
    let metadata = file
        .metadata()
        .map_err(|error| errno_loggable(remoting_base_s1::from_here!(), "stat", path, &error))?;
    if !metadata.file_type().is_file() {
        return Err(Loggable::new(
            remoting_base_s1::from_here!(),
            format!("'{}' is not a regular file.", path.display()),
        ));
    }
    check_owner_and_mode(&metadata, path, expected_owner_uid)?;
    if metadata.len() > u64::try_from(max_size_bytes).unwrap_or(u64::MAX) {
        return Err(Loggable::new(
            remoting_base_s1::from_here!(),
            format!(
                "'{}' exceeds the size limit ({} > {max_size_bytes} bytes).",
                path.display(),
                metadata.len()
            ),
        ));
    }

    // The size limit is enforced again while reading, in case the file has
    // grown since it was checked. Reading one byte past the limit detects it.
    let mut content = Vec::new();
    let limit = u64::try_from(max_size_bytes)
        .unwrap_or(u64::MAX)
        .saturating_add(1);
    let read_result = (&file).take(limit).read_to_end(&mut content);
    if read_result.is_err() || content.len() > max_size_bytes {
        return Err(Loggable::new(
            remoting_base_s1::from_here!(),
            format!("Failed to read '{}'.", path.display()),
        ));
    }
    Ok(Some(content))
}

/// Checks that `path` is a directory that is not a symbolic link, is owned by
/// `expected_owner_uid`, and is not writable by group or others. Only `path`
/// itself is checked; its ancestors are trusted. Useful before writing a file
/// into the directory.
///
/// Returns an error if the directory does not exist or a check fails.
/// Performs blocking file I/O.
pub fn check_secure_directory(path: &Path, expected_owner_uid: u32) -> Result<(), Loggable> {
    match open_secure_directory(path, expected_owner_uid)? {
        Some(_) => Ok(()),
        None => Err(errno_loggable(
            remoting_base_s1::from_here!(),
            "open directory",
            path,
            &io::Error::from_raw_os_error(ENOENT),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::Permissions;
    use std::os::unix::fs::{symlink, PermissionsExt};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    const MAX_SIZE_BYTES: usize = 1024;
    const CONTENT: &[u8] = b"content";

    /// A temporary directory, removed when dropped. It stands in for
    /// `base::ScopedTempDir`.
    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new() -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0);
            let name = format!(
                "secure-file-reader-test-{}-{}-{nanos}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            );
            let path = std::env::temp_dir().join(name);
            fs::create_dir_all(&path).expect("create temporary directory");
            Self { path }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn set_mode(path: &Path, mode: u32) {
        fs::set_permissions(path, Permissions::from_mode(mode)).expect("set permissions");
    }

    /// The fixture of the C++ test: a `dir` inside the temporary directory,
    /// with `file` in it.
    struct Fixture {
        temp_dir: TempDir,
        directory: PathBuf,
        file: PathBuf,
        current_uid: u32,
    }

    impl Fixture {
        fn new() -> Self {
            let temp_dir = TempDir::new();
            let directory = temp_dir.path.join("dir");
            let file = directory.join("file");
            let current_uid = fs::metadata(&temp_dir.path).expect("metadata").uid();
            Self {
                temp_dir,
                directory,
                file,
                current_uid,
            }
        }

        fn create_directory(&self, mode: u32) {
            fs::create_dir_all(&self.directory).expect("create directory");
            set_mode(&self.directory, mode);
        }

        fn create_file(&self, content: &[u8], file_mode: u32, directory_mode: u32) {
            self.create_directory(directory_mode);
            fs::write(&self.file, content).expect("write file");
            set_mode(&self.file, file_mode);
        }

        fn read(&self) -> Result<Option<Vec<u8>>, Loggable> {
            read_secure_file(&self.file, self.current_uid, MAX_SIZE_BYTES)
        }
    }

    /// Returns the message of `result`'s error, or panics if it is not an error
    /// that contains `substring`.
    fn assert_error_contains<T: std::fmt::Debug>(result: Result<T, Loggable>, substring: &str) {
        match result {
            Ok(value) => panic!("expected an error containing {substring:?}, got {value:?}"),
            Err(error) => assert!(
                error.to_string().contains(substring),
                "{error} does not contain {substring:?}"
            ),
        }
    }

    #[test]
    fn reads_secure_file() {
        let fixture = Fixture::new();
        fixture.create_file(CONTENT, 0o600, 0o700);
        assert_eq!(fixture.read().ok(), Some(Some(CONTENT.to_vec())));
    }

    #[test]
    fn reads_empty_file() {
        let fixture = Fixture::new();
        fixture.create_file(b"", 0o600, 0o700);
        assert_eq!(fixture.read().ok(), Some(Some(Vec::new())));
    }

    #[test]
    fn accepts_readable_by_others() {
        let fixture = Fixture::new();
        fixture.create_file(CONTENT, 0o644, 0o755);
        assert_eq!(fixture.read().ok(), Some(Some(CONTENT.to_vec())));
    }

    #[test]
    fn accepts_file_at_size_limit() {
        let fixture = Fixture::new();
        let max_content = vec![b'a'; MAX_SIZE_BYTES];
        fixture.create_file(&max_content, 0o600, 0o700);
        assert_eq!(fixture.read().ok(), Some(Some(max_content)));
    }

    #[test]
    fn returns_none_if_directory_is_missing() {
        let fixture = Fixture::new();
        assert_eq!(fixture.read().ok(), Some(None));
    }

    #[test]
    fn returns_none_if_file_is_missing() {
        let fixture = Fixture::new();
        fixture.create_directory(0o700);
        assert_eq!(fixture.read().ok(), Some(None));
    }

    #[test]
    fn rejects_insecure_directory_even_if_file_is_missing() {
        let fixture = Fixture::new();
        fixture.create_directory(0o770);
        assert_error_contains(fixture.read(), "writable by group or others");
    }

    #[test]
    fn rejects_symlink_file() {
        let fixture = Fixture::new();
        fixture.create_directory(0o700);
        let target = fixture.temp_dir.path.join("target");
        fs::write(&target, CONTENT).expect("write target");
        symlink(&target, &fixture.file).expect("symlink");
        assert_error_contains(fixture.read(), "symbolic link");
    }

    #[test]
    fn rejects_symlink_directory() {
        let fixture = Fixture::new();
        let real_directory = fixture.temp_dir.path.join("real");
        fs::create_dir_all(&real_directory).expect("create real directory");
        fs::write(real_directory.join("file"), CONTENT).expect("write file");
        symlink(&real_directory, &fixture.directory).expect("symlink");
        assert_error_contains(fixture.read(), "symbolic link");
    }

    #[test]
    fn rejects_dangling_symlink_directory() {
        let fixture = Fixture::new();
        symlink(
            fixture.temp_dir.path.join("nonexistent"),
            &fixture.directory,
        )
        .expect("symlink");
        assert_error_contains(fixture.read(), &fixture.directory.display().to_string());
    }

    #[test]
    fn rejects_regular_file_as_directory() {
        let fixture = Fixture::new();
        fs::write(&fixture.directory, CONTENT).expect("write file");
        assert_error_contains(fixture.read(), &fixture.directory.display().to_string());
    }

    #[test]
    fn rejects_directory_as_file() {
        let fixture = Fixture::new();
        fixture.create_directory(0o700);
        fs::create_dir_all(&fixture.file).expect("create directory as file");
        assert_error_contains(fixture.read(), "not a regular file");
    }

    #[test]
    fn rejects_dot_as_file_name() {
        // `dir/.` names the directory itself, which is not a regular file.
        let fixture = Fixture::new();
        fixture.create_directory(0o700);
        assert_error_contains(
            read_secure_file(
                &fixture.directory.join("."),
                fixture.current_uid,
                MAX_SIZE_BYTES,
            ),
            "is not a regular file",
        );
    }

    #[test]
    fn dir_name_and_base_name_follow_file_path() {
        let cases = [
            ("a/b", "a", "b"),
            ("a/b/", "a", "b"),
            ("a/.", "a", "."),
            ("file", ".", "file"),
            ("/file", "/", "file"),
            ("/", "/", "/"),
            ("", ".", ""),
        ];
        for (path, directory, base) in cases {
            assert_eq!(
                dir_name(Path::new(path)),
                PathBuf::from(directory),
                "{path:?}"
            );
            assert_eq!(base_name(Path::new(path)), OsString::from(base), "{path:?}");
        }
    }

    #[test]
    fn rejects_fifo_without_blocking() {
        let fixture = Fixture::new();
        fixture.create_directory(0o700);
        // std has no mkfifo, so the command is run.
        let status = std::process::Command::new("mkfifo")
            .arg("-m")
            .arg("600")
            .arg(&fixture.file)
            .status()
            .expect("run mkfifo");
        assert!(status.success());
        assert_error_contains(fixture.read(), "not a regular file");
    }

    #[test]
    fn rejects_wrong_owner() {
        // The file can't be owned by another user than its directory without
        // root, so the owner check of the parent directory fails first.
        let fixture = Fixture::new();
        fixture.create_file(CONTENT, 0o600, 0o700);
        let wrong_uid = fixture.current_uid.wrapping_add(1);
        assert_error_contains(
            read_secure_file(&fixture.file, wrong_uid, MAX_SIZE_BYTES),
            &format!("'{}' has owner UID", fixture.directory.display()),
        );
    }

    #[test]
    fn rejects_group_or_world_writable_file() {
        let fixture = Fixture::new();
        for mode in [0o620, 0o602] {
            fixture.create_file(CONTENT, mode, 0o700);
            assert_error_contains(
                fixture.read(),
                &format!(
                    "'{}' is writable by group or others",
                    fixture.file.display()
                ),
            );
        }
    }

    #[test]
    fn rejects_group_or_world_writable_directory() {
        let fixture = Fixture::new();
        for mode in [0o770, 0o707] {
            fixture.create_file(CONTENT, 0o600, mode);
            assert_error_contains(
                fixture.read(),
                &format!(
                    "'{}' is writable by group or others",
                    fixture.directory.display()
                ),
            );
        }
    }

    #[test]
    fn rejects_oversized_file() {
        let fixture = Fixture::new();
        fixture.create_file(&vec![b'a'; MAX_SIZE_BYTES + 1], 0o600, 0o700);
        assert_error_contains(fixture.read(), "exceeds the size limit");
    }

    #[test]
    fn check_secure_directory_accepts_secure_directory() {
        let fixture = Fixture::new();
        fixture.create_directory(0o755);
        assert!(check_secure_directory(&fixture.directory, fixture.current_uid).is_ok());
    }

    #[test]
    fn check_secure_directory_rejects_missing_directory() {
        let fixture = Fixture::new();
        assert_error_contains(
            check_secure_directory(&fixture.directory, fixture.current_uid),
            &fixture.directory.display().to_string(),
        );
    }

    #[test]
    fn check_secure_directory_rejects_symlink() {
        let fixture = Fixture::new();
        let real_directory = fixture.temp_dir.path.join("real");
        fs::create_dir_all(&real_directory).expect("create real directory");
        symlink(&real_directory, &fixture.directory).expect("symlink");
        assert_error_contains(
            check_secure_directory(&fixture.directory, fixture.current_uid),
            "symbolic link",
        );
    }

    #[test]
    fn check_secure_directory_rejects_regular_file() {
        let fixture = Fixture::new();
        fs::write(&fixture.directory, CONTENT).expect("write file");
        assert_error_contains(
            check_secure_directory(&fixture.directory, fixture.current_uid),
            &fixture.directory.display().to_string(),
        );
    }

    #[test]
    fn check_secure_directory_rejects_wrong_owner() {
        let fixture = Fixture::new();
        fixture.create_directory(0o700);
        let wrong_uid = fixture.current_uid.wrapping_add(1);
        assert_error_contains(
            check_secure_directory(&fixture.directory, wrong_uid),
            "has owner UID",
        );
    }

    #[test]
    fn check_secure_directory_rejects_writable_by_others() {
        let fixture = Fixture::new();
        fixture.create_directory(0o777);
        assert_error_contains(
            check_secure_directory(&fixture.directory, fixture.current_uid),
            "writable by group or others",
        );
    }
}
