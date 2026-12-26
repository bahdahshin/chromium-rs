// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/optimization_guide_permissions_util.h`
//! and `optimization_guide_permissions_util.cc`.
//!
//! The C++ asks the global `base::CommandLine` and the global Google API key
//! cache. Here the command line and the cache are parameters.
//!
//! `unified_consent::UrlKeyedDataCollectionConsentHelper` is not in any crate.
//! Its `IsEnabled()` is taken as the trait [`AnonymizedDataCollectionConsent`].

use chromium_base::command_line::CommandLine;
use components_prefs_s2::pref_service::PrefService;
use google_apis_gaia_s1::google_api_keys::{is_google_chrome_api_key_used, ApiKeyCache};

/// `kDisableCheckingUserPermissionsForTestingSwitch`.
pub const DISABLE_CHECKING_USER_PERMISSIONS_FOR_TESTING_SWITCH: &str =
    "disable-checking-optimization-guide-user-permissions";

/// `kGoogleApiKeyConfigurationCheckOverrideSwitch`.
pub const GOOGLE_API_KEY_CONFIGURATION_CHECK_OVERRIDE_SWITCH: &str =
    "optimization-guide-google-api-key-configuration-check-override";

/// `unified_consent::UrlKeyedDataCollectionConsentHelper`, the helper that
/// `NewAnonymizedDataCollectionConsentHelper(pref_service)` makes. Its `IsEnabled()`
/// is the answer that the caller needs. The class is not in any crate.
pub trait AnonymizedDataCollectionConsent {
    /// `IsEnabled()`: whether the user allows anonymized URL-keyed data
    /// collection.
    fn is_enabled(&self, pref_service: &PrefService) -> bool;
}

/// `ShouldOverrideCheckingUserPermissionsToFetchHintsForTesting()`.
fn should_override_checking_user_permissions_to_fetch_hints_for_testing(
    command_line: &CommandLine,
) -> bool {
    command_line.has_switch(DISABLE_CHECKING_USER_PERMISSIONS_FOR_TESTING_SWITCH)
}

/// `ShouldSkipGoogleApiKeyConfigurationCheck()`: true when the switch is set.
pub fn should_skip_google_api_key_configuration_check(command_line: &CommandLine) -> bool {
    command_line.has_switch(GOOGLE_API_KEY_CONFIGURATION_CHECK_OVERRIDE_SWITCH)
}

