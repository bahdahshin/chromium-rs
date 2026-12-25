// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cookies/cookie_setting_override.h`.

use std::collections::BTreeSet;

/// `net::CookieSettingOverride`: an override for the cookie setting checks.
/// Use `CookieSettingOverrides` for any number of them together. The empty
/// set means no overrides.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CookieSettingOverride {
    /// The caller may use an existing Storage Access API grant (if a matching
    /// grant exists) to access third-party cookies. This "opt-in" signal is
    /// from script execution, i.e. `document.requestStorageAccess()`.
    StorageAccessGrantEligible = 0,
    /// Third-party cookies are forced disabled. Other cookie exceptions like
    /// the storage access API could still allow them. This override takes
    /// precedence over `ForceEnableThirdPartyCookies`.
    ForceDisableThirdPartyCookies = 1,
    /// The caller may use an existing Storage Access API grant to access
    /// third-party cookies. Some integrations with stricter requirements, such
    /// as the FedCM/SAA integration, are not in scope for this variant.
    StorageAccessGrantEligibleViaHeader = 2,
    /// The context is sandboxed in a frame that is same-site with the
    /// top-level frame up its entire ancestor chain. SameSite=None cookies
    /// should be included in same-site requests from sandboxed contexts that
    /// have the 'allow-same-site-none-cookies' value.
    AllowSameSiteNoneCookiesInSandbox = 3,
    /// Third-party cookies behave as they would when no setting or override
    /// exists to restrict them. This override is secondary to
    /// `ForceDisableThirdPartyCookies`, and has no effect if both exist.
    ForceEnableThirdPartyCookies = 4,
    /// Cookies and storage access are forced allowed regardless of the
    /// COOKIES site settings or third-party cookie blocking. This override
    /// takes precedence over `ForceDisableThirdPartyCookies`, but is secondary
    /// to `ForceDisablePartitionedCookies` for partitioned cookies.
    ForceAllowCookies = 5,
    /// Partitioned cookies are forced disabled: they are neither sent nor
    /// stored, even when unpartitioned cookies are allowed. This override
    /// takes precedence over `ForceAllowCookies`.
    ForceDisablePartitionedCookies = 6,
}

impl CookieSettingOverride {
    /// `kMinValue`: the first override.
    pub const MIN_VALUE: CookieSettingOverride = CookieSettingOverride::StorageAccessGrantEligible;
    /// `kMaxValue`: the last override.
    pub const MAX_VALUE: CookieSettingOverride =
        CookieSettingOverride::ForceDisablePartitionedCookies;
}

/// `net::CookieSettingOverrides`, which is `base::EnumSet<CookieSettingOverride>`.
/// The C++ `EnumSet` is mapped to an ordered set, as in other ports.
pub type CookieSettingOverrides = BTreeSet<CookieSettingOverride>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_in_order() {
        assert!(CookieSettingOverride::MIN_VALUE < CookieSettingOverride::MAX_VALUE);
        assert_eq!(0, CookieSettingOverride::MIN_VALUE as i32);
        assert_eq!(6, CookieSettingOverride::MAX_VALUE as i32);
    }

    #[test]
    fn overrides_form_a_set() {
        let mut overrides = CookieSettingOverrides::new();
        assert!(overrides.is_empty());
        overrides.insert(CookieSettingOverride::ForceAllowCookies);
        overrides.insert(CookieSettingOverride::ForceAllowCookies);
        assert_eq!(1, overrides.len());
        assert!(overrides.contains(&CookieSettingOverride::ForceAllowCookies));
    }
}
