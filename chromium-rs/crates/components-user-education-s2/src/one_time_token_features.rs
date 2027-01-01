// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/one_time_tokens/core/common/one_time_token_features.h`
//! and `.cc`. The default state is the Linux and ChromeOS one: the feature is
//! enabled by default on every platform except Android and iOS.

use chromium_base::feature::{Feature, FeatureParam};
use chromium_base::time::TimeDelta;

/// `one_time_tokens::features::kGmailOtpRetrievalService`.
pub static K_GMAIL_OTP_RETRIEVAL_SERVICE: Feature = Feature {
    name: "GmailOtpRetrievalService",
    enabled_by_default: true,
};

/// `one_time_tokens::features::kGmailOtpSubscriptionPeriodParam`.
pub static K_GMAIL_OTP_SUBSCRIPTION_PERIOD_PARAM: FeatureParam<TimeDelta> = FeatureParam {
    feature: &K_GMAIL_OTP_RETRIEVAL_SERVICE,
    name: "subscription_period",
    default: TimeDelta::from_minutes(1),
};

/// `one_time_tokens::features::kUserDataProcessingConsentFetchTimeoutParam`.
pub static K_USER_DATA_PROCESSING_CONSENT_FETCH_TIMEOUT_PARAM: FeatureParam<TimeDelta> =
    FeatureParam {
        feature: &K_GMAIL_OTP_RETRIEVAL_SERVICE,
        name: "user_data_processing_consent_fetch_timeout",
        default: TimeDelta::from_millis(3000),
    };

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn defaults_match_cpp() {
        let features = FeatureList::default();
        assert!(features.is_enabled(&K_GMAIL_OTP_RETRIEVAL_SERVICE));
        assert_eq!(
            K_GMAIL_OTP_SUBSCRIPTION_PERIOD_PARAM.get(&features),
            TimeDelta::from_minutes(1)
        );
        assert_eq!(
            K_USER_DATA_PROCESSING_CONSENT_FETCH_TIMEOUT_PARAM.get(&features),
            TimeDelta::from_millis(3000)
        );
    }

    #[test]
    fn empty_param_gives_default() {
        let mut features = FeatureList::default();
        features.set_param(
            &K_GMAIL_OTP_RETRIEVAL_SERVICE,
            "user_data_processing_consent_fetch_timeout",
            "",
        );
        // An empty value gives the default.
        assert_eq!(
            K_USER_DATA_PROCESSING_CONSENT_FETCH_TIMEOUT_PARAM.get(&features),
            TimeDelta::from_millis(3000)
        );
    }

    #[test]
    fn param_is_default_when_feature_is_off() {
        let mut features = FeatureList::default();
        features.set_enabled(&K_GMAIL_OTP_RETRIEVAL_SERVICE, false);
        features.set_param(
            &K_GMAIL_OTP_RETRIEVAL_SERVICE,
            "subscription_period",
            "0:0:0:30",
        );
        assert!(!features.is_enabled(&K_GMAIL_OTP_RETRIEVAL_SERVICE));
        assert_eq!(
            K_GMAIL_OTP_SUBSCRIPTION_PERIOD_PARAM.get(&features),
            TimeDelta::from_minutes(1)
        );
    }
}