/// `IsUserPermittedToFetchFromRemoteOptimizationGuide()`.
///
/// Off the record, the answer is no. With the testing switch, it is yes. Without
/// the switch to skip the check, the Google Chrome API key must be in use. The
/// answer is then whether the user consents to anonymized data collection.
pub fn is_user_permitted_to_fetch_from_remote_optimization_guide(
    is_off_the_record: bool,
    pref_service: &PrefService,
    command_line: &CommandLine,
    api_key_cache: &dyn ApiKeyCache,
    consent: &dyn AnonymizedDataCollectionConsent,
) -> bool {
    if is_off_the_record {
        return false;
    }
    if should_override_checking_user_permissions_to_fetch_hints_for_testing(command_line) {
        return true;
    }
    if !should_skip_google_api_key_configuration_check(command_line)
        && !is_google_chrome_api_key_used(api_key_cache)
    {
        return false;
    }
    consent.is_enabled(pref_service)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_pref_store::{make_service, register};

    /// The pref of `unified_consent::prefs::kUrlKeyedAnonymizedDataCollectionEnabled`.
    const URL_KEYED_ANONYMIZED_DATA_COLLECTION_ENABLED: &str =
        "url_keyed_anonymized_data_collection.enabled";

    /// Reads the pref, as the C++ helper does for the default user.
    struct PrefConsent;

    impl AnonymizedDataCollectionConsent for PrefConsent {
        fn is_enabled(&self, pref_service: &PrefService) -> bool {
            pref_service.get_boolean(URL_KEYED_ANONYMIZED_DATA_COLLECTION_ENABLED)
        }
    }

    /// An API key cache that holds only what the tests read.
    #[derive(Clone)]
    struct FakeKeys {
        api_key: String,
        is_chrome_key: bool,
    }

    macro_rules! unused_key {
        ($($name:ident),*) => {
            $(fn $name(&self) -> &str { "" })*
        };
    }

    impl ApiKeyCache for FakeKeys {
        fn has_api_key_configured(&self) -> bool {
            !self.api_key.is_empty()
        }
        fn api_key(&self) -> &str {
            &self.api_key
        }
        unused_key!(
            api_key_non_stable,
            api_key_remoting,
            api_key_soda,
            api_key_partial_translate,
            api_key_sharing,
            api_key_read_aloud,
            api_key_fresnel,
            api_key_boca,
            api_key_cros_system_geo,
            api_key_cros_chrome_geo,
            cdm_server_certificate,
            metrics_key
        );
        fn has_oauth_client_configured(&self) -> bool {
            false
        }
        fn get_client_id(&self, _client: OAuth2Client) -> &str {
            ""
        }
        fn get_client_secret(&self, _client: OAuth2Client) -> &str {
            ""
        }
        fn is_google_chrome_api_key_used(&self) -> bool {
            self.is_chrome_key
        }
        fn set_api_key(&mut self, api_key: &str) {
            self.api_key = api_key.to_owned();
        }
        fn set_client_id(&mut self, _client: OAuth2Client, _client_id: &str) {}
        fn set_client_secret(&mut self, _client: OAuth2Client, _client_secret: &str) {}
    }

    use google_apis_gaia_s1::google_api_keys::OAuth2Client;

    fn service(enabled: bool) -> std::rc::Rc<PrefService> {
        let (service, _) = make_service(|registry| {
            register(
                registry,
                URL_KEYED_ANONYMIZED_DATA_COLLECTION_ENABLED,
                chromium_base::value::Value::Bool(false),
            );
        });
        service.set_boolean(URL_KEYED_ANONYMIZED_DATA_COLLECTION_ENABLED, enabled);
        service
    }

    fn switches(extra: &[&str]) -> CommandLine {
        let mut command_line = CommandLine::from_argv(["chrome"]);
        for switch in extra {
            command_line.append_switch(switch, "");
        }
        command_line
    }

    fn check(
        off_the_record: bool,
        pref: &PrefService,
        command_line: &CommandLine,
        keys: &FakeKeys,
    ) -> bool {
        is_user_permitted_to_fetch_from_remote_optimization_guide(
            off_the_record,
            pref,
            command_line,
            keys,
            &PrefConsent,
        )
    }

    #[test]
    fn default_user() {
        let keys = FakeKeys {
            api_key: "key".to_owned(),
            is_chrome_key: true,
        };
        let command_line = switches(&[GOOGLE_API_KEY_CONFIGURATION_CHECK_OVERRIDE_SWITCH]);
        assert!(!check(false, &service(false), &command_line, &keys));
    }

    #[test]
    fn default_user_anonymous_data_collection_enabled() {
        let keys = FakeKeys {
            api_key: "key".to_owned(),
            is_chrome_key: true,
        };
        let command_line = switches(&[GOOGLE_API_KEY_CONFIGURATION_CHECK_OVERRIDE_SWITCH]);
        assert!(check(false, &service(true), &command_line, &keys));
    }

    #[test]
    fn default_user_anonymous_data_collection_disabled() {
        let keys = FakeKeys {
            api_key: "key".to_owned(),
            is_chrome_key: true,
        };
        let command_line = switches(&[GOOGLE_API_KEY_CONFIGURATION_CHECK_OVERRIDE_SWITCH]);
        assert!(!check(false, &service(false), &command_line, &keys));
    }

    #[test]
    fn requires_google_chrome_api_key() {
        // Without the override switch, the key must be the Google Chrome key.
        let command_line = switches(&[]);
        let pref = service(true);
        let non_official = FakeKeys {
            api_key: "non_official_api_key".to_owned(),
            is_chrome_key: false,
        };
        assert!(!is_google_chrome_api_key_used(&non_official));
        assert!(!check(false, &pref, &command_line, &non_official));

        let official = FakeKeys {
            api_key: "official_api_key".to_owned(),
            is_chrome_key: true,
        };
        assert!(is_google_chrome_api_key_used(&official));
        assert!(check(false, &pref, &command_line, &official));
    }

    #[test]
    fn off_the_record_and_testing_switch() {
        let keys = FakeKeys {
            api_key: String::new(),
            is_chrome_key: false,
        };
        let pref = service(true);
        // Off the record is never permitted, even with the testing switch.
        let testing = switches(&[DISABLE_CHECKING_USER_PERMISSIONS_FOR_TESTING_SWITCH]);
        assert!(!check(true, &pref, &testing, &keys));
        // With the testing switch the answer is yes, whatever the key and consent.
        assert!(check(false, &service(false), &testing, &keys));
    }
}
