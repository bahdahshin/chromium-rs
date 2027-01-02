// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/app_service/public/cpp/file_handler_info.h` and
//! `.cc`.

use std::collections::BTreeSet;

/// `apps::file_handler_verbs`: the verbs that describe what a file handler is
/// for.
pub mod file_handler_verbs {
    pub const K_OPEN_WITH: &str = "open_with";
    pub const K_ADD_TO: &str = "add_to";
    pub const K_PACK_WITH: &str = "pack_with";
    pub const K_SHARE_WITH: &str = "share_with";
}

/// `apps::FileHandlerInfo`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileHandlerInfo {
    /// The id of this handler.
    pub id: String,
    /// File extensions associated with this handler.
    pub extensions: BTreeSet<String>,
    /// MIME types associated with this handler.
    pub types: BTreeSet<String>,
    /// True if the handler can manage directories.
    pub include_directories: bool,
    /// A verb describing the intent of the handler. The default is "open_with".
    pub verb: String,
}

impl Default for FileHandlerInfo {
    /// `FileHandlerInfo()`: no id, no extensions and no types, the directories
    /// are not included, and the verb is `kOpenWith`.
    fn default() -> Self {
        Self {
            id: String::new(),
            extensions: BTreeSet::new(),
            types: BTreeSet::new(),
            include_directories: false,
            verb: file_handler_verbs::K_OPEN_WITH.to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_cpp() {
        let info = FileHandlerInfo::default();
        assert!(info.id.is_empty());
        assert!(info.extensions.is_empty());
        assert!(info.types.is_empty());
        assert!(!info.include_directories);
        assert_eq!(info.verb, "open_with");
        assert_eq!(file_handler_verbs::K_ADD_TO, "add_to");
        assert_eq!(file_handler_verbs::K_PACK_WITH, "pack_with");
        assert_eq!(file_handler_verbs::K_SHARE_WITH, "share_with");
    }
}
