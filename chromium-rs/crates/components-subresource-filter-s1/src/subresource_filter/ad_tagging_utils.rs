// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/subresource_filter/content/browser/ad_tagging_utils.h`
//! and `.cc`.

use chromium_mojom::third_party::blink::public::mojom::ad_tagging::ad_evidence::FilterListResult;
use components_trusted_vault_s2::load_policy::LoadPolicy;

/// `InterpretLoadPolicyAsEvidence`: the FilterListResult for the most recent
/// filter list check. `None` means no URL has been checked against the filter
/// list for this frame.
pub fn interpret_load_policy_as_evidence(load_policy: Option<LoadPolicy>) -> FilterListResult {
    match load_policy {
        None => FilterListResult::kNotChecked,
        Some(LoadPolicy::ExplicitlyAllow) => FilterListResult::kMatchedAllowingRule,
        Some(LoadPolicy::Allow) => FilterListResult::kMatchedNoRules,
        Some(LoadPolicy::WouldDisallow) | Some(LoadPolicy::Disallow) => {
            FilterListResult::kMatchedBlockingRule
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_each_load_policy() {
        assert_eq!(
            FilterListResult::kNotChecked,
            interpret_load_policy_as_evidence(None)
        );
        assert_eq!(
            FilterListResult::kMatchedAllowingRule,
            interpret_load_policy_as_evidence(Some(LoadPolicy::ExplicitlyAllow))
        );
        assert_eq!(
            FilterListResult::kMatchedNoRules,
            interpret_load_policy_as_evidence(Some(LoadPolicy::Allow))
        );
        assert_eq!(
            FilterListResult::kMatchedBlockingRule,
            interpret_load_policy_as_evidence(Some(LoadPolicy::WouldDisallow))
        );
        assert_eq!(
            FilterListResult::kMatchedBlockingRule,
            interpret_load_policy_as_evidence(Some(LoadPolicy::Disallow))
        );
    }
}
