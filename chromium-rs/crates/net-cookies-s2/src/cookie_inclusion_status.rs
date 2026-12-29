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

/// Every `ExclusionReason`, in numerical order (`ExclusionReasonBitset::kValueCount`).
pub const ALL_EXCLUSION_REASONS: [ExclusionReason; 30] = [
    ExclusionReason::UnknownError,
    ExclusionReason::HttpOnly,
    ExclusionReason::SecureOnly,
    ExclusionReason::DomainMismatch,
    ExclusionReason::NotOnPath,
    ExclusionReason::SamesiteStrict,
    ExclusionReason::SamesiteLax,
    ExclusionReason::SamesiteUnspecifiedTreatedAsLax,
    ExclusionReason::SamesiteNoneInsecure,
    ExclusionReason::UserPreferences,
    ExclusionReason::FailureToStore,
    ExclusionReason::NoncookieableScheme,
    ExclusionReason::OverwriteSecure,
    ExclusionReason::OverwriteHttpOnly,
    ExclusionReason::InvalidDomain,
    ExclusionReason::InvalidPrefix,
    ExclusionReason::InvalidPartitioned,
    ExclusionReason::NameValuePairExceedsMaxSize,
    ExclusionReason::AttributeValueExceedsMaxSize,
    ExclusionReason::DomainNonAscii,
    ExclusionReason::PortMismatch,
    ExclusionReason::SchemeMismatch,
    ExclusionReason::ShadowingDomain,
    ExclusionReason::DisallowedCharacter,
    ExclusionReason::ThirdPartyPhaseout,
    ExclusionReason::NoCookieContent,
    ExclusionReason::AnonymousContext,
    ExclusionReason::InvalidPath,
    ExclusionReason::AmbiguousSerialization,
    ExclusionReason::InvalidHost,
];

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

