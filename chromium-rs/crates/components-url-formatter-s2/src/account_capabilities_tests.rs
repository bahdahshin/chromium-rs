// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `account_capabilities_unittest.cc`.
//!
//! The C++ tests set the values with `AccountCapabilitiesTestMutator`, which is
//! in `account_capabilities_test_mutator.cc`. Its setters are [`set_capability`]
//! and [`set_all_supported_capabilities`] here, which write the same map.

use std::collections::BTreeMap;

use components_signin_s1::account_capabilities_constants as names;
use components_signin_s1::tribool::Tribool;

use crate::account_capabilities::{supported_account_capability_names, AccountCapabilities};

/// `AccountCapabilitiesTestMutator::SetCapability`: sets the server value of
/// `name`. It panics on a name that is not supported, as the C++ CHECK does.
fn set_capability(capabilities: &mut AccountCapabilities, name: &str, value: bool) {
    assert!(
        supported_account_capability_names().contains(&name),
        "Invalid capability name: {name}"
    );
    capabilities.set_fetched_value(name, value);
}

/// `AccountCapabilitiesTestMutator::SetAllSupportedCapabilities`.
fn set_all_supported_capabilities(capabilities: &mut AccountCapabilities, value: bool) {
    for name in supported_account_capability_names() {
        capabilities.set_fetched_value(name, value);
    }
}

/// Checks that the accessor is unknown, then true after `set_capability(true)`,
/// then false after `set_capability(false)`. This is the body of each
/// `TEST_F(AccountCapabilitiesTest, <Accessor>)`.
macro_rules! capability_test {
    ($test:ident, $accessor:ident, $name:expr) => {
        #[test]
        fn $test() {
            let mut capabilities = AccountCapabilities::new();
            assert_eq!(capabilities.$accessor(), Tribool::Unknown);
            set_capability(&mut capabilities, $name, true);
            assert_eq!(capabilities.$accessor(), Tribool::True);
            set_capability(&mut capabilities, $name, false);
            assert_eq!(capabilities.$accessor(), Tribool::False);
        }
    };
}

#[test]
fn get_supported_account_capability_names() {
    let names = supported_account_capability_names();
    // One of the existing expected account capabilities.
    assert!(names.contains(&names::CAN_USE_MODEL_EXECUTION_FEATURES_NAME));
}

capability_test!(
    can_fetch_family_member_info,
    can_fetch_family_member_info,
    names::CAN_FETCH_FAMILY_MEMBER_INFO_CAPABILITY_NAME
);

capability_test!(
    can_have_email_address_displayed,
    can_have_email_address_displayed,
    names::CAN_HAVE_EMAIL_ADDRESS_DISPLAYED_CAPABILITY_NAME
);

capability_test!(
    can_make_chrome_search_engine_choice_screen_choice,
    can_make_chrome_search_engine_choice_screen_choice,
    names::CAN_MAKE_CHROME_SEARCH_ENGINE_CHOICE_SCREEN_CHOICE
);

capability_test!(
    can_override_account_info,
    can_override_account_info,
    names::CAN_OVERRIDE_ACCOUNT_INFO_CAPABILITY_NAME
);

capability_test!(
    can_show_history_sync_opt_ins_without_minor_mode_restrictions,
    can_show_history_sync_opt_ins_without_minor_mode_restrictions,
    names::CAN_SHOW_HISTORY_SYNC_OPT_INS_WITHOUT_MINOR_MODE_RESTRICTIONS_CAPABILITY_NAME
);

capability_test!(
    can_submit_feedback,
    can_submit_feedback,
    names::CAN_SUBMIT_FEEDBACK_IN_CHROME_CAPABILITY_NAME
);

capability_test!(
    can_toggle_auto_updates,
    can_toggle_auto_updates,
    names::CAN_TOGGLE_AUTO_UPDATES_NAME
);

capability_test!(
    is_opted_in_to_parental_supervision,
    is_opted_in_to_parental_supervision,
    names::IS_OPTED_IN_TO_PARENTAL_SUPERVISION_CAPABILITY_NAME
);

capability_test!(
    can_use_devtools_generative_ai_features,
    can_use_devtools_generative_ai_features,
    names::CAN_USE_DEV_TOOLS_GENERATIVE_AI_FEATURES_CAPABILITY_NAME
);

