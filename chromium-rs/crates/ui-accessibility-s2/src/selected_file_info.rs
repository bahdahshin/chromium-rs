// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/shell_dialogs/selected_file_info.h` and `.cc`.
//!
//! File paths are `PathBuf`s, and the display name is an `OsString`, since a
//! POSIX file name is a byte string. The macOS `file_tags` field is not in the
//! Linux build and is not ported.

use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use url_s2::gurl::GURL;

/// `ui::SelectedFileInfo`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SelectedFileInfo {
    /// The selected file's user-friendly path as seen in the UI.
    pub file_path: PathBuf,
    /// The actual local path to the selected file. It can be a snapshot file
    /// with an unreadable name, and it can differ from `file_path` for Drive
    /// files.
    pub local_path: PathBuf,
    /// The base name to display. If it is empty, the base name of `file_path`
    /// is used for display.
    pub display_name: OsString,
    /// If set, this URL can be used to access the file, in preference to
    /// `local_path`.
    pub url: Option<GURL>,
    /// If set, this virtual path can be used to access the file, in preference
    /// to `local_path` and `url`.
    pub virtual_path: Option<PathBuf>,
}

impl SelectedFileInfo {
    /// `SelectedFileInfo::SelectedFileInfo(path)`: both paths are `path`.
    pub fn from_path(path: &Path) -> Self {
        Self::from_paths(path, path)
    }

    /// `SelectedFileInfo::SelectedFileInfo(in_file_path, in_local_path)`. The
    /// display name is the base name of `in_file_path`.
    pub fn from_paths(in_file_path: &Path, in_local_path: &Path) -> Self {
        Self {
            file_path: in_file_path.to_path_buf(),
            local_path: in_local_path.to_path_buf(),
            display_name: base_name(in_file_path),
            url: None,
            virtual_path: None,
        }
    }

    /// `SelectedFileInfo::path()`: `local_path` if it is not empty, else
    /// `file_path`.
    pub fn path(&self) -> PathBuf {
        if self.local_path.as_os_str().is_empty() {
            return self.file_path.clone();
        }
        self.local_path.clone()
    }
}

/// `FilePath::BaseName()` on POSIX: the text after the last separator, once
/// the trailing separators are stripped.
fn base_name(path: &Path) -> OsString {
    let stripped = strip_trailing_separators(path.as_os_str().as_bytes());
    let name = match stripped.iter().rposition(|&byte| byte == b'/') {
        Some(separator) if separator + 1 < stripped.len() => &stripped[separator + 1..],
        _ => &stripped[..],
    };
    OsString::from_vec(name.to_vec())
}

/// `FilePath::StripTrailingSeparatorsInternal()` on POSIX. A lone leading
/// separator pair is kept, as in the C++.
fn strip_trailing_separators(path: &[u8]) -> Vec<u8> {
    let start = 1usize;
    let mut path = path.to_vec();
    let mut last_stripped: Option<usize> = None;
    let mut pos = path.len();
    while pos > start && path.get(pos - 1) == Some(&b'/') {
        if pos != start + 1 || last_stripped == Some(start + 2) || path.first() != Some(&b'/') {
            path.truncate(pos - 1);
            last_stripped = Some(pos);
        }
        pos -= 1;
    }
    path
}

/// `ui::FilePathListToSelectedFileInfoList`.
pub fn file_path_list_to_selected_file_info_list(paths: &[PathBuf]) -> Vec<SelectedFileInfo> {
    paths
        .iter()
        .map(|path| SelectedFileInfo::from_path(path))
        .collect()
}

/// `ui::SelectedFileInfoListToFilePathList`.
pub fn selected_file_info_list_to_file_path_list(files: &[SelectedFileInfo]) -> Vec<PathBuf> {
    files.iter().map(SelectedFileInfo::path).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_name_is_the_base_name() {
        let info = SelectedFileInfo::from_paths(Path::new("/home/user/a.txt"), Path::new("/tmp/x"));
        assert_eq!(info.display_name, OsString::from("a.txt"));
        assert_eq!(info.path(), PathBuf::from("/tmp/x"));
        assert_eq!(
            SelectedFileInfo::from_path(Path::new("/d/b/")).display_name,
            OsString::from("b")
        );
        assert_eq!(base_name(Path::new("/")), OsString::from("/"));
    }

    #[test]
    fn path_falls_back_to_file_path() {
        let mut info = SelectedFileInfo::from_path(Path::new("/a/b"));
        info.local_path = PathBuf::new();
        assert_eq!(info.path(), PathBuf::from("/a/b"));
    }

    #[test]
    fn list_conversions() {
        let paths = vec![PathBuf::from("/x/1"), PathBuf::from("/y/2")];
        let infos = file_path_list_to_selected_file_info_list(&paths);
        assert_eq!(infos.len(), 2);
        assert_eq!(selected_file_info_list_to_file_path_list(&infos), paths);
    }
}
