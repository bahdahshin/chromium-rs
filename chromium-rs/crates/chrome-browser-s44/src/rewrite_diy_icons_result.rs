// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/web_applications/scheduler/rewrite_diy_icons_result.h`
//! and `.cc`.

use std::fmt;

/// `web_app::RewriteIconResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RewriteIconResult {
    UnexpectedAppStateChange = 0,
    UpdateSucceeded = 1,
    ShortcutInfoFetchFailed = 2,
    UpdateShortcutFailed = 3,
}

impl RewriteIconResult {
    /// `kMaxValue`: the last entry.
    pub const MAX_VALUE: Self = Self::UpdateShortcutFailed;
}

/// `RewriteIconResultCallback`: runs once with the result.
pub type RewriteIconResultCallback = Box<dyn FnOnce(RewriteIconResult)>;

/// `operator<<`: the name of each entry, with its `k` prefix.
impl fmt::Display for RewriteIconResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::UnexpectedAppStateChange => "kUnexpectedAppStateChange",
            Self::UpdateSucceeded => "kUpdateSucceeded",
            Self::ShortcutInfoFetchFailed => "kShortcutInfoFetchFailed",
            Self::UpdateShortcutFailed => "kUpdateShortcutFailed",
        };
        f.write_str(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_and_names() {
        assert_eq!(RewriteIconResult::UnexpectedAppStateChange as i32, 0);
        assert_eq!(RewriteIconResult::UpdateSucceeded as i32, 1);
        assert_eq!(RewriteIconResult::ShortcutInfoFetchFailed as i32, 2);
        assert_eq!(RewriteIconResult::UpdateShortcutFailed as i32, 3);
        assert_eq!(
            RewriteIconResult::MAX_VALUE,
            RewriteIconResult::UpdateShortcutFailed
        );
        assert_eq!(
            RewriteIconResult::UnexpectedAppStateChange.to_string(),
            "kUnexpectedAppStateChange"
        );
        assert_eq!(
            RewriteIconResult::UpdateSucceeded.to_string(),
            "kUpdateSucceeded"
        );
        assert_eq!(
            RewriteIconResult::ShortcutInfoFetchFailed.to_string(),
            "kShortcutInfoFetchFailed"
        );
        assert_eq!(
            RewriteIconResult::UpdateShortcutFailed.to_string(),
            "kUpdateShortcutFailed"
        );
    }
}
