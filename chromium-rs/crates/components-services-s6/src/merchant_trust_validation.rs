// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/page_info/core/merchant_trust_validation.{h,cc}`.

use chromium_proto::components::commerce::core::proto::merchant_trust::MerchantTrustSignalsV2;

/// `MerchantTrustStatus`. The discriminants are the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum MerchantTrustStatus {
    Valid = 0,
    NoResult = 1,
    MissingRatingCount = 2,
    MissingRatingValue = 3,
    // 4 is kMissingReviewsSummary, which is deprecated and never returned.
    MissingReviewsPageUrl = 5,
    InvalidReviewsPageUrl = 6,
    ValidWithMissingReviewsSummary = 7,
}

impl MerchantTrustStatus {
    /// `kMaxValue`: the last entry of the enum.
    pub const MAX_VALUE: MerchantTrustStatus = MerchantTrustStatus::ValidWithMissingReviewsSummary;
}

/// `ValidateProto`: checks a merchant trust result and names the first
/// missing or invalid field. `None` stands for `std::nullopt`, with no result.
pub fn validate_proto(merchant_proto: Option<&MerchantTrustSignalsV2>) -> MerchantTrustStatus {
    let Some(proto) = merchant_proto else {
        return MerchantTrustStatus::NoResult;
    };
    if !proto.has_merchant_count_rating() {
        return MerchantTrustStatus::MissingRatingCount;
    }
    if !proto.has_merchant_star_rating() {
        return MerchantTrustStatus::MissingRatingValue;
    }
    if !proto.has_merchant_details_page_url() {
        return MerchantTrustStatus::MissingReviewsPageUrl;
    }
    if !url_parse_s1::gurl(proto.merchant_details_page_url()).is_valid() {
        return MerchantTrustStatus::InvalidReviewsPageUrl;
    }
    if !proto.has_shopper_voice_summary() {
        return MerchantTrustStatus::ValidWithMissingReviewsSummary;
    }
    MerchantTrustStatus::Valid
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_proto() -> MerchantTrustSignalsV2 {
        MerchantTrustSignalsV2 {
            merchant_star_rating: Some(4.5),
            merchant_count_rating: Some(100),
            merchant_details_page_url: Some("https://example.com".to_string()),
            shopper_voice_summary: Some("Great product".to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn no_result() {
        assert_eq!(validate_proto(None), MerchantTrustStatus::NoResult);
    }

    #[test]
    fn valid_proto() {
        let proto = sample_proto();
        assert_eq!(validate_proto(Some(&proto)), MerchantTrustStatus::Valid);
    }

    #[test]
    fn missing_star_rating() {
        let mut proto = sample_proto();
        proto.merchant_star_rating = None;
        assert_eq!(
            validate_proto(Some(&proto)),
            MerchantTrustStatus::MissingRatingValue
        );
    }

    #[test]
    fn missing_count_rating() {
        let mut proto = sample_proto();
        proto.merchant_count_rating = None;
        assert_eq!(
            validate_proto(Some(&proto)),
            MerchantTrustStatus::MissingRatingCount
        );
    }

    #[test]
    fn missing_reviews_summary() {
        let mut proto = sample_proto();
        proto.shopper_voice_summary = None;
        assert_eq!(
            validate_proto(Some(&proto)),
            MerchantTrustStatus::ValidWithMissingReviewsSummary
        );
    }

    #[test]
    fn missing_reviews_page_url() {
        let mut proto = sample_proto();
        proto.merchant_details_page_url = None;
        assert_eq!(
            validate_proto(Some(&proto)),
            MerchantTrustStatus::MissingReviewsPageUrl
        );
    }

    #[test]
    fn invalid_reviews_page_url() {
        let mut proto = sample_proto();
        proto.merchant_details_page_url = Some("not a url".to_string());
        assert_eq!(
            validate_proto(Some(&proto)),
            MerchantTrustStatus::InvalidReviewsPageUrl
        );
    }

    #[test]
    fn max_value_is_last_entry() {
        assert_eq!(MerchantTrustStatus::MAX_VALUE as i32, 7);
    }
}
