// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/signin/public/identity_manager/account_capabilities.{h,cc}`.
//!
//! The capabilities of an account, as the server reports them, and the
//! overrides that a client sets on top. Each capability is a [`Tribool`]:
//! unknown, true or false. A capability that the server did not send is
//! unknown.
//!
//! The accessors are the ones of the Linux and ChromeOS builds. The accessors
//! that exist only for iOS or Android are not here, see "Not ported" in the
//! crate documentation.

use std::collections::BTreeMap;

use components_signin_s1::account_capabilities_constants as names;
use components_signin_s1::account_capabilities_list::ACCOUNT_CAPABILITY_LIST;
use components_signin_s1::tribool::{tribool_from_bool, Tribool};

/// The capabilities of one account: `AccountCapabilities`.
///
/// `capabilities_map` holds the values that the server sent, and
/// `capabilities_overrides` the values that a client set. An override wins over
/// the server value in every accessor.
#[derive(Clone, Debug, Default)]
pub struct AccountCapabilities {
    /// The server values, by capability name (`capabilities_map_`).
    capabilities_map: BTreeMap<String, bool>,
    /// The overrides, by capability name (`capabilities_overrides_`).
    capabilities_overrides: BTreeMap<String, Tribool>,
}

impl PartialEq for AccountCapabilities {
    /// Two capabilities are equal when they have the same fetched values for
    /// every supported name, and the same overrides. The fetched map itself is
    /// not compared, so a value that is not supported does not count.
    fn eq(&self, other: &Self) -> bool {
        for name in supported_account_capability_names() {
            if self.get_fetched_capability_by_name(name)
                != other.get_fetched_capability_by_name(name)
            {
                return false;
            }
        }
        self.capabilities_overrides == other.capabilities_overrides
    }
}

impl Eq for AccountCapabilities {}

/// `AccountCapabilities::AccountCapabilities(base::flat_map<std::string, bool>)`:
/// the capabilities with the given server values and no overrides.
impl From<BTreeMap<String, bool>> for AccountCapabilities {
    fn from(capabilities: BTreeMap<String, bool>) -> Self {
        Self {
            capabilities_map: capabilities,
            capabilities_overrides: BTreeMap::new(),
        }
    }
}

/// `AccountCapabilities::GetSupportedAccountCapabilityNames`: the names of the
/// capabilities that Chrome supports, in the order of the list.
pub fn supported_account_capability_names() -> Vec<&'static str> {
    ACCOUNT_CAPABILITY_LIST
        .iter()
        .map(|entry| entry.2)
        .collect()
}

/// `AccountCapabilities::GetCapabilityDisplayName`: the C++ label of the
/// capability with the given name.
///
/// # Panics
///
/// Panics if `name` is not a supported capability. The C++ code does
/// `NOTREACHED()` there.
pub fn capability_display_name(name: &str) -> String {
    for (cpp_label, _java_label, value) in ACCOUNT_CAPABILITY_LIST {
        if name == *value {
            return (*cpp_label).to_string();
        }
    }
    panic!("Unknown capability: {name}");
}

impl AccountCapabilities {
    /// `AccountCapabilities()`: nothing is known.
    pub fn new() -> Self {
        Self::default()
    }

    /// `AreAnyCapabilitiesKnown`: whether at least one capability is not
    /// unknown.
    pub fn are_any_capabilities_known(&self) -> bool {
        supported_account_capability_names()
            .into_iter()
            .any(|name| self.get_capability_by_name(name) != Tribool::Unknown)
    }

    /// `AreAllCapabilitiesKnown`: whether no supported capability is unknown.
    pub fn are_all_capabilities_known(&self) -> bool {
        supported_account_capability_names()
            .into_iter()
            .all(|name| self.get_capability_by_name(name) != Tribool::Unknown)
    }

    /// `UpdateWith`: copies the known server values and the overrides of
    /// `other` into `self`. A value that is unknown in `other` does not replace
    /// a known one. Returns whether anything changed.
    pub fn update_with(&mut self, other: &AccountCapabilities) -> bool {
        let mut modified = false;
        for name in supported_account_capability_names() {
            let other_capability = other.get_fetched_capability_by_name(name);
            let current_capability = self.get_fetched_capability_by_name(name);
            if other_capability != Tribool::Unknown && other_capability != current_capability {
                self.capabilities_map
                    .insert(name.to_string(), other_capability == Tribool::True);
                modified = true;
            }
        }
        for (name, value) in &other.capabilities_overrides {
            if self.capabilities_overrides.get(name) != Some(value) {
                self.capabilities_overrides.insert(name.clone(), *value);
                modified = true;
            }
        }
        modified
    }

    /// `SetCapabilityOverride`: sets the override of `name` to `value`. `None`
    /// removes the override.
    pub fn set_capability_override(&mut self, name: &str, value: Option<Tribool>) {
        match value {
            Some(value) => {
                self.capabilities_overrides.insert(name.to_string(), value);
            }
            None => {
                self.capabilities_overrides.remove(name);
            }
        }
    }