capability_test!(
    can_use_edu_features,
    can_use_edu_features,
    names::CAN_USE_EDU_FEATURES_CAPABILITY_NAME
);

capability_test!(
    can_use_manta_service,
    can_use_manta_service,
    names::CAN_USE_MANTA_SERVICE_NAME
);

capability_test!(
    can_use_model_execution_features,
    can_use_model_execution_features,
    names::CAN_USE_MODEL_EXECUTION_FEATURES_NAME
);

capability_test!(
    is_allowed_for_machine_learning,
    is_allowed_for_machine_learning,
    names::IS_ALLOWED_FOR_MACHINE_LEARNING_CAPABILITY_NAME
);

capability_test!(
    is_subject_to_account_level_enterprise_policies,
    is_subject_to_account_level_enterprise_policies,
    names::IS_SUBJECT_TO_ACCOUNT_LEVEL_ENTERPRISE_POLICIES_CAPABILITY_NAME
);

capability_test!(
    is_subject_to_enterprise_features,
    is_subject_to_enterprise_features,
    names::IS_SUBJECT_TO_ENTERPRISE_POLICIES_CAPABILITY_NAME
);

capability_test!(
    is_subject_to_parental_controls,
    is_subject_to_parental_controls,
    names::IS_SUBJECT_TO_PARENTAL_CONTROLS_CAPABILITY_NAME
);

capability_test!(
    is_subject_to_parental_controls_via_bundle,
    is_subject_to_parental_controls_via_bundle,
    names::IS_SUBJECT_TO_PARENTAL_CONTROLS_VIA_BUNDLE_CAPABILITY_NAME
);

capability_test!(
    should_be_addressed_in_feminine_grammatical_gender,
    should_be_addressed_in_feminine_grammatical_gender,
    names::SHOULD_BE_ADDRESSED_IN_FEMININE_GRAMMATICAL_GENDER
);

capability_test!(
    should_be_addressed_in_masculine_grammatical_gender,
    should_be_addressed_in_masculine_grammatical_gender,
    names::SHOULD_BE_ADDRESSED_IN_MASCULINE_GRAMMATICAL_GENDER
);

capability_test!(
    should_be_addressed_in_neuter_grammatical_gender,
    should_be_addressed_in_neuter_grammatical_gender,
    names::SHOULD_BE_ADDRESSED_IN_NEUTER_GRAMMATICAL_GENDER
);

capability_test!(
    can_use_speaker_label_in_recorder_app,
    can_use_speaker_label_in_recorder_app,
    names::CAN_USE_SPEAKER_LABEL_IN_RECORDER_APP
);

capability_test!(
    can_use_generative_ai_in_recorder_app,
    can_use_generative_ai_in_recorder_app,
    names::CAN_USE_GENERATIVE_AI_IN_RECORDER_APP
);

capability_test!(
    can_use_generative_ai_photo_editing,
    can_use_generative_ai_photo_editing,
    names::CAN_USE_GENERATIVE_AI_PHOTO_EDITING
);

capability_test!(
    can_use_chromeos_generative_ai,
    can_use_chromeos_generative_ai,
    names::CAN_USE_CHROME_OS_GENERATIVE_AI
);

capability_test!(
    is_subject_to_universal_opt_out,
    is_subject_to_universal_opt_out,
    names::IS_SUBJECT_TO_UNIVERSAL_OPT_OUT_CAPABILITY_NAME
);

capability_test!(
    is_trusted_vault_passphrase_eligible,
    is_trusted_vault_passphrase_eligible,
    names::IS_TRUSTED_VAULT_PASSPHRASE_ELIGIBLE_CAPABILITY_NAME
);

capability_test!(
    must_show_equally_weighted_buttons_for_private_passes_in_autofill,
    must_show_equally_weighted_buttons_for_private_passes_in_autofill,
    names::MUST_SHOW_EQUALLY_WEIGHTED_BUTTONS_FOR_PRIVATE_PASSES_IN_AUTOFILL_CAPABILITY_NAME
);

capability_test!(
    supports_wallet_private_passes_in_autofill,
    supports_wallet_private_passes_in_autofill,
    names::SUPPORTS_WALLET_PRIVATE_PASSES_IN_AUTOFILL_CAPABILITY_NAME
);

