// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/subresource_filter/core/browser/subresource_filter_constants.h`
//! and `.cc`.
//!
//! The file names are `&str`, as the C++ `FilePath::CharType` is `char` on
//! Linux. The console messages keep their C++ text, including the `%s` of the
//! format, which the caller replaces.

/// `kIndexedRulesetBaseDirectoryName`.
pub const INDEXED_RULESET_BASE_DIRECTORY_NAME: &str = "Indexed Rules";
/// `kUnindexedRulesetBaseDirectoryName`.
pub const UNINDEXED_RULESET_BASE_DIRECTORY_NAME: &str = "Unindexed Rules";
/// `kRulesetDataFileName`.
pub const RULESET_DATA_FILE_NAME: &str = "Ruleset Data";
/// `kLicenseFileName`.
pub const LICENSE_FILE_NAME: &str = "LICENSE";
/// `kSentinelFileName`.
pub const SENTINEL_FILE_NAME: &str = "Indexing in Progress";
/// `kUnindexedRulesetLicenseFileName`.
pub const UNINDEXED_RULESET_LICENSE_FILE_NAME: &str = "LICENSE";
/// `kUnindexedRulesetDataFileName`.
pub const UNINDEXED_RULESET_DATA_FILE_NAME: &str = "Filtering Rules";

/// `kUmaFilterTag`.
pub const UMA_FILTER_TAG: &str = "SubresourceFilter";

/// `kActivationConsoleMessage`.
pub const ACTIVATION_CONSOLE_MESSAGE: &str =
    "Chrome is blocking ads on this site because this site tends to show ads \
that interrupt, distract, mislead, or prevent user control. You should \
fix the issues as soon as possible and submit your site for another \
review. Learn more at \
https://www.chromestatus.com/feature/5738264052891648";

/// `kActivationWarningConsoleMessage`.
pub const ACTIVATION_WARNING_CONSOLE_MESSAGE: &str =
    "Chrome might start blocking ads on this site in the future because this \
site tends to show ads that interrupt, distract, mislead, or prevent user \
control. You should fix the issues as soon as possible and submit your \
site for another review. Learn more more at \
https://www.chromestatus.com/feature/5738264052891648";

/// `kDisallowChildFrameConsoleMessageFormat`. The `%s` is the resource URL,
/// which the caller puts in.
pub const DISALLOW_CHILD_FRAME_CONSOLE_MESSAGE_FORMAT: &str =
    "Chrome blocked resource %s on this site because this site tends to show \
ads that interrupt, distract, mislead, or prevent user control. Learn \
more at https://www.chromestatus.com/feature/5738264052891648";

/// `kLearnMoreLink`.
pub const LEARN_MORE_LINK: &str = "https://support.google.com/chrome/?p=blocked_ads";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_match_the_cpp_literals() {
        assert_eq!(INDEXED_RULESET_BASE_DIRECTORY_NAME, "Indexed Rules");
        assert_eq!(UNINDEXED_RULESET_BASE_DIRECTORY_NAME, "Unindexed Rules");
        assert_eq!(RULESET_DATA_FILE_NAME, "Ruleset Data");
        assert_eq!(LICENSE_FILE_NAME, "LICENSE");
        assert_eq!(SENTINEL_FILE_NAME, "Indexing in Progress");
        assert_eq!(UNINDEXED_RULESET_LICENSE_FILE_NAME, "LICENSE");
        assert_eq!(UNINDEXED_RULESET_DATA_FILE_NAME, "Filtering Rules");
        assert_eq!(UMA_FILTER_TAG, "SubresourceFilter");
    }
}
