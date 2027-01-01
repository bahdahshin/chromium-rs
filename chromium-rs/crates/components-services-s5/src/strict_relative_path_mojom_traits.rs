// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/storage/public/cpp/filesystem/strict_relative_path_mojom_traits.{h,cc}`:
//! `StructTraits<storage::mojom::StrictRelativePathDataView, base::FilePath>`.
//!
//! The path is kept as text: the generated mojom `FilePath` holds a `String`.
//! The checks are the POSIX ones of `base::FilePath`, since only Linux and
//! ChromeOS are ported.

use chromium_mojom::components::services::storage::public::mojom::filesystem::directory::StrictRelativePath;

/// `StructTraits::path`: the path itself.
pub fn path(path: &str) -> &str {
    path
}

/// `base::FilePath::IsAbsolute` on POSIX: the path starts with a separator.
fn is_absolute(path: &str) -> bool {
    path.starts_with('/')
}

/// `base::FilePath::ReferencesParent`: some component of the path is `..`.
fn references_parent(path: &str) -> bool {
    path.split('/').any(|component| component == "..")
}

/// `StructTraits::Read`. Returns the path only if it is relative and does not
/// go to a parent directory. Otherwise the read fails.
pub fn read(data: StrictRelativePath) -> Option<String> {
    let path = data.path.path;
    if is_absolute(&path) || references_parent(&path) {
        // DLOG(ERROR): "Rejecting non-relative or non-descending path".
        return None;
    }
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::mojo::public::mojom::base::file_path::FilePath;

    fn data(path: &str) -> StrictRelativePath {
        StrictRelativePath {
            path: FilePath {
                path: path.to_owned(),
            },
        }
    }

    #[test]
    fn relative_paths_are_read() {
        assert_eq!(read(data("a/b.txt")).as_deref(), Some("a/b.txt"));
        assert_eq!(read(data("..a/b")).as_deref(), Some("..a/b"));
        assert_eq!(read(data("a/..b")).as_deref(), Some("a/..b"));
        assert_eq!(read(data("")).as_deref(), Some(""));
    }

    #[test]
    fn absolute_paths_are_rejected() {
        assert_eq!(read(data("/etc/passwd")), None);
        assert_eq!(read(data("/")), None);
    }

    #[test]
    fn parent_references_are_rejected() {
        assert_eq!(read(data("..")), None);
        assert_eq!(read(data("../x")), None);
        assert_eq!(read(data("a/../b")), None);
        assert_eq!(read(data("a/..")), None);
    }

    #[test]
    fn path_is_the_same_path() {
        assert_eq!(path("dir/file"), "dir/file");
    }
}
