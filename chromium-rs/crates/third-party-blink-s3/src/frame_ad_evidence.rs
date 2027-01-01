// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/frame/frame_ad_evidence.h`, with
//! `third_party/blink/common/frame/frame_ad_evidence.cc`.

use chromium_mojom::third_party::blink::public::mojom::ad_tagging::ad_evidence::{
    FilterListResult, FrameCreationStackEvidence,
};

/// `blink::MoreRestrictiveFilterListEvidence`: the larger of the two results.
pub fn more_restrictive_filter_list_evidence(
    a: FilterListResult,
    b: FilterListResult,
) -> FilterListResult {
    a.max(b)
}

/// `blink::FrameAdEvidence`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameAdEvidence {
    is_complete: bool,
    parent_is_ad: bool,
    latest_filter_list_result: FilterListResult,
    most_restrictive_filter_list_result: FilterListResult,
    created_by_ad_script: FrameCreationStackEvidence,
}

impl Default for FrameAdEvidence {
    fn default() -> Self {
        Self::new(false)
    }
}

impl FrameAdEvidence {
    /// `FrameAdEvidence::FrameAdEvidence(bool parent_is_ad)`.
    pub fn new(parent_is_ad: bool) -> Self {
        Self {
            is_complete: false,
            parent_is_ad,
            latest_filter_list_result: FilterListResult::kNotChecked,
            most_restrictive_filter_list_result: FilterListResult::kNotChecked,
            created_by_ad_script: FrameCreationStackEvidence::kNotCreatedByAdScript,
        }
    }

    /// `FrameAdEvidence::IndicatesAdFrame`. Should only be called once
    /// `is_complete()`.
    pub fn indicates_ad_frame(&self) -> bool {
        debug_assert!(self.is_complete);
        // A frame is an ad if its parent is one, it was created by ad script,
        // or it has ever navigated to a URL matching a blocking rule.
        self.parent_is_ad
            || self.created_by_ad_script == FrameCreationStackEvidence::kCreatedByAdScript
            || self.most_restrictive_filter_list_result == FilterListResult::kMatchedBlockingRule
    }

    /// `is_complete()`.
    pub fn is_complete(&self) -> bool {
        self.is_complete
    }

    /// `set_is_complete()`. Once set, it is never cleared.
    pub fn set_is_complete(&mut self) {
        self.is_complete = true;
    }

    /// `parent_is_ad()`.
    pub fn parent_is_ad(&self) -> bool {
        self.parent_is_ad
    }

    /// `latest_filter_list_result()`.
    pub fn latest_filter_list_result(&self) -> FilterListResult {
        self.latest_filter_list_result
    }

    /// `most_restrictive_filter_list_result()`.
    pub fn most_restrictive_filter_list_result(&self) -> FilterListResult {
        self.most_restrictive_filter_list_result
    }

    /// `UpdateFilterListResult`: sets the latest result, and the most
    /// restrictive result if the new one is more restrictive.
    pub fn update_filter_list_result(&mut self, value: FilterListResult) {
        self.latest_filter_list_result = value;
        self.most_restrictive_filter_list_result =
            more_restrictive_filter_list_evidence(self.most_restrictive_filter_list_result, value);
    }

    /// `created_by_ad_script()`.
    pub fn created_by_ad_script(&self) -> FrameCreationStackEvidence {
        self.created_by_ad_script
    }

    /// `set_created_by_ad_script`. Should not be called once `is_complete()`.
    /// The value must not be smaller than the current one.
    pub fn set_created_by_ad_script(&mut self, value: FrameCreationStackEvidence) {
        debug_assert!(!self.is_complete);
        debug_assert!(self.created_by_ad_script <= value);
        self.created_by_ad_script = value;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults() {
        let e = FrameAdEvidence::new(false);
        assert!(!e.is_complete());
        assert!(!e.parent_is_ad());
        assert_eq!(e.latest_filter_list_result(), FilterListResult::kNotChecked);
        assert_eq!(
            e.created_by_ad_script(),
            FrameCreationStackEvidence::kNotCreatedByAdScript
        );
    }

    #[test]
    fn parent_ad_makes_frame_ad() {
        let mut e = FrameAdEvidence::new(true);
        e.set_is_complete();
        assert!(e.indicates_ad_frame());
    }

    #[test]
    fn plain_frame_is_not_ad() {
        let mut e = FrameAdEvidence::new(false);
        e.set_is_complete();
        assert!(!e.indicates_ad_frame());
    }

    #[test]
    fn created_by_ad_script_makes_frame_ad() {
        let mut e = FrameAdEvidence::new(false);
        e.set_created_by_ad_script(FrameCreationStackEvidence::kCreatedByAdScript);
        e.set_is_complete();
        assert!(e.indicates_ad_frame());
    }

    #[test]
    fn most_restrictive_result_is_kept() {
        let mut e = FrameAdEvidence::new(false);
        e.update_filter_list_result(FilterListResult::kMatchedBlockingRule);
        e.update_filter_list_result(FilterListResult::kMatchedAllowingRule);
        assert_eq!(
            e.latest_filter_list_result(),
            FilterListResult::kMatchedAllowingRule
        );
        assert_eq!(
            e.most_restrictive_filter_list_result(),
            FilterListResult::kMatchedBlockingRule
        );
        e.set_is_complete();
        assert!(e.indicates_ad_frame());
    }

    #[test]
    fn allowing_result_alone_is_not_ad() {
        let mut e = FrameAdEvidence::new(false);
        e.update_filter_list_result(FilterListResult::kMatchedAllowingRule);
        e.update_filter_list_result(FilterListResult::kMatchedNoRules);
        assert_eq!(
            e.most_restrictive_filter_list_result(),
            FilterListResult::kMatchedNoRules
        );
        e.set_is_complete();
        assert!(!e.indicates_ad_frame());
    }
}