/// Every `WarningReason`, in numerical order (`WarningReasonBitset::kValueCount`).
pub const ALL_WARNING_REASONS: [WarningReason; 14] = [
    WarningReason::SamesiteUnspecifiedCrossSiteContext,
    WarningReason::SamesiteNoneInsecure,
    WarningReason::SamesiteUnspecifiedLaxAllowUnsafe,
    WarningReason::SecureAccessGrantedNonCryptographic,
    WarningReason::CrossSiteRedirectDowngradeChangesInclusion,
    WarningReason::CrossSiteRedirectDowngradeChangesInclusionNoInitiator,
    WarningReason::AttributeValueExceedsMaxSize,
    WarningReason::DomainNonAscii,
    WarningReason::PortMismatch,
    WarningReason::SchemeMismatch,
    WarningReason::TentativelyAllowingSecureSourceScheme,
    WarningReason::ShadowingDomain,
    WarningReason::ThirdPartyPhaseout,
    WarningReason::InvalidHost,
];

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
    /// `HasOnlyExclusionReason`.
    pub fn has_only_exclusion_reason(&self, reason: ExclusionReason) -> bool {
        self.exclusion_reasons.contains(&reason) && self.exclusion_reasons.len() == 1
    }
    /// `AddExclusionReason`.
    pub fn add_exclusion_reason(&mut self, reason: ExclusionReason) {
        self.exclusion_reasons.insert(reason);
        // If the cookie would be excluded for reasons other than the new SameSite
        // rules, don't bother warning about it.
        self.maybe_clear_same_site_warning();
        // If the cookie would be excluded for reasons unrelated to 3pcd, don't bother
        // warning about 3pcd.
        self.maybe_clear_third_party_phaseout_reason();
        // If the cookie would have been excluded, clear the exemption reason.
        self.exemption_reason = ExemptionReason::None;
    }
    /// `RemoveExclusionReason`.
    pub fn remove_exclusion_reason(&mut self, reason: ExclusionReason) {
        self.exclusion_reasons.remove(&reason);
    }
    /// `RemoveExclusionReasons`.
    pub fn remove_exclusion_reasons(&mut self, reasons: ExclusionReasonBitset) {
        self.exclusion_reasons = self.exclusion_reasons_without(&reasons);
    }
    /// `MaybeSetExemptionReason`. Only updates the exemption reason if the
    /// cookie was not already excluded and does not already have one.
    pub fn maybe_set_exemption_reason(&mut self, reason: ExemptionReason) {
        if self.is_include() && self.exemption_reason == ExemptionReason::None {
            self.exemption_reason = reason;
        }
    }
    /// `ExclusionReasonsWithout`.
    fn exclusion_reasons_without(&self, reasons: &ExclusionReasonBitset) -> ExclusionReasonBitset {
        self.exclusion_reasons
            .difference(reasons)
            .copied()
            .collect()
    }
    /// `MaybeClearSameSiteWarning`. If the cookie would have been excluded for
    /// reasons other than SameSite ones, clears the SameSite warnings. Also
    /// clears the downgrade warning if the metrics would not be recorded.
    pub fn maybe_clear_same_site_warning(&mut self) {
        let same_site_only: ExclusionReasonBitset = [
            ExclusionReason::SamesiteUnspecifiedTreatedAsLax,
            ExclusionReason::SamesiteNoneInsecure,
        ]
        .into_iter()
        .collect();
        if !self.exclusion_reasons_without(&same_site_only).is_empty() {
            self.remove_warning_reason(WarningReason::SamesiteUnspecifiedCrossSiteContext);
            self.remove_warning_reason(WarningReason::SamesiteNoneInsecure);
            self.remove_warning_reason(WarningReason::SamesiteUnspecifiedLaxAllowUnsafe);
        }
        if !self.should_record_downgrade_metrics() {
            self.remove_warning_reason(WarningReason::CrossSiteRedirectDowngradeChangesInclusion);
        }
    }
    /// `MaybeClearThirdPartyPhaseoutReason`. If the cookie would have been
    /// excluded by reasons that are not third-party phaseout related, clears the
    /// phaseout warning and exclusion.
    fn maybe_clear_third_party_phaseout_reason(&mut self) {
        let phaseout: ExclusionReasonBitset =
            [ExclusionReason::ThirdPartyPhaseout].into_iter().collect();
        if !self.is_include() {
            self.remove_warning_reason(WarningReason::ThirdPartyPhaseout);
        }
        if !self.exclusion_reasons_without(&phaseout).is_empty() {
            self.remove_exclusion_reasons(phaseout);
        }
    }
    /// `ShouldRecordDowngradeMetrics`. Whether to record the breaking downgrade
    /// metrics if the cookie is included or only excluded for insufficient
    /// same-site context.
    pub fn should_record_downgrade_metrics(&self) -> bool {
        let same_site_context: ExclusionReasonBitset = [
            ExclusionReason::SamesiteStrict,
            ExclusionReason::SamesiteLax,
            ExclusionReason::SamesiteUnspecifiedTreatedAsLax,
        ]
        .into_iter()
        .collect();
        self.exclusion_reasons_without(&same_site_context)
            .is_empty()
    }
    /// `ShouldWarn`.
    pub fn should_warn(&self) -> bool {
        !self.warning_reasons.is_empty()
    }
    /// `HasWarningReason`.
    pub fn has_warning_reason(&self, reason: WarningReason) -> bool {
        self.warning_reasons.contains(&reason)
    }
    /// `AddWarningReason`.
    pub fn add_warning_reason(&mut self, reason: WarningReason) {
        self.warning_reasons.insert(reason);
    }
    /// `RemoveWarningReason`.
    pub fn remove_warning_reason(&mut self, reason: WarningReason) {
        self.warning_reasons.remove(&reason);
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
    /// `GetDebugString`.
    pub fn get_debug_string(&self) -> String {
        let mut out = String::new();
        if self.is_include() {
            out.push_str("INCLUDE, ");
        }
        for reason in ALL_EXCLUSION_REASONS {
            if self.has_exclusion_reason(reason) {
                out.push_str(exclusion_reason_name(reason));
                out.push_str(", ");
            }
        }
        // Add warning
        if !self.should_warn() {
            out.push_str("DO_NOT_WARN, ");
        }
        for reason in ALL_WARNING_REASONS {
            if self.has_warning_reason(reason) {
                out.push_str(warning_reason_name(reason));
                out.push_str(", ");
            }
        }
        // Add exemption reason
        out.push_str(match self.exemption_reason {
            ExemptionReason::None => "NO_EXEMPTION",
            ExemptionReason::UserSetting => "ExemptionUserSetting",
            ExemptionReason::EnterprisePolicy => "ExemptionEnterprisePolicy",
            ExemptionReason::StorageAccess => "ExemptionStorageAccess",
            ExemptionReason::Scheme => "ExemptionScheme",
            ExemptionReason::SameSiteNoneCookiesInSandbox => {
                "ExemptionSameSiteNoneCookiesInSandbox"
            }
        });
        out
    }
    /// `HasExactlyExclusionReasonsForTesting`. Ignores warnings.
    pub fn has_exactly_exclusion_reasons_for_testing(
        &self,
        reasons: ExclusionReasonBitset,
    ) -> bool {
        self.exclusion_reasons == reasons
    }
    /// `HasExactlyWarningReasonsForTesting`. Ignores exclusions.
    pub fn has_exactly_warning_reasons_for_testing(&self, reasons: WarningReasonBitset) -> bool {
        self.warning_reasons == reasons
    }
    /// `MakeFromReasonsForTesting`. As in C++, this CHECKs (panics) if the
    /// given reasons are self-inconsistent.
    pub fn make_from_reasons_for_testing(
        exclusions: ExclusionReasonBitset,
        warnings: WarningReasonBitset,
        exemption: ExemptionReason,
    ) -> Self {
        match Self::make_from_components(exclusions, warnings, exemption) {
            Some(status) => status,
            None => panic!("CookieInclusionStatus reasons could not be applied"),
        }
    }
    /// `MakeFromComponents`. Returns `None` if the reasons would not all be kept.
    pub fn make_from_components(
        exclusions: ExclusionReasonBitset,
        warnings: WarningReasonBitset,
        exemption: ExemptionReason,
    ) -> Option<Self> {
        let mut status = Self::default();
        for reason in exclusions.iter().copied() {
            status.add_exclusion_reason(reason);
        }
        for warning in warnings.iter().copied() {
            status.add_warning_reason(warning);
        }
        status.maybe_set_exemption_reason(exemption);
        if status.exclusion_reasons != exclusions
            || status.warning_reasons != warnings
            || status.exemption_reason != exemption
        {
            return None;
        }
        Some(status)
    }
    /// `ExcludedByUserPreferencesOrTPCD`. Whether the cookie was excluded
    /// because of user preferences or 3PCD.
    pub fn excluded_by_user_preferences_or_tpcd(&self) -> bool {
        self.has_only_exclusion_reason(ExclusionReason::UserPreferences)
            || self.has_only_exclusion_reason(ExclusionReason::ThirdPartyPhaseout)
    }
    /// `ResetForTesting`.
    pub fn reset_for_testing(&mut self) {
        self.exclusion_reasons.clear();
        self.warning_reasons.clear();
        self.exemption_reason = ExemptionReason::None;
    }
}

