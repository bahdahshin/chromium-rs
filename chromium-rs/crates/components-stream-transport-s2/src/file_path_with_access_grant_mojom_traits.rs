// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/remote_cocoa/common/file_path_with_access_grant_mojom_traits.{h,cc}`.
//!
//! The mojo struct traits of `remote_cocoa.mojom.FilePathWithAccessGrant`. The
//! generated Rust bindings of that mojom are not in `chromium-mojom`, so its
//! wire form is the struct [`FilePathWithAccessGrantMojom`] below, with the
//! fields of the `.mojom` file. The serialization is `path()` and
//! `access_grant()`, and the deserialization is [`read`]. It applies the same
//! checks as `StructTraits::Read()`.
//!
//! Differences from the C++: the `FilePath` of the mojom is a UTF-8 string, so
//! the path is converted with `String` and `PathBuf`. A path that is not UTF-8
//! cannot be sent, and [`path_to_mojom`] returns `None` for it.

use std::path::PathBuf;

use components_payments_s2::file_path_with_access_grant::{
    FilePathWithAccessGrant, MAX_FILE_ACCESS_GRANT_SIZE,
};

/// The wire form of `remote_cocoa.mojom.FilePathWithAccessGrant`:
/// `mojo_base.mojom.FilePath path; array<uint8> access_grant;`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FilePathWithAccessGrantMojom {
    /// `mojo_base.mojom.FilePath`: the path as a UTF-8 string.
    pub path: String,
    /// The serialized access grant. May hold any bytes.
    pub access_grant: Vec<u8>,
}

/// `StructTraits::path(input)`, in the form of the wire string. `None` when the
/// path is not UTF-8, which the mojom cannot carry.
pub fn path_to_mojom(input: &FilePathWithAccessGrant) -> Option<String> {
    input
        .path_without_acquiring_access()
        .to_str()
        .map(str::to_owned)
}

/// `StructTraits::access_grant(input)`.
pub fn access_grant_to_mojom(input: &FilePathWithAccessGrant) -> Vec<u8> {
    input.access_grant().to_vec()
}

/// Serializes `input`: the wire form of the path and the access grant. `None`
/// when the path is not UTF-8.
pub fn write(input: &FilePathWithAccessGrant) -> Option<FilePathWithAccessGrantMojom> {
    Some(FilePathWithAccessGrantMojom {
        path: path_to_mojom(input)?,
        access_grant: access_grant_to_mojom(input),
    })
}

