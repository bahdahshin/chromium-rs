// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/smbfs/file_path_mojom_traits.{h,cc}`.
//!
//! The `StructTraits` of `smbfs::mojom::FilePath` and `base::FilePath`. The
//! mojom struct is a string, and the Rust `base::FilePath` is
//! [`storage_browser_s1::file_path::FilePath`], which keeps the bytes as they
//! are.

use chromium_mojom::chromeos::ash::components::smbfs::mojom::file_path::FilePath as MojomFilePath;
use storage_browser_s1::file_path::FilePath;

/// `StructTraits::path`: the bytes of the path, as the mojom string.
pub fn path(file_path: &FilePath) -> &[u8] {
    file_path.value()
}

/// `StructTraits::Read`: the path of a mojom message. Returns `None` when the
/// path does not survive the round trip through `base::FilePath`, which the
/// C++ code rejects.
pub fn read(data: &MojomFilePath) -> Option<FilePath> {
    let path = data.path.as_bytes();
    let file_path = FilePath::from_bytes(path.to_vec());
    if path != file_path.value() {
        return None;
    }
    Some(file_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A path is read as it is, and read back as the same bytes.
    #[test]
    fn read_keeps_the_path() {
        let mojom = MojomFilePath {
            path: "/media/smb/share/file.txt".to_string(),
        };
        let file_path = read(&mojom).expect("a path reads");
        assert_eq!(path(&file_path), b"/media/smb/share/file.txt");
    }

    /// An empty path reads as an empty path.
    #[test]
    fn read_empty_path() {
        let mojom = MojomFilePath {
            path: String::new(),
        };
        let file_path = read(&mojom).expect("an empty path reads");
        assert!(file_path.is_empty());
    }
}