    /// `GetCapabilityOverrides`.
    pub fn get_capability_overrides(&self) -> &BTreeMap<String, Tribool> {
        &self.capabilities_overrides
    }

    /// `GetCapabilityByName`: the override of `name` if there is one, else the
    /// server value.
    pub fn get_capability_by_name(&self, name: &str) -> Tribool {
        if let Some(value) = self.capabilities_overrides.get(name) {
            return *value;
        }
        self.get_fetched_capability_by_name(name)
    }

    /// `GetFetchedCapabilityByName`: the server value of `name`, without the
    /// overrides.
    pub fn get_fetched_capability_by_name(&self, name: &str) -> Tribool {
        match self.capabilities_map.get(name) {
            None => Tribool::Unknown,
            Some(value) => tribool_from_bool(*value),
        }
    }

    /// `AccountCapabilities::can_fetch_family_member_info`.
    pub fn can_fetch_family_member_info(&self) -> Tribool {
        self.get_capability_by_name(names::CAN_FETCH_FAMILY_MEMBER_INFO_CAPABILITY_NAME)
    }

    /// `AccountCapabilities::can_have_email_address_displayed`.
    pub fn can_have_email_address_displayed(&self) -> Tribool {
        self.get_capability_by_name(names::CAN_HAVE_EMAIL_ADDRESS_DISPLAYED_CAPABILITY_NAME)
    }

    /// `AccountCapabilities::can_make_chrome_search_engine_choice_screen_choice`.
    pub fn can_make_chrome_search_engine_choice_screen_choice(&self) -> Tribool {
        self.get_capability_by_name(names::CAN_MAKE_CHROME_SEARCH_ENGINE_CHOICE_SCREEN_CHOICE)
    }

    /// `AccountCapabilities::can_override_account_info`.
    pub fn can_override_account_info(&self) -> Tribool {
        self.get_capability_by_name(names::CAN_OVERRIDE_ACCOUNT_INFO_CAPABILITY_NAME)
    }

    /// `AccountCapabilities::can_show_history_sync_opt_ins_without_minor_mode_restrictions`.
    pub fn can_show_history_sync_opt_ins_without_minor_mode_restrictions(&self) -> Tribool {
        self.get_capability_by_name(
            names::CAN_SHOW_HISTORY_SYNC_OPT_INS_WITHOUT_MINOR_MODE_RESTRICTIONS_CAPABILITY_NAME,
        )
    }

    /// `AccountCapabilities::can_submit_feedback`.
    pub fn can_submit_feedback(&self) -> Tribool {
        self.get_capability_by_name(names::CAN_SUBMIT_FEEDBACK_IN_CHROME_CAPABILITY_NAME)
    }

    /// `AccountCapabilities::can_toggle_auto_updates` (ChromeOS).
    pub fn can_toggle_auto_updates(&self) -> Tribool {
        self.get_capability_by_name(names::CAN_TOGGLE_AUTO_UPDATES_NAME)
    }

    /// `AccountCapabilities::can_use_chromeos_generative_ai` (ChromeOS).
    pub fn can_use_chromeos_generative_ai(&self) -> Tribool {
        self.get_capability_by_name(names::CAN_USE_CHROME_OS_GENERATIVE_AI)
    }

    /// `AccountCapabilities::can_use_devtools_generative_ai_features`.
    pub fn can_use_devtools_generative_ai_features(&self) -> Tribool {
        self.get_capability_by_name(names::CAN_USE_DEV_TOOLS_GENERATIVE_AI_FEATURES_CAPABILITY_NAME)
    }

    /// `AccountCapabilities::can_use_edu_features`.
    pub fn can_use_edu_features(&self) -> Tribool {
        self.get_capability_by_name(names::CAN_USE_EDU_FEATURES_CAPABILITY_NAME)
    }

    /// `AccountCapabilities::can_use_gemini_in_chrome`. The iOS branch, which
    /// tries a contextual capability first, is not ported.
    pub fn can_use_gemini_in_chrome(&self) -> Tribool {
        self.get_capability_by_name(names::CAN_USE_GEMINI_IN_CHROME_CAPABILITY_NAME)
    }

    /// `AccountCapabilities::can_use_generative_ai_in_recorder_app` (ChromeOS).
    pub fn can_use_generative_ai_in_recorder_app(&self) -> Tribool {
        self.get_capability_by_name(names::CAN_USE_GENERATIVE_AI_IN_RECORDER_APP)
    }

    /// `AccountCapabilities::can_use_generative_ai_photo_editing` (ChromeOS).
    pub fn can_use_generative_ai_photo_editing(&self) -> Tribool {
        self.get_capability_by_name(names::CAN_USE_GENERATIVE_AI_PHOTO_EDITING)
    }

    /// `AccountCapabilities::can_use_manta_service`.
    pub fn can_use_manta_service(&self) -> Tribool {
        self.get_capability_by_name(names::CAN_USE_MANTA_SERVICE_NAME)
    }

