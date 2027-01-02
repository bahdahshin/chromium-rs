// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/ui_devtools/agent_util.h` and `.cc`.
//!
//! The C++ code looks up the source root with `base::PathService`, then waits
//! in a nested run loop while a thread-pool task reads the file. The port takes
//! the root as a parameter, and reads the file on the calling thread, where the
//! C++ caller is blocked until the read ends.

use std::fs;
use std::path::Path;

/// The Chromium Code Search home page.
pub const CHROMIUM_CODE_SEARCH_URL: &str = "https://cs.chromium.org/";
/// The Chromium Code Search source root.
pub const CHROMIUM_CODE_SEARCH_SRC_URL: &str = "https://cs.chromium.org/chromium/src/";

/// Reads the file at `src_dir`, as long as it is inside `root_dir`. Both paths
/// are made absolute first, and the file must be under the root.
fn read_source_file(root_dir: &Path, src_dir: &Path, source_code: &mut Vec<u8>) -> bool {
    let Ok(absolute_root_dir) = fs::canonicalize(root_dir) else {
        return false;
    };
    let Ok(absolute_src_dir) = fs::canonicalize(src_dir) else {
        return false;
    };
    // `starts_with` compares whole components, as `FilePath::IsParent` does.
    if !absolute_src_dir.starts_with(&absolute_root_dir) {
        return false;
    }
    match fs::read(&absolute_src_dir) {
        Ok(bytes) => {
            *source_code = bytes;
            true
        }
        Err(_) => false,
    }
}

/// Returns the source code of `path`, which is relative to `root_dir`, in
/// `source_code`. The path must not contain `..`, and `root_dir` must be set.
///
/// Returns false if the path is not allowed or the file cannot be read. The
/// C++ code logs an error in that case, which this port does not do.
///
/// The source is bytes, so it is stored as `Vec<u8>`.
pub fn get_source_code(root_dir: Option<&Path>, path: &str, source_code: &mut Vec<u8>) -> bool {
    if path.contains("..") {
        return false;
    }
    let Some(root_dir) = root_dir else {
        return false;
    };
    // The C++ `FilePath::AppendASCII` DCHECKs that the component is relative.
    debug_assert!(!Path::new(path).is_absolute());
    let src_dir = root_dir.join(path);
    read_source_file(root_dir, &src_dir, source_code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_search_urls() {
        assert_eq!(CHROMIUM_CODE_SEARCH_URL, "https://cs.chromium.org/");
        assert_eq!(
            CHROMIUM_CODE_SEARCH_SRC_URL,
            "https://cs.chromium.org/chromium/src/"
        );
    }

    #[test]
    fn rejects_parent_directory_and_missing_root() {
        let mut source_code = Vec::new();
        assert!(!get_source_code(
            Some(Path::new(".")),
            "a/../b",
            &mut source_code
        ));
        assert!(!get_source_code(None, "a.txt", &mut source_code));
        assert!(source_code.is_empty());
    }
}
