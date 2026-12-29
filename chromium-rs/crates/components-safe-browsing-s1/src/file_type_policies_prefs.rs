// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/content/common/file_type_policies/file_type_policies_prefs.{h,cc}`.

use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;

/// `safe_browsing::file_type::prefs`.
pub mod prefs {
    /// `kExemptDomainFileTypePairsFromFileTypeDownloadWarnings`.
    pub const EXEMPT_DOMAIN_FILE_TYPE_PAIRS_FROM_FILE_TYPE_DOWNLOAD_WARNINGS: &str =
        "downloads.exempt_domain_filetype_pair_from_file_type_downloads_warnings";
}

/// `RegisterProfilePrefs`: registers the list pref of the exempt domain and
/// file type pairs, with the default flags.
pub fn register_profile_prefs(registry: &PrefRegistrySimple) {
    registry.register_list_pref(
        prefs::EXEMPT_DOMAIN_FILE_TYPE_PAIRS_FROM_FILE_TYPE_DOWNLOAD_WARNINGS,
        NO_REGISTRATION_FLAGS,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pref_name_matches_cpp() {
        assert_eq!(
            prefs::EXEMPT_DOMAIN_FILE_TYPE_PAIRS_FROM_FILE_TYPE_DOWNLOAD_WARNINGS,
            "downloads.exempt_domain_filetype_pair_from_file_type_downloads_warnings"
        );
    }

    #[test]
    fn register_profile_prefs_registers_list_pref() {
        let registry = PrefRegistrySimple::new();
        let path = prefs::EXEMPT_DOMAIN_FILE_TYPE_PAIRS_FROM_FILE_TYPE_DOWNLOAD_WARNINGS;
        assert!(registry.registry().get_registered_pref_type(path).is_none());
        register_profile_prefs(&registry);
        assert!(registry.registry().get_registered_pref_type(path).is_some());
        assert_eq!(
            registry.registry().get_registration_flags(path),
            NO_REGISTRATION_FLAGS
        );
    }
}
