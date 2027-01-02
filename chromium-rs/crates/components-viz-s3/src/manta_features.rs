// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/manta/features.{h,cc}`.

use chromium_base::feature::{Feature, FeatureList};

/// Enables the Anchovy prod server.
pub const ANCHOVY_USE_PROD_SERVER: Feature = Feature {
    name: "AnchovyUseProdServer",
    enabled_by_default: true,
};

/// Enables the Orca prod server.
pub const ORCA_USE_PROD_SERVER: Feature = Feature {
    name: "OrcaUseProdServer",
    enabled_by_default: true,
};

/// Enables the Scanner prod server.
pub const SCANNER_USE_PROD_SERVER: Feature = Feature {
    name: "ScannerUseProdServer",
    enabled_by_default: true,
};

/// Enables the SeaPen prod server.
pub const SEA_PEN_USE_PROD_SERVER: Feature = Feature {
    name: "SeaPenUseProdServer",
    enabled_by_default: true,
};

/// Enables the Mahi prod server.
pub const MAHI_USE_PROD_SERVER: Feature = Feature {
    name: "MahiUseProdServer",
    enabled_by_default: true,
};

/// Enables the Walrus prod server.
pub const WALRUS_USE_PROD_SERVER: Feature = Feature {
    name: "WalrusUseProdServer",
    enabled_by_default: true,
};

/// `IsAnchovyUseProdServerEnabled`, with the feature list passed in.
pub fn is_anchovy_use_prod_server_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&ANCHOVY_USE_PROD_SERVER)
}

/// `IsOrcaUseProdServerEnabled`.
pub fn is_orca_use_prod_server_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&ORCA_USE_PROD_SERVER)
}

/// `IsScannerUseProdServerEnabled`.
pub fn is_scanner_use_prod_server_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&SCANNER_USE_PROD_SERVER)
}

/// `IsSeaPenUseProdServerEnabled`.
pub fn is_sea_pen_use_prod_server_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&SEA_PEN_USE_PROD_SERVER)
}

/// `IsMahiUseProdServerEnabled`.
pub fn is_mahi_use_prod_server_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&MAHI_USE_PROD_SERVER)
}

/// `IsWalrusUseProdServerEnabled`.
pub fn is_walrus_use_prod_server_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&WALRUS_USE_PROD_SERVER)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prod_server_features_are_enabled_by_default() {
        let features = FeatureList::default();
        assert!(is_anchovy_use_prod_server_enabled(&features));
        assert!(is_orca_use_prod_server_enabled(&features));
        assert!(is_scanner_use_prod_server_enabled(&features));
        assert!(is_sea_pen_use_prod_server_enabled(&features));
        assert!(is_mahi_use_prod_server_enabled(&features));
        assert!(is_walrus_use_prod_server_enabled(&features));
    }

    #[test]
    fn a_disabled_feature_is_reported() {
        let mut features = FeatureList::default();
        features.set_enabled(&WALRUS_USE_PROD_SERVER, false);
        assert!(!is_walrus_use_prod_server_enabled(&features));
        assert!(is_orca_use_prod_server_enabled(&features));
    }
}