/// `operator<<`: writes `GetDebugString`.
impl std::fmt::Display for CookieInclusionStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.get_debug_string())
    }
}

/// The C++ name of an exclusion reason, as in `GetDebugString`.
fn exclusion_reason_name(reason: ExclusionReason) -> &'static str {
    match reason {
        ExclusionReason::UnknownError => "EXCLUDE_UNKNOWN_ERROR",
        ExclusionReason::HttpOnly => "EXCLUDE_HTTP_ONLY",
        ExclusionReason::SecureOnly => "EXCLUDE_SECURE_ONLY",
        ExclusionReason::DomainMismatch => "EXCLUDE_DOMAIN_MISMATCH",
        ExclusionReason::NotOnPath => "EXCLUDE_NOT_ON_PATH",
        ExclusionReason::SamesiteStrict => "EXCLUDE_SAMESITE_STRICT",
        ExclusionReason::SamesiteLax => "EXCLUDE_SAMESITE_LAX",
        ExclusionReason::SamesiteUnspecifiedTreatedAsLax => {
            "EXCLUDE_SAMESITE_UNSPECIFIED_TREATED_AS_LAX"
        }
        ExclusionReason::SamesiteNoneInsecure => "EXCLUDE_SAMESITE_NONE_INSECURE",
        ExclusionReason::UserPreferences => "EXCLUDE_USER_PREFERENCES",
        ExclusionReason::FailureToStore => "EXCLUDE_FAILURE_TO_STORE",
        ExclusionReason::NoncookieableScheme => "EXCLUDE_NONCOOKIEABLE_SCHEME",
        ExclusionReason::OverwriteSecure => "EXCLUDE_OVERWRITE_SECURE",
        ExclusionReason::OverwriteHttpOnly => "EXCLUDE_OVERWRITE_HTTP_ONLY",
        ExclusionReason::InvalidDomain => "EXCLUDE_INVALID_DOMAIN",
        ExclusionReason::InvalidPrefix => "EXCLUDE_INVALID_PREFIX",
        ExclusionReason::InvalidPartitioned => "EXCLUDE_INVALID_PARTITIONED",
        ExclusionReason::NameValuePairExceedsMaxSize => "EXCLUDE_NAME_VALUE_PAIR_EXCEEDS_MAX_SIZE",
        ExclusionReason::AttributeValueExceedsMaxSize => "EXCLUDE_ATTRIBUTE_VALUE_EXCEEDS_MAX_SIZE",
        ExclusionReason::DomainNonAscii => "EXCLUDE_DOMAIN_NON_ASCII",
        ExclusionReason::PortMismatch => "EXCLUDE_PORT_MISMATCH",
        ExclusionReason::SchemeMismatch => "EXCLUDE_SCHEME_MISMATCH",
        ExclusionReason::ShadowingDomain => "EXCLUDE_SHADOWING_DOMAIN",
        ExclusionReason::DisallowedCharacter => "EXCLUDE_DISALLOWED_CHARACTER",
        ExclusionReason::ThirdPartyPhaseout => "EXCLUDE_THIRD_PARTY_PHASEOUT",
        ExclusionReason::NoCookieContent => "EXCLUDE_NO_COOKIE_CONTENT",
        ExclusionReason::AnonymousContext => "EXCLUDE_ANONYMOUS_CONTEXT",
        ExclusionReason::InvalidPath => "EXCLUDE_INVALID_PATH",
        ExclusionReason::AmbiguousSerialization => "EXCLUDE_AMBIGUOUS_SERIALIZATION",
        ExclusionReason::InvalidHost => "EXCLUDE_INVALID_HOST",
    }
}