    /// `AccountCapabilities::can_use_model_execution_features`. The iOS branch,
    /// which tries a contextual capability first, is not ported.
    pub fn can_use_model_execution_features(&self) -> Tribool {
        self.get_capability_by_name(names::CAN_USE_MODEL_EXECUTION_FEATURES_NAME)
    }

    /// `AccountCapabilities::can_use_speaker_label_in_recorder_app`.
    pub fn can_use_speaker_label_in_recorder_app(&self) -> Tribool {
        self.get_capability_by_name(names::CAN_USE_SPEAKER_LABEL_IN_RECORDER_APP)
    }

    /// `AccountCapabilities::is_allowed_for_machine_learning`.
    pub fn is_allowed_for_machine_learning(&self) -> Tribool {
        self.get_capability_by_name(names::IS_ALLOWED_FOR_MACHINE_LEARNING_CAPABILITY_NAME)
    }

    /// `AccountCapabilities::is_opted_in_to_parental_supervision`.
    pub fn is_opted_in_to_parental_supervision(&self) -> Tribool {
        self.get_capability_by_name(names::IS_OPTED_IN_TO_PARENTAL_SUPERVISION_CAPABILITY_NAME)
    }

    /// `AccountCapabilities::is_subject_to_account_level_enterprise_policies`.
    pub fn is_subject_to_account_level_enterprise_policies(&self) -> Tribool {
        self.get_capability_by_name(
            names::IS_SUBJECT_TO_ACCOUNT_LEVEL_ENTERPRISE_POLICIES_CAPABILITY_NAME,
        )
    }

    /// `AccountCapabilities::is_subject_to_enterprise_features`.
    pub fn is_subject_to_enterprise_features(&self) -> Tribool {
        self.get_capability_by_name(names::IS_SUBJECT_TO_ENTERPRISE_POLICIES_CAPABILITY_NAME)
    }

    /// `AccountCapabilities::is_subject_to_parental_controls`.
    pub fn is_subject_to_parental_controls(&self) -> Tribool {
        self.get_capability_by_name(names::IS_SUBJECT_TO_PARENTAL_CONTROLS_CAPABILITY_NAME)
    }

    /// `AccountCapabilities::is_subject_to_parental_controls_via_bundle`.
    pub fn is_subject_to_parental_controls_via_bundle(&self) -> Tribool {
        self.get_capability_by_name(
            names::IS_SUBJECT_TO_PARENTAL_CONTROLS_VIA_BUNDLE_CAPABILITY_NAME,
        )
    }

    /// `AccountCapabilities::is_subject_to_universal_opt_out`.
    pub fn is_subject_to_universal_opt_out(&self) -> Tribool {
        self.get_capability_by_name(names::IS_SUBJECT_TO_UNIVERSAL_OPT_OUT_CAPABILITY_NAME)
    }

    /// `AccountCapabilities::is_trusted_vault_passphrase_eligible`.
    pub fn is_trusted_vault_passphrase_eligible(&self) -> Tribool {
        self.get_capability_by_name(names::IS_TRUSTED_VAULT_PASSPHRASE_ELIGIBLE_CAPABILITY_NAME)
    }

    /// `AccountCapabilities::must_show_equally_weighted_buttons_for_private_passes_in_autofill`.
    pub fn must_show_equally_weighted_buttons_for_private_passes_in_autofill(&self) -> Tribool {
        self.get_capability_by_name(
            names::MUST_SHOW_EQUALLY_WEIGHTED_BUTTONS_FOR_PRIVATE_PASSES_IN_AUTOFILL_CAPABILITY_NAME,
        )
    }

    /// `AccountCapabilities::should_be_addressed_in_feminine_grammatical_gender`.
    pub fn should_be_addressed_in_feminine_grammatical_gender(&self) -> Tribool {
        self.get_capability_by_name(names::SHOULD_BE_ADDRESSED_IN_FEMININE_GRAMMATICAL_GENDER)
    }

    /// `AccountCapabilities::should_be_addressed_in_masculine_grammatical_gender`.
    pub fn should_be_addressed_in_masculine_grammatical_gender(&self) -> Tribool {
        self.get_capability_by_name(names::SHOULD_BE_ADDRESSED_IN_MASCULINE_GRAMMATICAL_GENDER)
    }

    /// `AccountCapabilities::should_be_addressed_in_neuter_grammatical_gender`.
    pub fn should_be_addressed_in_neuter_grammatical_gender(&self) -> Tribool {
        self.get_capability_by_name(names::SHOULD_BE_ADDRESSED_IN_NEUTER_GRAMMATICAL_GENDER)
    }

    /// `AccountCapabilities::supports_wallet_private_passes_in_autofill`.
    pub fn supports_wallet_private_passes_in_autofill(&self) -> Tribool {
        self.get_capability_by_name(
            names::SUPPORTS_WALLET_PRIVATE_PASSES_IN_AUTOFILL_CAPABILITY_NAME,
        )
    }

    /// Sets the server value of `name`. Used by the test support, which is the
    /// friend of the C++ class.
    #[cfg(test)]
    pub(crate) fn set_fetched_value(&mut self, name: &str, value: bool) {
        self.capabilities_map.insert(name.to_string(), value);
    }
}