/// `StructTraits::Read(data, out)`. Returns `None` where the C++ returns false:
/// an access grant over `kMaxFileAccessGrantSize` bytes, and an access grant with
/// an empty or relative path.
pub fn read(data: FilePathWithAccessGrantMojom) -> Option<FilePathWithAccessGrant> {
    let path = PathBuf::from(data.path);
    let access_grant = data.access_grant;
    if access_grant.len() > MAX_FILE_ACCESS_GRANT_SIZE {
        return None;
    }
    if !access_grant.is_empty() && (path.as_os_str().is_empty() || !path.is_absolute()) {
        return None;
    }
    Some(FilePathWithAccessGrant::create_with_raw_access_grant_for_testing(path, access_grant))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use components_payments_s2::file_path_with_access_grant::{
        acquire_access_and_extract_file_paths, create_file_paths_with_access_grants,
        wrap_file_paths_without_access_grants, FileAccessGrants,
    };

    use super::*;

    /// The macOS grant calls, as a fake that accepts exactly one grant per path:
    /// the grant of a path is its own bytes, and only an existing path has one.
    struct FakeGrants;

    /// The grant that the fake creates for `path`.
    fn grant_for(path: &Path) -> Vec<u8> {
        let mut grant = b"grant:".to_vec();
        grant.extend_from_slice(path.as_os_str().as_encoded_bytes());
        grant
    }

    impl FileAccessGrants for FakeGrants {
        fn create_grant(&self, path: &Path) -> Option<Vec<u8>> {
            path.exists().then(|| grant_for(path))
        }

        fn acquire_grant(&self, path: &Path, grant: &[u8]) -> bool {
            grant == grant_for(path).as_slice()
        }
    }

    /// A temporary directory of the test, removed when dropped.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir()
                .join(format!("stream-transport-s2-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            if fs::create_dir_all(&path).is_err() {
                panic!("cannot create the temporary directory");
            }
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// `SerializeAndDeserialize<mojom::FilePathWithAccessGrant>`: the output when
    /// the round trip succeeds, and `None` when the read rejects the message.
    fn serialize_and_deserialize(
        input: &FilePathWithAccessGrant,
    ) -> Option<FilePathWithAccessGrant> {
        read(write(input)?)
    }

    #[test]
    fn existing_file_dir_and_symlink() {
        let temp_dir = TempDir::new("existing");
        let file_path = temp_dir.path().join("sample.txt");
        let dir_path = temp_dir.path().join("subdir");
        let symlink_path = temp_dir.path().join("link.txt");
        assert!(fs::write(&file_path, "hello").is_ok());
        assert!(fs::create_dir(&dir_path).is_ok());
        assert!(std::os::unix::fs::symlink(&file_path, &symlink_path).is_ok());

        for path in [file_path, dir_path, symlink_path] {
            let input =
                FilePathWithAccessGrant::create_with_access_grant(true, &FakeGrants, path.clone());
            assert!(input.has_access_grant(), "{}", path.display());

            let Some(output) = serialize_and_deserialize(&input) else {
                panic!("the round trip failed for {}", path.display());
            };
            assert_eq!(output, input);
            assert!(
                output.acquire_access(true, &FakeGrants),
                "{}",
                path.display()
            );
            // Symlink paths must not be rewritten to their canonical target.
            assert_eq!(output.path_without_acquiring_access(), path);
        }
    }

    #[test]
    fn nonexistent_and_relative_paths_fallback() {
        let temp_dir = TempDir::new("missing");
        let missing_path = temp_dir.path().join("does_not_exist.txt");
        let relative_path = PathBuf::from("relative/file.txt");

        for path in [missing_path, relative_path] {
            let input =
                FilePathWithAccessGrant::create_with_access_grant(true, &FakeGrants, path.clone());
            assert!(!input.has_access_grant());

            let Some(output) = serialize_and_deserialize(&input) else {
                panic!("the round trip failed for {}", path.display());
            };
            assert!(!output.has_access_grant());
            assert!(!output.acquire_access(true, &FakeGrants));
            assert_eq!(output.path_without_acquiring_access(), path);
        }
    }

    #[test]
    fn malformed_access_grant() {
        let path = PathBuf::from("/tmp/fake_path.txt");
        let raw_bytes = vec![0xde, 0xad, 0xbe, 0xef];
        let input = FilePathWithAccessGrant::create_with_raw_access_grant_for_testing(
            path.clone(),
            raw_bytes.clone(),
        );

        let Some(output) = serialize_and_deserialize(&input) else {
            panic!("the round trip failed");
        };
        assert_eq!(output.access_grant(), raw_bytes.as_slice());
        // The grant was not made by the fake, so the acquisition fails.
        assert!(!output.acquire_access(true, &FakeGrants));
        assert_eq!(output.path_without_acquiring_access(), path);
    }

    #[test]
    fn rejects_invalid_ipc_payloads() {
        // Access grant exceeding max size is rejected by StructTraits::Read().
        {
            let oversized = FilePathWithAccessGrant::create_with_raw_access_grant_for_testing(
                PathBuf::from("/tmp/oversized.txt"),
                vec![0x42; MAX_FILE_ACCESS_GRANT_SIZE + 1],
            );
            assert!(serialize_and_deserialize(&oversized).is_none());
        }
        // Non-empty access grant paired with empty or relative path is rejected.
        for bad_path in [PathBuf::new(), PathBuf::from("relative.txt")] {
            let invalid = FilePathWithAccessGrant::create_with_raw_access_grant_for_testing(
                bad_path,
                vec![0x01, 0x02, 0x03],
            );
            assert!(serialize_and_deserialize(&invalid).is_none());
        }
    }

    #[test]
    fn kill_switch_disables_create_and_acquire() {
        let temp_dir = TempDir::new("kill_switch");
        let file_path = temp_dir.path().join("sample.txt");
        assert!(fs::write(&file_path, "hello").is_ok());

        // Create a valid access grant while enabled.
        let with_access_grant =
            FilePathWithAccessGrant::create_with_access_grant(true, &FakeGrants, file_path.clone());
        assert!(with_access_grant.has_access_grant());

        // With kill switch disabled, neither creation nor acquisition runs.
        let created_disabled = FilePathWithAccessGrant::create_with_access_grant(
            false,
            &FakeGrants,
            file_path.clone(),
        );
        assert!(!created_disabled.has_access_grant());
        assert_eq!(created_disabled.path_without_acquiring_access(), file_path);
        assert!(!with_access_grant.acquire_access(false, &FakeGrants));
    }

    #[test]
    fn without_access_grant_and_batch_helpers() {
        let temp_dir = TempDir::new("batch");
        let existing = temp_dir.path().join("exists.txt");
        let missing = temp_dir.path().join("missing.txt");
        assert!(fs::write(&existing, "x").is_ok());
        let paths = vec![existing, missing];

        let without = wrap_file_paths_without_access_grants(&paths);
        assert_eq!(without.len(), 2);
        assert!(!without[0].has_access_grant());
        assert!(!without[1].has_access_grant());
        assert_eq!(
            acquire_access_and_extract_file_paths(true, &FakeGrants, &without),
            paths
        );

        let with = create_file_paths_with_access_grants(true, &FakeGrants, &paths);
        assert_eq!(with.len(), 2);
        assert!(with[0].has_access_grant());
        assert!(!with[1].has_access_grant());
        assert_eq!(
            acquire_access_and_extract_file_paths(true, &FakeGrants, &with),
            paths
        );
    }
}
