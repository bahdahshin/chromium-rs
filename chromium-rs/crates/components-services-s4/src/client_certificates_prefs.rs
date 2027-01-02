// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/enterprise/client_certificates/core/prefs.{h,cc}`.

use components_enterprise_s2::client_certificates_constants::{
    MANAGED_BROWSER_IDENTITY_NAME, MANAGED_PROFILE_IDENTITY_NAME,
    TEMPORARY_MANAGED_BROWSER_IDENTITY_NAME, TEMPORARY_MANAGED_PROFILE_IDENTITY_NAME,
};
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;

/// `client_certificates::prefs`.
pub mod prefs {
    /// Pref to which the "ProvisionManagedClientCertificateForUserPrefs" policy is
    /// mapped.
    pub const PROVISION_MANAGED_CLIENT_CERTIFICATE_FOR_USER_PREFS: &str =
        "client_certificates.provision_for_user.value";
    /// Pref to which the "ProvisionManagedClientCertificateForBrowserPrefs" policy
    /// is mapped.
    pub const PROVISION_MANAGED_CLIENT_CERTIFICATE_FOR_BROWSER_PREFS: &str =
        "client_certificates.provision_for_browser.value";
    /// Pref to which the "ManagedClientCertificateForUserConfig" policy is mapped.
    pub const MANAGED_CLIENT_CERTIFICATE_FOR_USER_CONFIG_PREFS: &str =
        "client_certificates.managed_user_config.value";
    /// Pref to which the "ManagedClientCertificateForBrowserConfig" policy is
    /// mapped.
    pub const MANAGED_CLIENT_CERTIFICATE_FOR_BROWSER_CONFIG_PREFS: &str =
        "client_certificates.managed_browser_config.value";
}

/// `RegisterProfilePrefs`: the prefs of a profile.
pub fn register_profile_prefs(registry: &PrefRegistrySimple) {
    // `RegisterIntegerPref(path, /*default_value=*/0)` has no registration flags.
    registry.register_integer_pref(
        prefs::PROVISION_MANAGED_CLIENT_CERTIFICATE_FOR_USER_PREFS,
        0,
        0,
    );
    registry.register_dictionary_pref(prefs::MANAGED_CLIENT_CERTIFICATE_FOR_USER_CONFIG_PREFS, 0);
    registry.register_dictionary_pref(MANAGED_PROFILE_IDENTITY_NAME, 0);
    registry.register_dictionary_pref(TEMPORARY_MANAGED_PROFILE_IDENTITY_NAME, 0);
}

/// `RegisterLocalStatePrefs`: the prefs of the browser.
pub fn register_local_state_prefs(registry: &PrefRegistrySimple) {
    // `RegisterIntegerPref(path, /*default_value=*/0)` has no registration flags.
    registry.register_integer_pref(
        prefs::PROVISION_MANAGED_CLIENT_CERTIFICATE_FOR_BROWSER_PREFS,
        0,
        0,
    );
    registry.register_dictionary_pref(
        prefs::MANAGED_CLIENT_CERTIFICATE_FOR_BROWSER_CONFIG_PREFS,
        0,
    );
    registry.register_dictionary_pref(MANAGED_BROWSER_IDENTITY_NAME, 0);
    registry.register_dictionary_pref(TEMPORARY_MANAGED_BROWSER_IDENTITY_NAME, 0);
}
