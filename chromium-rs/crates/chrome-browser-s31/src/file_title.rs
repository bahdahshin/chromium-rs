// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/app_list/search/files/file_title.{h,cc}`.
//!
//! The file name is taken with the rules of `base::FilePath::BaseName` on
//! Linux. A file name that is not UTF-8 is converted with
//! `String::from_utf8_lossy`, which replaces each bad sequence with U+FFFD.
//! The C++ `base::UTF8ToUTF16` replaces bad data the same way, but the number
//! of replacement characters for some bad sequences may differ.

use std::path::Path;

/// The extensions of the hosted Google files, with the dot, in C++ order.
const HOSTED_EXTENSIONS: [&str; 9] = [
    ".GDOC", ".GSHEET", ".GSLIDES", ".GDRAW", ".GTABLE", ".GLINK", ".GFORM", ".GMAPS", ".GSITE",
];

/// `base::FilePath::BaseName().value()` on POSIX, as bytes.
fn base_name(path: &[u8]) -> &[u8] {
    // Strip trailing separators, but keep a lone separator.
    let mut end = path.len();
    while end > 1 && path.get(end - 1) == Some(&b'/') {
        end -= 1;
    }
    let path = path.get(..end).unwrap_or_default();
    // Keep everything after the final separator, unless it is the last byte.
    match path.iter().rposition(|&b| b == b'/') {
        Some(last) if last + 1 < path.len() => path.get(last + 1..).unwrap_or_default(),
        _ => path,
    }
}

/// `StripHostedFileExtensions`: removes the first hosted-file extension that
/// matches, ignoring ASCII case.
fn strip_hosted_file_extensions(filename: &str) -> &str {
    for extension in HOSTED_EXTENSIONS {
        let bytes = filename.as_bytes();
        let ext = extension.as_bytes();
        if bytes.len() >= ext.len() {
            let start = bytes.len() - ext.len();
            let tail = bytes.get(start..).unwrap_or_default();
            if tail.eq_ignore_ascii_case(ext) {
                return filename.get(..start).unwrap_or(filename);
            }
        }
    }
    filename
}

/// `GetFileTitle`: the base name of `file_path` without a hosted-file
/// extension.
pub fn get_file_title(file_path: &Path) -> String {
    let name = base_name(file_path.as_os_str().as_encoded_bytes());
    let name = String::from_utf8_lossy(name);
    strip_hosted_file_extensions(&name).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn strips_hosted_extensions_ignoring_case() {
        assert_eq!(get_file_title(&PathBuf::from("/a/Notes.gdoc")), "Notes");
        assert_eq!(get_file_title(&PathBuf::from("/a/Budget.GSHEET")), "Budget");
        assert_eq!(get_file_title(&PathBuf::from("Deck.gSlides")), "Deck");
    }

    #[test]
    fn keeps_other_extensions_and_names() {
        assert_eq!(get_file_title(&PathBuf::from("/a/photo.jpg")), "photo.jpg");
        assert_eq!(get_file_title(&PathBuf::from("/a/gdoc")), "gdoc");
        assert_eq!(get_file_title(&PathBuf::from("/a/.GDOC")), "");
    }

    #[test]
    fn base_name_follows_the_posix_rules() {
        assert_eq!(base_name(b"/a/b/"), b"b");
        assert_eq!(base_name(b"/"), b"/");
        assert_eq!(base_name(b"a//b"), b"b");
        assert_eq!(base_name(b"name"), b"name");
    }
}
