// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/subresource_filter/core/common/constants.h` and `.cc`.

use crate::ruleset_config::RulesetConfig;

/// `kSafeBrowsingRulesetConfig`.
pub const SAFE_BROWSING_RULESET_CONFIG: RulesetConfig = RulesetConfig {
    filter_tag: "subresource_filter",
    top_level_directory: "Subresource Filter",
    uma_tag: "SubresourceFilter",
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_browsing_ruleset_config_has_the_cpp_names() {
        assert_eq!(
            SAFE_BROWSING_RULESET_CONFIG.filter_tag,
            "subresource_filter"
        );
        assert_eq!(
            SAFE_BROWSING_RULESET_CONFIG.top_level_directory,
            "Subresource Filter"
        );
        assert_eq!(SAFE_BROWSING_RULESET_CONFIG.uma_tag, "SubresourceFilter");
    }
}
