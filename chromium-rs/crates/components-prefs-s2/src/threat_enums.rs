// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The threat enums that `unsafe_resource.h` uses, from
//! `components/safe_browsing/core/common/threat_enums.h` and from
//! `SBThreatType` in `components/safe_browsing/core/browser/db/sb_protocol_manager_util.h`.
//! Neither header is in a crate yet. They are ported here, and are not counted
//! in `PORTED.tsv`.
//!
//! The C++ `SB_THREAT_TYPE_*` names are kept in Rust style: `SB_THREAT_TYPE_SAFE`
//! is [`SbThreatType::Safe`].

/// `safe_browsing::ThreatSource`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ThreatSource {
    #[default]
    Unknown,
    LocalPver4,
    ClientSideDetection,
    UrlRealTimeCheck,
    NativePver5RealTime,
    AndroidSafebrowsingRealTime,
    AndroidSafebrowsing,
    GlicCounterAbuse,
    LocalPver5LocalBlocklist,
}

/// `safe_browsing::ThreatSubtype`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ThreatSubtype {
    #[default]
    Unknown,
    ScamExperimentVerdict1,
    ScamExperimentVerdict2,
    ScamExperimentVerdict3,
    ScamExperimentVerdict4,
    ScamExperimentCatchAllEnforcement,
    ScamExperimentVerdictBilling,
}

/// `SBThreatType`. Some values are deprecated, and the numbers are not
/// reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SbThreatType {
    /// Used for lists that can be checked synchronously, and for allowlists.
    Unused = 0,
    Safe = 1,
    UrlPhishing = 2,
    UrlMalware = 3,
    UrlUnwanted = 4,
    UrlBinaryMalware = 5,
    UrlClientSidePhishing = 6,
    Extension = 7,
    DeprecatedUrlClientSideMalware = 8,
    ApiAbuse = 10,
    SubresourceFilter = 11,
    CsdAllowlist = 12,
    DeprecatedUrlPasswordProtectionPhishing = 13,
    SavedPasswordReuse = 14,
    SignedInSyncPasswordReuse = 15,
    SignedInNonSyncPasswordReuse = 16,
    DeprecatedBlockedAdRedirect = 17,
    AdSample = 18,
    DeprecatedBlockedAdPopup = 19,
    SuspiciousSite = 20,
    EnterprisePasswordReuse = 21,
    Billing = 22,
    ApkDownload = 23,
    HighConfidenceAllowlist = 24,
    ManagedPolicyWarn = 26,
    ManagedPolicyBlock = 27,
    CsdDownloadAllowlist = 28,
    WarnableSuspiciousSite = 29,
}

impl SbThreatType {
    /// `SBThreatType::kMinValue`.
    pub const MIN_VALUE: SbThreatType = SbThreatType::Unused;
    /// `SBThreatType::kMaxValue`.
    pub const MAX_VALUE: SbThreatType = SbThreatType::WarnableSuspiciousSite;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn threat_type_range_is_unused_to_warnable() {
        assert_eq!(0, SbThreatType::MIN_VALUE as i32);
        assert_eq!(29, SbThreatType::MAX_VALUE as i32);
        assert_eq!(1, SbThreatType::Safe as i32);
        assert_eq!(22, SbThreatType::Billing as i32);
    }

    #[test]
    fn threat_source_defaults_to_unknown() {
        assert_eq!(ThreatSource::Unknown, ThreatSource::default());
        assert_eq!(ThreatSubtype::Unknown, ThreatSubtype::default());
    }
}