/// The C++ name of a warning reason, as in `GetDebugString`.
fn warning_reason_name(reason: WarningReason) -> &'static str {
    match reason {
        WarningReason::SamesiteUnspecifiedCrossSiteContext => {
            "WARN_SAMESITE_UNSPECIFIED_CROSS_SITE_CONTEXT"
        }
        WarningReason::SamesiteNoneInsecure => "WARN_SAMESITE_NONE_INSECURE",
        WarningReason::SamesiteUnspecifiedLaxAllowUnsafe => {
            "WARN_SAMESITE_UNSPECIFIED_LAX_ALLOW_UNSAFE"
        }
        WarningReason::SecureAccessGrantedNonCryptographic => {
            "WARN_SECURE_ACCESS_GRANTED_NON_CRYPTOGRAPHIC"
        }
        WarningReason::CrossSiteRedirectDowngradeChangesInclusion => {
            "WARN_CROSS_SITE_REDIRECT_DOWNGRADE_CHANGES_INCLUSION"
        }
        WarningReason::CrossSiteRedirectDowngradeChangesInclusionNoInitiator => {
            "WARN_CROSS_SITE_REDIRECT_DOWNGRADE_CHANGES_INCLUSION_NO_INITIATOR"
        }
        WarningReason::AttributeValueExceedsMaxSize => "WARN_ATTRIBUTE_VALUE_EXCEEDS_MAX_SIZE",
        WarningReason::DomainNonAscii => "WARN_DOMAIN_NON_ASCII",
        WarningReason::PortMismatch => "WARN_PORT_MISMATCH",
        WarningReason::SchemeMismatch => "WARN_SCHEME_MISMATCH",
        WarningReason::TentativelyAllowingSecureSourceScheme => {
            "WARN_TENTATIVELY_ALLOWING_SECURE_SOURCE_SCHEME"
        }
        WarningReason::ShadowingDomain => "WARN_SHADOWING_DOMAIN",
        WarningReason::ThirdPartyPhaseout => "WARN_THIRD_PARTY_PHASEOUT",
        WarningReason::InvalidHost => "WARN_INVALID_HOST",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn excl(reasons: &[ExclusionReason]) -> ExclusionReasonBitset {
        reasons.iter().copied().collect()
    }

    fn warn(reasons: &[WarningReason]) -> WarningReasonBitset {
        reasons.iter().copied().collect()
    }

    /// `CookieInclusionStatusTest.IncludeStatus`.
    #[test]
    fn include_status() {
        let status = CookieInclusionStatus::default();
        assert!(status.is_include());
        for reason in ALL_EXCLUSION_REASONS {
            assert!(!status.has_exclusion_reason(reason));
        }
        for reason in ALL_WARNING_REASONS {
            assert!(!status.has_warning_reason(reason));
        }
        assert!(!status.has_exclusion_reason(ExclusionReason::UnknownError));
    }

    /// `CookieInclusionStatusTest.ExcludeStatus`.
    #[test]
    fn exclude_status() {
        for reason1 in ALL_EXCLUSION_REASONS {
            if reason1 != ExclusionReason::ThirdPartyPhaseout {
                continue;
            }
            let status_one_reason = CookieInclusionStatus::make_from_reasons_for_testing(
                excl(&[reason1]),
                WarningReasonBitset::new(),
                ExemptionReason::None,
            );
            assert!(!status_one_reason.is_include());
            assert!(status_one_reason.has_exclusion_reason(reason1));
            assert!(status_one_reason.has_only_exclusion_reason(reason1));
            for reason2 in ALL_EXCLUSION_REASONS {
                if reason1 == reason2 {
                    continue;
                }
                if reason2 != ExclusionReason::ThirdPartyPhaseout {
                    continue;
                }
                assert!(!status_one_reason.has_exclusion_reason(reason2));
                assert!(!status_one_reason.has_only_exclusion_reason(reason2));
                let mut status_two_reasons = status_one_reason.clone();
                status_two_reasons.add_exclusion_reason(reason2);
                assert!(!status_two_reasons.is_include());
            }
        }
    }

    /// `CookieInclusionStatusTest.ExcludeStatus_MaybeClearThirdPartyPhaseoutReason`.
    #[test]
    fn exclude_status_maybe_clear_third_party_phaseout_reason() {
        let reason1 = ExclusionReason::ThirdPartyPhaseout;
        let status_one_reason = CookieInclusionStatus::make_from_reasons_for_testing(
            excl(&[reason1]),
            WarningReasonBitset::new(),
            ExemptionReason::None,
        );
        assert!(!status_one_reason.is_include());
        assert!(status_one_reason.has_only_exclusion_reason(reason1));
        for reason2 in ALL_EXCLUSION_REASONS {
            if reason1 == reason2 {
                continue;
            }
            assert!(!status_one_reason.has_exclusion_reason(reason2));
            let mut status_two_reasons = status_one_reason.clone();
            status_two_reasons.add_exclusion_reason(reason2);
            assert!(!status_two_reasons.is_include());
            assert!(status_two_reasons.has_only_exclusion_reason(reason2));
        }
    }

    /// `CookieInclusionStatusTest.AddExclusionReason_MaybeClearThirdPartyPhaseoutReason`.
    #[test]
    fn add_exclusion_reason_maybe_clear_third_party_phaseout_reason() {
        let mut status = CookieInclusionStatus::default();
        status.add_warning_reason(WarningReason::ThirdPartyPhaseout);
        assert!(status.should_warn());
        assert!(status
            .has_exactly_warning_reasons_for_testing(warn(&[WarningReason::ThirdPartyPhaseout])));
        // Adding an exclusion reason should clear 3PCD warning reason.
        status.add_exclusion_reason(ExclusionReason::ThirdPartyPhaseout);
        assert!(status.has_exactly_exclusion_reasons_for_testing(excl(&[
            ExclusionReason::ThirdPartyPhaseout
        ])));
        assert!(!status.should_warn());
        // Adding an exclusion reason unrelated with 3PCD should clear 3PCD related
        // exclusion reasons.
        status.add_exclusion_reason(ExclusionReason::SamesiteNoneInsecure);
        assert!(status.has_exactly_exclusion_reasons_for_testing(excl(&[
            ExclusionReason::SamesiteNoneInsecure
        ])));
        assert!(!status.is_include());
    }

    /// `CookieInclusionStatusTest.AddExclusionReason`.
    #[test]
    fn add_exclusion_reason() {
        let mut status = CookieInclusionStatus::default();
        status.add_warning_reason(WarningReason::SamesiteUnspecifiedLaxAllowUnsafe);
        status.add_exclusion_reason(ExclusionReason::UnknownError);
        assert!(status
            .has_exactly_exclusion_reasons_for_testing(excl(&[ExclusionReason::UnknownError])));
        // Adding an exclusion reason other than
        // EXCLUDE_SAMESITE_UNSPECIFIED_TREATED_AS_LAX or
        // EXCLUDE_SAMESITE_NONE_INSECURE should clear any SameSite warning.
        assert!(!status.should_warn());

        status = CookieInclusionStatus::default();
        status.add_warning_reason(WarningReason::SamesiteUnspecifiedCrossSiteContext);
        status.add_exclusion_reason(ExclusionReason::SamesiteUnspecifiedTreatedAsLax);
        assert!(status.has_exactly_exclusion_reasons_for_testing(excl(&[
            ExclusionReason::SamesiteUnspecifiedTreatedAsLax
        ])));
        assert!(status.has_exactly_warning_reasons_for_testing(warn(&[
            WarningReason::SamesiteUnspecifiedCrossSiteContext
        ])));
    }

    /// `CookieInclusionStatusTest.ExemptionReason`.
    #[test]
    fn exemption_reason() {
        let mut status = CookieInclusionStatus::default();
        status.maybe_set_exemption_reason(ExemptionReason::UserSetting);
        assert_eq!(status.exemption_reason(), ExemptionReason::UserSetting);
        assert!(status.is_include());
        assert_eq!(
            status.get_debug_string(),
            "INCLUDE, DO_NOT_WARN, ExemptionUserSetting"
        );
        // Updating exemption reason would be no-op.
        status.maybe_set_exemption_reason(ExemptionReason::EnterprisePolicy);
        assert_eq!(status.exemption_reason(), ExemptionReason::UserSetting);
        // Adding an exclusion reason resets the exemption reason.
        status.add_exclusion_reason(ExclusionReason::UnknownError);
        assert_eq!(status.exemption_reason(), ExemptionReason::None);
        // Setting exemption reason when the cookie is already excluded would be
        // no-op.
        status.maybe_set_exemption_reason(ExemptionReason::EnterprisePolicy);
        assert_eq!(status.exemption_reason(), ExemptionReason::None);
    }

    /// `CookieInclusionStatusTest.CheckEachWarningReason`.
    #[test]
    fn check_each_warning_reason() {
        let mut status = CookieInclusionStatus::default();
        assert!(!status.should_warn());
        for reason in ALL_WARNING_REASONS {
            status.add_warning_reason(reason);
            assert!(status.is_include());
            assert!(status.should_warn());
            assert!(status.has_warning_reason(reason));
            for other in ALL_WARNING_REASONS {
                if other != reason {
                    assert!(!status.has_warning_reason(other));
                }
            }
            status.remove_warning_reason(reason);
            assert!(!status.should_warn());
        }
    }

    /// `CookieInclusionStatusTest.RemoveExclusionReason`.
    #[test]
    fn remove_exclusion_reason() {
        let mut status = CookieInclusionStatus::make_from_reasons_for_testing(
            excl(&[ExclusionReason::UnknownError]),
            WarningReasonBitset::new(),
            ExemptionReason::None,
        );
        assert!(status.has_exclusion_reason(ExclusionReason::UnknownError));
        status.remove_exclusion_reason(ExclusionReason::UnknownError);
        assert!(!status.has_exclusion_reason(ExclusionReason::UnknownError));
    }

    /// `CookieInclusionStatusTest.RemoveWarningReason`.
    #[test]
    fn remove_warning_reason() {
        let mut status = CookieInclusionStatus::make_from_reasons_for_testing(
            excl(&[ExclusionReason::UnknownError]),
            warn(&[WarningReason::SamesiteNoneInsecure]),
            ExemptionReason::None,
        );
        assert!(status.should_warn());
        assert!(status.has_warning_reason(WarningReason::SamesiteNoneInsecure));
        status.remove_warning_reason(WarningReason::SamesiteNoneInsecure);
        assert!(!status.should_warn());
        assert!(!status.has_warning_reason(WarningReason::SamesiteNoneInsecure));
        // Removing a nonexistent warning reason doesn't do anything.
        assert!(!status.has_warning_reason(WarningReason::SamesiteUnspecifiedCrossSiteContext));
        status.remove_warning_reason(WarningReason::SamesiteUnspecifiedCrossSiteContext);
        assert!(!status.should_warn());
        assert!(!status.has_warning_reason(WarningReason::SamesiteUnspecifiedCrossSiteContext));
    }

    /// `CookieInclusionStatusTest.RemoveExclusionReasons`.
    #[test]
    fn remove_exclusion_reasons() {
        let mut status = CookieInclusionStatus::make_from_reasons_for_testing(
            excl(&[
                ExclusionReason::UnknownError,
                ExclusionReason::SamesiteStrict,
                ExclusionReason::UserPreferences,
            ]),
            WarningReasonBitset::new(),
            ExemptionReason::None,
        );
        assert!(status.has_exactly_exclusion_reasons_for_testing(excl(&[
            ExclusionReason::UnknownError,
            ExclusionReason::SamesiteStrict,
            ExclusionReason::UserPreferences,
        ])));
        status.remove_exclusion_reasons(excl(&[
            ExclusionReason::UnknownError,
            ExclusionReason::UnknownError,
            ExclusionReason::SamesiteStrict,
        ]));
        assert!(status
            .has_exactly_exclusion_reasons_for_testing(excl(&[ExclusionReason::UserPreferences])));
    }

    /// `CookieInclusionStatusTest.ExcludedByUserPreferencesOrTPCD`.
    #[test]
    fn excluded_by_user_preferences_or_tpcd() {
        let status = CookieInclusionStatus::make_from_reasons_for_testing(
            excl(&[ExclusionReason::UserPreferences]),
            WarningReasonBitset::new(),
            ExemptionReason::None,
        );
        assert!(status.excluded_by_user_preferences_or_tpcd());
        let status = CookieInclusionStatus::make_from_reasons_for_testing(
            excl(&[ExclusionReason::ThirdPartyPhaseout]),
            WarningReasonBitset::new(),
            ExemptionReason::None,
        );
        assert!(status.excluded_by_user_preferences_or_tpcd());
        let status = CookieInclusionStatus::make_from_reasons_for_testing(
            excl(&[
                ExclusionReason::UserPreferences,
                ExclusionReason::FailureToStore,
            ]),
            WarningReasonBitset::new(),
            ExemptionReason::None,
        );
        assert!(!status.excluded_by_user_preferences_or_tpcd());
        let status = CookieInclusionStatus::make_from_reasons_for_testing(
            excl(&[ExclusionReason::FailureToStore]),
            WarningReasonBitset::new(),
            ExemptionReason::None,
        );
        assert!(!status.excluded_by_user_preferences_or_tpcd());
    }

    /// `CookieInclusionStatus::MakeFromComponents` keeps the reasons only when
    /// they are consistent.
    #[test]
    fn make_from_components_rejects_inconsistent_reasons() {
        assert!(CookieInclusionStatus::make_from_components(
            excl(&[ExclusionReason::UnknownError]),
            warn(&[WarningReason::SamesiteNoneInsecure]),
            ExemptionReason::None,
        )
        .is_some());
        // The exclusions are added before the warnings, so the warnings are kept.
        assert!(CookieInclusionStatus::make_from_components(
            excl(&[ExclusionReason::UnknownError]),
            warn(&[WarningReason::SamesiteNoneInsecure]),
            ExemptionReason::None,
        )
        .is_some());
        // An exemption cannot be kept for an excluded cookie.
        assert!(CookieInclusionStatus::make_from_components(
            excl(&[ExclusionReason::UnknownError]),
            WarningReasonBitset::new(),
            ExemptionReason::UserSetting,
        )
        .is_none());
    }

    /// `GetDebugString` lists the reasons in numerical order. The C++ tests
    /// `InvalidExclusionReason` and `InvalidWarningReason` check out-of-range
    /// values, which Rust enums cannot hold, so they are not ported.
    #[test]
    fn debug_string_lists_reasons_in_order() {
        let status = CookieInclusionStatus::make_from_reasons_for_testing(
            excl(&[ExclusionReason::HttpOnly, ExclusionReason::UnknownError]),
            warn(&[WarningReason::DomainNonAscii]),
            ExemptionReason::None,
        );
        assert_eq!(
            status.get_debug_string(),
            "EXCLUDE_UNKNOWN_ERROR, EXCLUDE_HTTP_ONLY, WARN_DOMAIN_NON_ASCII, NO_EXEMPTION"
        );
    }
}