#[test]
fn are_any_capabilities_known_empty() {
    let capabilities = AccountCapabilities::new();
    assert!(!capabilities.are_any_capabilities_known());
}

#[test]
fn are_any_capabilities_known_partially_filled() {
    let mut capabilities = AccountCapabilities::new();
    set_capability(
        &mut capabilities,
        names::CAN_SHOW_HISTORY_SYNC_OPT_INS_WITHOUT_MINOR_MODE_RESTRICTIONS_CAPABILITY_NAME,
        true,
    );
    assert!(capabilities.are_any_capabilities_known());
}

#[test]
fn are_all_capabilities_known_empty() {
    let capabilities = AccountCapabilities::new();
    assert!(!capabilities.are_all_capabilities_known());
}

#[test]
fn are_all_capabilities_known_partially_filled() {
    let mut capabilities = AccountCapabilities::new();
    set_capability(
        &mut capabilities,
        names::CAN_SHOW_HISTORY_SYNC_OPT_INS_WITHOUT_MINOR_MODE_RESTRICTIONS_CAPABILITY_NAME,
        true,
    );
    assert!(!capabilities.are_all_capabilities_known());
}

#[test]
fn are_all_capabilities_known_filled() {
    let mut capabilities = AccountCapabilities::new();
    set_all_supported_capabilities(&mut capabilities, true);
    assert!(capabilities.are_all_capabilities_known());
}

#[test]
fn update_with_unknown_to_known() {
    let mut capabilities = AccountCapabilities::new();
    let mut other = AccountCapabilities::new();
    set_capability(
        &mut other,
        names::CAN_SHOW_HISTORY_SYNC_OPT_INS_WITHOUT_MINOR_MODE_RESTRICTIONS_CAPABILITY_NAME,
        true,
    );
    assert!(capabilities.update_with(&other));
    assert_eq!(
        capabilities.can_show_history_sync_opt_ins_without_minor_mode_restrictions(),
        Tribool::True
    );
}

#[test]
fn update_with_known_to_unknown() {
    let mut capabilities = AccountCapabilities::new();
    set_capability(
        &mut capabilities,
        names::CAN_SHOW_HISTORY_SYNC_OPT_INS_WITHOUT_MINOR_MODE_RESTRICTIONS_CAPABILITY_NAME,
        true,
    );
    let other = AccountCapabilities::new();
    assert!(!capabilities.update_with(&other));
    assert_eq!(
        capabilities.can_show_history_sync_opt_ins_without_minor_mode_restrictions(),
        Tribool::True
    );
}

#[test]
fn update_with_overwrite_known() {
    let mut capabilities = AccountCapabilities::new();
    set_capability(
        &mut capabilities,
        names::CAN_SHOW_HISTORY_SYNC_OPT_INS_WITHOUT_MINOR_MODE_RESTRICTIONS_CAPABILITY_NAME,
        true,
    );
    let mut other = AccountCapabilities::new();
    set_capability(
        &mut other,
        names::CAN_SHOW_HISTORY_SYNC_OPT_INS_WITHOUT_MINOR_MODE_RESTRICTIONS_CAPABILITY_NAME,
        false,
    );
    assert!(capabilities.update_with(&other));
    assert_eq!(
        capabilities.can_show_history_sync_opt_ins_without_minor_mode_restrictions(),
        Tribool::False
    );
}

#[test]
fn equality() {
    let mut capabilities_1 = AccountCapabilities::new();
    let mut capabilities_2 = AccountCapabilities::new();
    assert_eq!(capabilities_1, capabilities_2);

    set_capability(
        &mut capabilities_1,
        names::CAN_FETCH_FAMILY_MEMBER_INFO_CAPABILITY_NAME,
        true,
    );
    // A different fetched capability map.
    assert_ne!(capabilities_1, capabilities_2);

    set_capability(
        &mut capabilities_2,
        names::CAN_FETCH_FAMILY_MEMBER_INFO_CAPABILITY_NAME,
        true,
    );
    // Identical fetched capabilities.
    assert_eq!(capabilities_1, capabilities_2);

    // An override in one but not in the other.
    let history =
        names::CAN_SHOW_HISTORY_SYNC_OPT_INS_WITHOUT_MINOR_MODE_RESTRICTIONS_CAPABILITY_NAME;
    capabilities_1.set_capability_override(history, Some(Tribool::True));
    assert_ne!(capabilities_1, capabilities_2);

    // A different override in the other.
    capabilities_2.set_capability_override(history, Some(Tribool::False));
    assert_ne!(capabilities_1, capabilities_2);

    // The identical override in the other.
    capabilities_2.set_capability_override(history, Some(Tribool::True));
    assert_eq!(capabilities_1, capabilities_2);

    // The same effective state, but one has an override and the other has the
    // fetched value: the fetched maps and the overrides differ.
    let mut capabilities_a = AccountCapabilities::new();
    set_capability(
        &mut capabilities_a,
        names::CAN_FETCH_FAMILY_MEMBER_INFO_CAPABILITY_NAME,
        true,
    );
    let mut capabilities_b = AccountCapabilities::new();
    capabilities_b.set_capability_override(
        names::CAN_FETCH_FAMILY_MEMBER_INFO_CAPABILITY_NAME,
        Some(Tribool::True),
    );
    assert_ne!(capabilities_a, capabilities_b);
}

