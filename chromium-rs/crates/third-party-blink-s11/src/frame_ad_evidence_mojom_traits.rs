// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/frame/frame_ad_evidence_mojom_traits.h`
//! and `third_party/blink/common/frame/frame_ad_evidence_mojom_traits.cc`:
//! how a `blink::FrameAdEvidence` is sent and read as
//! `blink::mojom::FrameAdEvidence`.
//!
//! The data view of C++ is the generated struct of `chromium-mojom`, which the
//! `Read` takes by value. The getters of the header are the functions below.
//! The generated enum readers reject values out of range when the message is
//! decoded, so the values here are always in range.

use chromium_mojom::third_party::blink::public::mojom::ad_tagging::ad_evidence::{
    FilterListResult, FrameAdEvidence as FrameAdEvidenceMojom, FrameCreationStackEvidence,
};
use third_party_blink_s3::frame_ad_evidence::{
    more_restrictive_filter_list_evidence, FrameAdEvidence,
};

/// `StructTraits::is_complete`.
pub fn is_complete(evidence: &FrameAdEvidence) -> bool {
    evidence.is_complete()
}

/// `StructTraits::parent_is_ad`.
pub fn parent_is_ad(evidence: &FrameAdEvidence) -> bool {
    evidence.parent_is_ad()
}

/// `StructTraits::latest_filter_list_result`.
pub fn latest_filter_list_result(evidence: &FrameAdEvidence) -> FilterListResult {
    evidence.latest_filter_list_result()
}

/// `StructTraits::most_restrictive_filter_list_result`.
pub fn most_restrictive_filter_list_result(evidence: &FrameAdEvidence) -> FilterListResult {
    evidence.most_restrictive_filter_list_result()
}

/// `StructTraits::created_by_ad_script`.
pub fn created_by_ad_script(evidence: &FrameAdEvidence) -> FrameCreationStackEvidence {
    evidence.created_by_ad_script()
}

/// `StructTraits<FrameAdEvidenceDataView, FrameAdEvidence>::Read`.
///
/// The most restrictive result is applied first. The latest result is then
/// applied only if it is not more restrictive than the most restrictive one,
/// and the latest result is applied after that, so that it does not change the
/// most restrictive one. `out` is changed in place, and keeps the fields that
/// were set when the result is false.
pub fn read_frame_ad_evidence(data: FrameAdEvidenceMojom, out: &mut FrameAdEvidence) -> bool {
    *out = FrameAdEvidence::new(data.parent_is_ad);

    // First, the most restrictive filter list result. Updating the filter list
    // result here sets both the most restrictive and the latest results.
    let most_restrictive = data.most_restrictive_filter_list_result;
    out.update_filter_list_result(most_restrictive);

    // Then the latest result. It should never be more restrictive than the most
    // restrictive result that was read before.
    let latest = data.latest_filter_list_result;
    if most_restrictive != more_restrictive_filter_list_evidence(latest, most_restrictive) {
        return false;
    }

    // Now update the latest result, without affecting the most restrictive one.
    out.update_filter_list_result(latest);

    out.set_created_by_ad_script(data.created_by_ad_script);

    if data.is_complete {
        out.set_is_complete();
    }

    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mojom(
        parent_is_ad: bool,
        most_restrictive: FilterListResult,
        latest: FilterListResult,
        created_by_ad_script: FrameCreationStackEvidence,
        is_complete: bool,
    ) -> FrameAdEvidenceMojom {
        FrameAdEvidenceMojom {
            is_complete,
            parent_is_ad,
            latest_filter_list_result: latest,
            most_restrictive_filter_list_result: most_restrictive,
            created_by_ad_script,
        }
    }

    #[test]
    fn read_sets_every_field() {
        let data = mojom(
            true,
            FilterListResult::kMatchedBlockingRule,
            FilterListResult::kMatchedBlockingRule,
            FrameCreationStackEvidence::kCreatedByAdScript,
            true,
        );
        let mut out = FrameAdEvidence::new(false);
        assert!(read_frame_ad_evidence(data, &mut out));
        assert!(is_complete(&out));
        assert!(parent_is_ad(&out));
        assert_eq!(
            latest_filter_list_result(&out),
            FilterListResult::kMatchedBlockingRule
        );
        assert_eq!(
            most_restrictive_filter_list_result(&out),
            FilterListResult::kMatchedBlockingRule
        );
        assert_eq!(
            created_by_ad_script(&out),
            FrameCreationStackEvidence::kCreatedByAdScript
        );
    }

    #[test]
    fn less_restrictive_latest_keeps_most_restrictive() {
        let data = mojom(
            false,
            FilterListResult::kMatchedBlockingRule,
            FilterListResult::kMatchedNoRules,
            FrameCreationStackEvidence::kNotCreatedByAdScript,
            false,
        );
        // `kMatchedNoRules` is less restrictive than `kMatchedBlockingRule`, so
        // the latest result is read as it is, and the most restrictive one stays.
        let mut out = FrameAdEvidence::new(false);
        assert!(read_frame_ad_evidence(data, &mut out));
        assert_eq!(
            latest_filter_list_result(&out),
            FilterListResult::kMatchedNoRules
        );
        assert_eq!(
            most_restrictive_filter_list_result(&out),
            FilterListResult::kMatchedBlockingRule
        );
    }

    #[test]
    fn latest_more_restrictive_than_most_restrictive_fails() {
        // The latest result must not be more restrictive than the most
        // restrictive one: `kMatchedBlockingRule` after `kMatchedAllowingRule`.
        let data = mojom(
            false,
            FilterListResult::kMatchedAllowingRule,
            FilterListResult::kMatchedBlockingRule,
            FrameCreationStackEvidence::kNotCreatedByAdScript,
            false,
        );
        let mut out = FrameAdEvidence::new(false);
        assert!(!read_frame_ad_evidence(data, &mut out));
    }

    #[test]
    fn not_complete_and_not_checked_read_as_defaults() {
        let data = mojom(
            false,
            FilterListResult::kNotChecked,
            FilterListResult::kNotChecked,
            FrameCreationStackEvidence::kNotCreatedByAdScript,
            false,
        );
        let mut out = FrameAdEvidence::new(true);
        assert!(read_frame_ad_evidence(data, &mut out));
        assert!(!is_complete(&out));
        assert!(!parent_is_ad(&out));
        assert_eq!(
            latest_filter_list_result(&out),
            FilterListResult::kNotChecked
        );
    }
}
