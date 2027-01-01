// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/child_accounts/edu_coexistence_tos_store_utils.{h,cc}`.
//!
//! The dictionary pref is read with `get_dict` and written as a whole, or with
//! [`ScopedDictPrefUpdate`] for one account. The keys are dotted paths, as in
//! `base::DictValue::SetByDottedPath`.
//!
//! `LOG(ERROR)` calls are left out. They only report a version that is not a
//! number, and the result is `false` either way.

use chromium_base::strings::string_to_int;
use chromium_base::value::{Dict, Value};
use components_prefs_s1::dotted_path::set_by_dotted_path;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::ScopedDictPrefUpdate;
use google_apis_gaia_s1::gaia_id::GaiaId;

/// `prefs::kEduCoexistenceToSAcceptedVersion`, from `ash/constants/ash_pref_names.h`.
pub const K_EDU_COEXISTENCE_TOS_ACCEPTED_VERSION: &str =
    "family_link_user.edu_coexistence_tos_accepted_version";

/// `kMinTOSVersionNumber`, from `edu_coexistence_tos_store_utils.cc`.
pub const K_MIN_TOS_VERSION_NUMBER: &str = "337351677";

/// `UserConsentInfo`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserConsentInfo {
    pub edu_account_gaia_id: GaiaId,
    pub edu_coexistence_tos_version: String,
}

impl UserConsentInfo {
    /// `UserConsentInfo(const GaiaId& gaia_id, std::string_view version)`.
    pub fn new(gaia_id: GaiaId, version: &str) -> Self {
        Self {
            edu_account_gaia_id: gaia_id,
            edu_coexistence_tos_version: version.to_string(),
        }
    }
}

/// `IsConsentVersionLessThan`: compares two versions as unsigned numbers.
/// Returns `false` if either version is not a number.
pub fn is_consent_version_less_than(lhs_version: &str, rhs_version: &str) -> bool {
    let Some(lhs) = string_to_int::<u64>(lhs_version) else {
        return false;
    };
    let Some(rhs) = string_to_int::<u64>(rhs_version) else {
        return false;
    };
    lhs < rhs
}

/// `UpdateAcceptedToSVersionPref`: sets the accepted version of one account.
pub fn update_accepted_to_s_version_pref(prefs: &PrefService, user_consent_info: &UserConsentInfo) {
    let mut update = ScopedDictPrefUpdate::new(prefs, K_EDU_COEXISTENCE_TOS_ACCEPTED_VERSION);
    let key = user_consent_info.edu_account_gaia_id.to_string();
    let version = user_consent_info.edu_coexistence_tos_version.clone();
    update.get(|dict| {
        set_by_dotted_path(dict, &key, Value::String(version));
    });
}

/// `SetUserConsentInfoList`: replaces the whole dictionary with `list`.
pub fn set_user_consent_info_list(prefs: &PrefService, user_consent_info_list: &[UserConsentInfo]) {
    let mut list_value = Dict::new();
    for info in user_consent_info_list {
        set_by_dotted_path(
            &mut list_value,
            &info.edu_account_gaia_id.to_string(),
            Value::String(info.edu_coexistence_tos_version.clone()),
        );
    }
    prefs.set_dict(K_EDU_COEXISTENCE_TOS_ACCEPTED_VERSION, list_value);
}

/// `GetUserConsentInfoList`: one entry for each account in the dictionary, in
/// key order. An entry that is not a string is read as an empty version.
/// C++ `GetStr()` would fail its check there.
pub fn get_user_consent_info_list(prefs: &PrefService) -> Vec<UserConsentInfo> {
    let dict = prefs.get_dict(K_EDU_COEXISTENCE_TOS_ACCEPTED_VERSION);
    dict.iter()
        .map(|(key, value)| {
            UserConsentInfo::new(GaiaId::new(key.clone()), value.as_str().unwrap_or(""))
        })
        .collect()
}

/// `GetAcceptedToSVersion`: the accepted version of `secondary_edu_gaia_id`, or
/// the empty string if there is none. The key is looked up as it is, with no
/// dotted-path split.
pub fn get_accepted_to_s_version(prefs: &PrefService, secondary_edu_gaia_id: &GaiaId) -> String {
    let dict = prefs.get_dict(K_EDU_COEXISTENCE_TOS_ACCEPTED_VERSION);
    dict.get(&secondary_edu_gaia_id.to_string())
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::{Dict, Value};
    use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType};
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;
    use std::rc::Rc;

    fn make_service() -> Rc<PrefService> {
        let registry = Rc::new(PrefRegistry::new());
        registry.register_preference(
            K_EDU_COEXISTENCE_TOS_ACCEPTED_VERSION,
            Value::Dict(Dict::new()),
            0,
            RegisteredPrefType::Other,
        );
        let mut factory = PrefServiceFactory::default();
        // The file is never read or written: the task queue never runs.
        factory.set_user_prefs_file(
            std::env::temp_dir()
                .join("missing-prefs-directory-for-tests")
                .join("prefs.json"),
            chromium_base::task::TaskQueue::default(),
        );
        factory.create(registry)
    }

    #[test]
    fn version_comparison_uses_unsigned_numbers() {
        assert!(is_consent_version_less_than("1", "2"));
        assert!(!is_consent_version_less_than("2", "2"));
        assert!(!is_consent_version_less_than("10", "9"));
        assert!(is_consent_version_less_than("+1", "2"));
        assert!(!is_consent_version_less_than(" 1", "2"));
        assert!(!is_consent_version_less_than("x", "2"));
        assert!(!is_consent_version_less_than("1", ""));
    }

    #[test]
    fn accepted_version_round_trip() {
        let service = make_service();
        let gaia = GaiaId::new("1234567890".to_string());
        assert_eq!(get_accepted_to_s_version(&service, &gaia), "");
        update_accepted_to_s_version_pref(
            &service,
            &UserConsentInfo::new(gaia.clone(), K_MIN_TOS_VERSION_NUMBER),
        );
        assert_eq!(
            get_accepted_to_s_version(&service, &gaia),
            K_MIN_TOS_VERSION_NUMBER
        );
    }

    #[test]
    fn set_and_get_the_list() {
        let service = make_service();
        let list = vec![
            UserConsentInfo::new(GaiaId::new("1".to_string()), "10"),
            UserConsentInfo::new(GaiaId::new("2".to_string()), "20"),
        ];
        set_user_consent_info_list(&service, &list);
        assert_eq!(get_user_consent_info_list(&service), list);
    }
}
