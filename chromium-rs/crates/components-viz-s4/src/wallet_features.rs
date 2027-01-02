// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/wallet/core/common/wallet_features.h` and `.cc`.

use chromium_base::feature::{Feature, FeatureParam};

/// `wallet::features::kWalletApiPrivatePassesEnabled`.
pub static K_WALLET_API_PRIVATE_PASSES_ENABLED: Feature = Feature {
    name: "WalletApiPrivatePassesEnabled",
    enabled_by_default: true,
};

/// `wallet::features::kWalletSaveUrl`.
pub static K_WALLET_SAVE_URL: FeatureParam<&'static str> = FeatureParam {
    feature: &K_WALLET_API_PRIVATE_PASSES_ENABLED,
    name: "wallet_pass_save_url",
    default: "https://wallet1ppasses.pa.googleapis.com",
};

/// `wallet::features::kWalletApiPrivatePassesConsent`.
pub static K_WALLET_API_PRIVATE_PASSES_CONSENT: Feature = Feature {
    name: "WalletApiPrivatePassesConsent",
    enabled_by_default: true,
};

/// `wallet::features::kWalletablePassDetection`.
pub static K_WALLETABLE_PASS_DETECTION: Feature = Feature {
    name: "WalletablePassDetection",
    enabled_by_default: false,
};

/// `wallet::features::kWalletablePassDetectionCountryAllowlist`.
pub static K_WALLETABLE_PASS_DETECTION_COUNTRY_ALLOWLIST: FeatureParam<&'static str> =
    FeatureParam {
        feature: &K_WALLETABLE_PASS_DETECTION,
        name: "walletable_supported_country_allowlist",
        default: "",
    };

/// `wallet::features::kWalletablePassSave`.
pub static K_WALLETABLE_PASS_SAVE: Feature = Feature {
    name: "WalletablePassSave",
    enabled_by_default: true,
};

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn default_states_and_save_url_param() {
        let features = FeatureList::default();
        assert!(features.is_enabled(&K_WALLET_API_PRIVATE_PASSES_ENABLED));
        assert!(features.is_enabled(&K_WALLET_API_PRIVATE_PASSES_CONSENT));
        assert!(!features.is_enabled(&K_WALLETABLE_PASS_DETECTION));
        assert!(features.is_enabled(&K_WALLETABLE_PASS_SAVE));
        assert_eq!(
            K_WALLET_SAVE_URL.get_string(&features),
            "https://wallet1ppasses.pa.googleapis.com"
        );
        assert_eq!(
            K_WALLETABLE_PASS_DETECTION_COUNTRY_ALLOWLIST.get_string(&features),
            ""
        );
    }

    #[test]
    fn param_is_read_only_while_feature_is_on() {
        let mut features = FeatureList::default();
        features.set_param(
            &K_WALLET_API_PRIVATE_PASSES_ENABLED,
            "wallet_pass_save_url",
            "https://example.test",
        );
        assert_eq!(
            K_WALLET_SAVE_URL.get_string(&features),
            "https://example.test"
        );
        features.set_enabled(&K_WALLET_API_PRIVATE_PASSES_ENABLED, false);
        assert_eq!(
            K_WALLET_SAVE_URL.get_string(&features),
            "https://wallet1ppasses.pa.googleapis.com"
        );
    }
}