#[test]
fn capability_overrides() {
    let mut capabilities = AccountCapabilities::new();
    assert!(capabilities.get_capability_overrides().is_empty());

    let history =
        names::CAN_SHOW_HISTORY_SYNC_OPT_INS_WITHOUT_MINOR_MODE_RESTRICTIONS_CAPABILITY_NAME;
    capabilities.set_capability_override(history, Some(Tribool::True));
    capabilities.set_capability_override(
        names::CAN_FETCH_FAMILY_MEMBER_INFO_CAPABILITY_NAME,
        Some(Tribool::False),
    );

    // The overrides are returned by GetCapabilityOverrides().
    let expected_overrides: BTreeMap<String, Tribool> = BTreeMap::from([
        (history.to_string(), Tribool::True),
        (
            names::CAN_FETCH_FAMILY_MEMBER_INFO_CAPABILITY_NAME.to_string(),
            Tribool::False,
        ),
    ]);
    assert_eq!(capabilities.get_capability_overrides(), &expected_overrides);

    // Reading the capability returns the overridden value.
    assert_eq!(
        capabilities.can_show_history_sync_opt_ins_without_minor_mode_restrictions(),
        Tribool::True
    );
    assert_eq!(capabilities.can_fetch_family_member_info(), Tribool::False);

    // Clear the override.
    capabilities.set_capability_override(history, None);
    let expected_overrides: BTreeMap<String, Tribool> = BTreeMap::from([(
        names::CAN_FETCH_FAMILY_MEMBER_INFO_CAPABILITY_NAME.to_string(),
        Tribool::False,
    )]);
    assert_eq!(capabilities.get_capability_overrides(), &expected_overrides);

    // Reading the capability returns the value that is not overridden.
    assert_eq!(
        capabilities.can_show_history_sync_opt_ins_without_minor_mode_restrictions(),
        Tribool::Unknown
    );
    assert_eq!(capabilities.can_fetch_family_member_info(), Tribool::False);
}

#[test]
fn capability_overrides_precedence() {
    let mut capabilities = AccountCapabilities::new();
    // 1. An override is set.
    capabilities.set_capability_override(
        names::CAN_FETCH_FAMILY_MEMBER_INFO_CAPABILITY_NAME,
        Some(Tribool::True),
    );
    // 2. The server sends a different value for the same capability.
    set_capability(
        &mut capabilities,
        names::CAN_FETCH_FAMILY_MEMBER_INFO_CAPABILITY_NAME,
        false,
    );
    // 3. The overridden value is still the one that is read.
    assert_eq!(capabilities.can_fetch_family_member_info(), Tribool::True);
}

#[test]
fn capability_display_name_is_the_cpp_label() {
    assert_eq!(
        crate::account_capabilities::capability_display_name(
            names::CAN_USE_MODEL_EXECUTION_FEATURES_NAME
        ),
        "kCanUseModelExecutionFeaturesName"
    );
}

#[test]
#[should_panic(expected = "Unknown capability")]
fn capability_display_name_unknown_panics() {
    let _ = crate::account_capabilities::capability_display_name("accountcapabilities/none");
}

#[test]
#[should_panic(expected = "Invalid capability name")]
fn set_capability_unknown_name_panics() {
    let mut capabilities = AccountCapabilities::new();
    set_capability(&mut capabilities, "accountcapabilities/none", true);
}
