// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net/cookies/cookie_inclusion_status.h` and `cookie_inclusion_status.cc`: why
//! a cookie was left out, or what to warn about.

use std::collections::BTreeSet;

/// `CookieInclusionStatus::ExclusionReason`. The numbers are the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ExclusionReason {
    UnknownError = 0,
    HttpOnly = 1,
    SecureOnly = 2,
    DomainMismatch = 3,
    NotOnPath = 4,
    SamesiteStrict = 5,
    SamesiteLax = 6,
    SamesiteUnspecifiedTreatedAsLax = 7,
    SamesiteNoneInsecure = 8,
    UserPreferences = 9,
    FailureToStore = 10,
    NoncookieableScheme = 11,
    OverwriteSecure = 12,
    OverwriteHttpOnly = 13,
    InvalidDomain = 14,
    InvalidPrefix = 15,
    InvalidPartitioned = 16,
    NameValuePairExceedsMaxSize = 17,
    AttributeValueExceedsMaxSize = 18,
    DomainNonAscii = 19,
    PortMismatch = 20,
    SchemeMismatch = 21,
    ShadowingDomain = 22,
    DisallowedCharacter = 23,
    ThirdPartyPhaseout = 24,
    NoCookieContent = 25,
    AnonymousContext = 26,
    InvalidPath = 27,
    AmbiguousSerialization = 28,
    InvalidHost = 29,
}

/// `CookieInclusionStatus::WarningReason`. The numbers are the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WarningReason {
    SamesiteUnspecifiedCrossSiteContext = 0,
    SamesiteNoneInsecure = 1,
    SamesiteUnspecifiedLaxAllowUnsafe = 2,
    SecureAccessGrantedNonCryptographic = 3,
    CrossSiteRedirectDowngradeChangesInclusion = 4,
    CrossSiteRedirectDowngradeChangesInclusionNoInitiator = 5,
    AttributeValueExceedsMaxSize = 6,
    DomainNonAscii = 7,
    PortMismatch = 8,
    SchemeMismatch = 9,
    TentativelyAllowingSecureSourceScheme = 10,
    ShadowingDomain = 11,
    ThirdPartyPhaseout = 12,
    InvalidHost = 13,
}

/// `CookieInclusionStatus::ExemptionReason`. The numbers are the C++ values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ExemptionReason {
    #[default]
    None = 0,
    UserSetting = 1,
    EnterprisePolicy = 2,
    StorageAccess = 3,
    Scheme = 4,
    SameSiteNoneCookiesInSandbox = 5,
}

/// `ExclusionReasonBitset`.
pub type ExclusionReasonBitset = BTreeSet<ExclusionReason>;
/// `WarningReasonBitset`.
pub type WarningReasonBitset = BTreeSet<WarningReason>;

/// `net::CookieInclusionStatus`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CookieInclusionStatus {
    exclusion_reasons: ExclusionReasonBitset,
    warning_reasons: WarningReasonBitset,
    exemption_reason: ExemptionReason,
}

impl CookieInclusionStatus {
    /// `IsInclude`.
    pub fn is_include(&self) -> bool {
        self.exclusion_reasons.is_empty()
    }
    /// `HasExclusionReason`.
    pub fn has_exclusion_reason(&self, reason: ExclusionReason) -> bool {
        self.exclusion_reasons.contains(&reason)
    }
    /// `HasWarningReason`.
    pub fn has_warning_reason(&self, reason: WarningReason) -> bool {
        self.warning_reasons.contains(&reason)
    }
    /// `exclusion_reasons`.
    pub fn exclusion_reasons(&self) -> &ExclusionReasonBitset {
        &self.exclusion_reasons
    }
    /// `warning_reasons`.
    pub fn warning_reasons(&self) -> &WarningReasonBitset {
        &self.warning_reasons
    }
    /// `exemption_reason`.
    pub fn exemption_reason(&self) -> ExemptionReason {
        self.exemption_reason
    }
}
