// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/autofill_prefs.h` and `.cc`.
//!
//! The C++ functions take a `PrefService*`, and some of them read feature
//! flags from the global `base::FeatureList`. Here the feature flags are passed
//! in as a [`FeatureList`], and the histograms as [`Histograms`].
//!
//! The Android-only preferences and functions are not here. On Linux they are
//! either not registered, or their functions do nothing and return `false`, as
//! the C++ does. Those functions are kept, with the same results.
//!
//! Where the C++ names Chrome OS in a condition, the `chromeos` feature of this
//! crate selects the Chrome OS side. Without the feature the Linux side is
//! built, and the preferences of the Chrome OS side are not registered.

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::Time;
use chromium_base::value::{Dict, Value};
use components_autofill_s1::autofill_features::AUTOFILL_AI_REAUTH_REQUIRED;
use components_autofill_s3::autofill_payments_features::{
    AUTOFILL_ENABLE_AI_BASED_AMOUNT_EXTRACTION, AUTOFILL_ENABLE_OFFERS_AND_LOYALTY_CARDS_SETTINGS,
};
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType};
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_registry_syncable::{
    PrefRegistrySyncable, SYNCABLE_PREF, SYNCABLE_PRIORITY_PREF,
};
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::ScopedDictPrefUpdate;
use components_prefs_s2::value_conv::{time_to_value, value_to_time};

pub const AUTOFILL_ENABLED_DEPRECATED: &str = "autofill.enabled";
pub const AUTOFILL_ABLATION_SEED_PREF: &str = "autofill.ablation_seed";
pub const AUTOFILL_AI_IDENTITY_ENTITIES_ENABLED: &str =
    "autofill.autofill_ai.identity_entities_enabled";
pub const AUTOFILL_AI_SHOPPING_ENTITIES_ENABLED: &str =
    "autofill.autofill_ai.shopping_entities_enabled";
pub const AUTOFILL_AI_OPT_IN_STATUS: &str = "autofill.autofill_ai.opt_in_status";
pub const AUTOFILL_AI_PRIVATE_INFERENCE_NOTICE_ACKNOWLEDGED_TIMESTAMP: &str =
    "autofill.autofill_ai.private_inference_notice_acknowledged_timestamp";
pub const AUTOFILL_AI_PRIVATE_INFERENCE_NOTICE_SHOWN_TIMESTAMP: &str =
    "autofill.autofill_ai.private_inference_notice_shown_timestamp";
pub const AUTOFILL_AI_PRIVATE_INFERENCE_OPT_IN_STATUS: &str =
    "autofill.autofill_ai.private_inference_opt_in_status";
pub const AUTOFILL_AI_REAUTH_BEFORE_VIEWING_SENSITIVE_DATA: &str =
    "autofill.autofill_ai.reauth_before_viewing_sensitive_data";
pub const AUTOFILL_AI_LAST_VERSION_DEDUPED: &str = "autofill.ai_last_version_deduped";
pub const AUTOFILL_AI_TRAVEL_ENTITIES_ENABLED: &str =
    "autofill.autofill_ai.travel_entities_enabled";
pub const AUTOFILL_BNPL_ENABLED: &str = "autofill.bnpl_enabled";
pub const AUTOFILL_HAS_SEEN_BNPL: &str = "autofill.has_seen_bnpl";
pub const AUTOFILL_AMOUNT_EXTRACTION_AI_TERMS_SEEN: &str =
    "autofill.amount_extraction_ai_terms_seen";
pub const AUTOFILL_CREDIT_CARD_ENABLED: &str = "autofill.credit_card_enabled";
pub const AUTOFILL_OFFERS_AND_LOYALTY_CARDS_ENABLED: &str =
    "autofill.offers_and_loyalty_cards_enabled";
pub const AUTOFILL_OFFERS_AND_LOYALTY_CARDS_MIGRATED: &str =
    "autofill.offers_and_loyalty_cards_migrated";
pub const AUTOFILL_CREDIT_CARD_FIDO_AUTH_ENABLED: &str = "autofill.credit_card_fido_auth_enabled";
pub const AUTOFILL_EMAIL_VERIFICATION_ENABLED: &str = "autofill.email_verification_enabled";
pub const AUTOFILL_EMAIL_VERIFICATION_STATE: &str = "autofill.email_verification_state";
pub const AUTOFILL_HAS_SEEN_IBAN: &str = "autofill.has_seen_iban";
pub const AUTOFILL_LAST_VERSION_DEDUPED: &str = "autofill.last_version_deduped";
pub const AUTOFILL_GMAIL_OTP_FILLING_ENABLED: &str = "autofill.gmail_otp_filling.enabled";
pub const AUTOFILL_GMAIL_OTP_FILLING_ACTIVATION_DISMISSAL_TIMESTAMP: &str =
    "autofill.gmail_otp_filling.activation_dismissal_timestamp";
pub const AUTOFILL_PAYMENT_CVC_STORAGE: &str = "autofill.payment_cvc_storage";
pub const AUTOFILL_PAYMENT_CARD_BENEFITS: &str = "autofill.payment_card_benefits";
pub const AUTOFILL_PROFILE_ENABLED: &str = "autofill.profile_enabled";
pub const AUTOFILL_SYNC_TRANSPORT_OPT_IN: &str = "autofill.sync_transport_opt_ins";
pub const AUTOFILL_TYPES_BLOCKED: &str = "autofill.types_blocked";
pub const AUTOFILL_BLOCKED_TYPES_ALL_VALUE: &str = "all";
pub const AUTOFILL_BLOCKED_TYPES_URL_PATTERN_KEY: &str = "url_pattern";
pub const AUTOFILL_BLOCKED_TYPES_BLOCKED_TYPES_KEY: &str = "blocked_types";
pub const AUTOFILL_BLOCKED_TYPES_CONTACT_INFO_VALUE: &str = "contact_info";
pub const AUTOFILL_BLOCKED_TYPES_PAYMENTS_VALUE: &str = "payments";
pub const AUTOFILL_BLOCKED_TYPES_IDENTITY_DOCS_VALUE: &str = "identity_docs";
pub const AUTOFILL_BLOCKED_TYPES_TRAVEL_VALUE: &str = "travel";
pub const AUTOFILL_BLOCKED_TYPES_SHOPPING_VALUE: &str = "shopping";
pub const AUTOFILL_BLOCKED_TYPES_DEALS_AND_REWARDS_VALUE: &str = "deals_and_rewards";
pub const AUTOFILL_STATES_DATA_DIR: &str = "autofill.states_data_dir";
pub const AUTOFILL_UPLOAD_ENCODING_SEED: &str = "autofill.upload_encoding_seed";
pub const AUTOFILL_VOTE_UPLOAD_EVENTS: &str = "autofill.upload_events";
pub const AUTOFILL_VOTE_SECONDARY_FORM_SIGNATURE_UPLOAD_EVENTS: &str =
    "autofill.secondary_form_signature_upload_events";
pub const AUTOFILL_METADATA_UPLOAD_EVENTS: &str = "autofill.metadata_upload_events";
pub const AUTOFILL_UPLOAD_EVENTS_LAST_RESET_TIMESTAMP: &str =
    "autofill.upload_events_last_reset_timestamp";
pub const AUTOFILL_NAME_AND_EMAIL_PROFILE_SIGNATURE: &str =
    "autofill.name_and_email_profile_signature";
pub const AUTOFILL_NAME_AND_EMAIL_PROFILE_SIGNATURE_V2: &str =
    "autofill.name_and_email_profile_signature_v2";
pub const AUTOFILL_NAME_AND_EMAIL_PROFILE_NOT_SELECTED_COUNTER: &str =
    "autofill.name_and_email_profile_not_selected_counter";
pub const AUTOFILL_WAS_NAME_AND_EMAIL_PROFILE_USED: &str =
    "autofill.was_name_and_email_profile_used";
pub const AUTOCOMPLETE_LAST_VERSION_RETENTION_POLICY: &str =
    "autocomplete.retention_policy_last_version";
pub const AUTOFILL_PAYMENT_METHODS_MANDATORY_REAUTH: &str =
    "autofill.payment_methods_mandatory_reauth";
pub const AUTOFILL_PAYMENT_METHODS_MANDATORY_REAUTH_PROMO_SHOWN_COUNTER: &str =
    "autofill.payment_methods_mandatory_reauth_promo_counter";
pub const MAX_VALUE_FOR_MANDATORY_REAUTH_PROMO_SHOWN_COUNTER: i32 = 2;
pub const AUTOFILL_HOME_METADATA: &str = "autofill.home_metadata";
pub const AUTOFILL_WORK_METADATA: &str = "autofill.work_metadata";
pub const AUTOFILL_SILENT_UPDATES_TO_HOME_ADDRESS: &str = "autofill.silent_updates.home";
pub const AUTOFILL_SILENT_UPDATES_TO_WORK_ADDRESS: &str = "autofill.silent_updates.work";
pub const AUTOFILL_AUTOCOMPLETE_LABEL_SENSITIVE_MIGRATION_GENERATION: &str =
    "autofill.autocomplete.label_sensitive_migration_generation";
pub const AUTOFILL_WALLET_REMINDER_NOTICE_SHOWN: &str = "autofill.wallet_reminder_notice_shown";

/// `sync_transport_opt_in::Flags`.
pub mod sync_transport_opt_in {
    /// `kWallet`.
    pub const WALLET: u32 = 1 << 0;
}

/// The histogram of a change of the address setting.
const AUTOFILL_ADDRESS_IS_ENABLED_CHANGE: &str = "Autofill.Address.IsEnabled.Change";

/// `kAutofillRanExtraDeduplication`, in the C++ anonymous namespace.
const AUTOFILL_RAN_EXTRA_DEDUPLICATION: &str = "autofill.ran_extra_deduplication";
/// `kAutofillAiSyncedOptInStatusDeprecated`, in the C++ anonymous namespace.
const AUTOFILL_AI_SYNCED_OPT_IN_STATUS_DEPRECATED: &str =
    "autofill.autofill_ai.synced_opt_in_status";

/// The registration functions of `user_prefs::PrefRegistrySyncable` that
/// [`register_profile_prefs`] calls. The C++ takes the syncable registry. Here
/// the same functions are also implemented for [`PrefRegistry`], which is the
/// registry that a `PrefService` is built on, so that a service can be made in
/// tests.
pub trait ProfilePrefRegistry {
    /// `RegisterBooleanPref`.
    fn register_boolean_pref(&self, path: &str, default_value: bool, flags: u32);
    /// `RegisterIntegerPref`.
    fn register_integer_pref(&self, path: &str, default_value: i32, flags: u32);
    /// `RegisterStringPref`.
    fn register_string_pref(&self, path: &str, default_value: &str, flags: u32);
    /// `RegisterTimePref`.
    fn register_time_pref(&self, path: &str, default_value: Time, flags: u32);
    /// `RegisterDictionaryPref`, with an empty default.
    fn register_dictionary_pref(&self, path: &str, flags: u32);
    /// `RegisterListPref`, with an empty default.
    fn register_list_pref(&self, path: &str, flags: u32);
}

impl ProfilePrefRegistry for PrefRegistrySimple {
    fn register_boolean_pref(&self, path: &str, default_value: bool, flags: u32) {
        PrefRegistrySimple::register_boolean_pref(self, path, default_value, flags);
    }

    fn register_integer_pref(&self, path: &str, default_value: i32, flags: u32) {
        PrefRegistrySimple::register_integer_pref(self, path, default_value, flags);
    }

    fn register_string_pref(&self, path: &str, default_value: &str, flags: u32) {
        PrefRegistrySimple::register_string_pref(self, path, default_value, flags);
    }

    fn register_time_pref(&self, path: &str, default_value: Time, flags: u32) {
        PrefRegistrySimple::register_time_pref(self, path, default_value, flags);
    }

    fn register_dictionary_pref(&self, path: &str, flags: u32) {
        PrefRegistrySimple::register_dictionary_pref(self, path, flags);
    }

    fn register_list_pref(&self, path: &str, flags: u32) {
        PrefRegistrySimple::register_list_pref(self, path, flags);
    }
}

impl ProfilePrefRegistry for PrefRegistrySyncable {
    fn register_boolean_pref(&self, path: &str, default_value: bool, flags: u32) {
        let simple: &PrefRegistrySimple = self;
        simple.register_boolean_pref(path, default_value, flags);
    }

    fn register_integer_pref(&self, path: &str, default_value: i32, flags: u32) {
        let simple: &PrefRegistrySimple = self;
        simple.register_integer_pref(path, default_value, flags);
    }

    fn register_string_pref(&self, path: &str, default_value: &str, flags: u32) {
        let simple: &PrefRegistrySimple = self;
        simple.register_string_pref(path, default_value, flags);
    }

    fn register_time_pref(&self, path: &str, default_value: Time, flags: u32) {
        let simple: &PrefRegistrySimple = self;
        simple.register_time_pref(path, default_value, flags);
    }

    fn register_dictionary_pref(&self, path: &str, flags: u32) {
        let simple: &PrefRegistrySimple = self;
        simple.register_dictionary_pref(path, flags);
    }

    fn register_list_pref(&self, path: &str, flags: u32) {
        let simple: &PrefRegistrySimple = self;
        simple.register_list_pref(path, flags);
    }
}

/// The same values and types as the `PrefRegistrySimple` helpers use.
impl ProfilePrefRegistry for PrefRegistry {
    fn register_boolean_pref(&self, path: &str, default_value: bool, flags: u32) {
        self.register_preference(
            path,
            Value::Bool(default_value),
            flags,
            RegisteredPrefType::Other,
        );
    }

    fn register_integer_pref(&self, path: &str, default_value: i32, flags: u32) {
        self.register_preference(
            path,
            Value::Int(default_value),
            flags,
            RegisteredPrefType::Other,
        );
    }

    fn register_string_pref(&self, path: &str, default_value: &str, flags: u32) {
        self.register_preference(
            path,
            Value::String(default_value.to_string()),
            flags,
            RegisteredPrefType::Other,
        );
    }

    fn register_time_pref(&self, path: &str, default_value: Time, flags: u32) {
        let micros = default_value.since_origin().in_micros();
        self.register_preference(
            path,
            Value::String(micros.to_string()),
            flags,
            RegisteredPrefType::Time,
        );
    }

    fn register_dictionary_pref(&self, path: &str, flags: u32) {
        self.register_preference(
            path,
            Value::Dict(Dict::new()),
            flags,
            RegisteredPrefType::Other,
        );
    }

    fn register_list_pref(&self, path: &str, flags: u32) {
        self.register_preference(
            path,
            Value::List(Vec::new()),
            flags,
            RegisteredPrefType::Other,
        );
    }
}

/// Migrates the payments preference to the offers and loyalty cards preference,
/// once. The feature must be enabled.
fn migrate_offers_and_loyalty_cards(prefs: &PrefService, features: &FeatureList) {
    if !features.is_enabled(&AUTOFILL_ENABLE_OFFERS_AND_LOYALTY_CARDS_SETTINGS)
        || prefs.get_boolean(AUTOFILL_OFFERS_AND_LOYALTY_CARDS_MIGRATED)
    {
        return;
    }
    // A preference that is not registered has no user setting and is not user
    // controlled, so the C++ null check is not needed here.
    let credit_card_is_user_controlled = prefs
        .find_preference(AUTOFILL_CREDIT_CARD_ENABLED)
        .is_some_and(|preference| preference.is_user_controlled());
    let offers_has_user_setting = prefs
        .find_preference(AUTOFILL_OFFERS_AND_LOYALTY_CARDS_ENABLED)
        .is_some_and(|preference| preference.has_user_setting());
    if credit_card_is_user_controlled && !offers_has_user_setting {
        prefs.set_boolean(
            AUTOFILL_OFFERS_AND_LOYALTY_CARDS_ENABLED,
            prefs.get_boolean(AUTOFILL_CREDIT_CARD_ENABLED),
        );
    }
    prefs.set_boolean(AUTOFILL_OFFERS_AND_LOYALTY_CARDS_MIGRATED, true);
}

/// `RegisterProfilePrefs`: registers the profile preferences with their
/// defaults and flags, in the same order as the C++.
pub fn register_profile_prefs<R: ProfilePrefRegistry + ?Sized>(registry: &R) {
    registry.register_boolean_pref(AUTOFILL_PROFILE_ENABLED, true, SYNCABLE_PREF);
    registry.register_integer_pref(AUTOFILL_LAST_VERSION_DEDUPED, 0, SYNCABLE_PREF);
    registry.register_boolean_pref(AUTOFILL_AI_IDENTITY_ENTITIES_ENABLED, true, SYNCABLE_PREF);
    registry.register_boolean_pref(AUTOFILL_AI_SHOPPING_ENTITIES_ENABLED, true, SYNCABLE_PREF);
    registry.register_integer_pref(AUTOFILL_AI_LAST_VERSION_DEDUPED, 0, SYNCABLE_PREF);
    registry.register_boolean_pref(
        AUTOFILL_AI_PRIVATE_INFERENCE_OPT_IN_STATUS,
        true,
        SYNCABLE_PREF,
    );
    registry.register_boolean_pref(AUTOFILL_AI_TRAVEL_ENTITIES_ENABLED, true, SYNCABLE_PREF);
    // Registered on Chrome OS only (the `chromeos` feature), as in the C++.
    if cfg!(feature = "chromeos") {
        registry.register_boolean_pref(
            AUTOFILL_AI_REAUTH_BEFORE_VIEWING_SENSITIVE_DATA,
            true,
            SYNCABLE_PREF,
        );
    }
    registry.register_boolean_pref(AUTOFILL_HAS_SEEN_IBAN, false, SYNCABLE_PREF);
    registry.register_boolean_pref(AUTOFILL_CREDIT_CARD_ENABLED, true, SYNCABLE_PREF);
    registry.register_boolean_pref(
        AUTOFILL_OFFERS_AND_LOYALTY_CARDS_ENABLED,
        true,
        SYNCABLE_PREF,
    );
    registry.register_boolean_pref(AUTOFILL_PAYMENT_CVC_STORAGE, true, SYNCABLE_PREF);
    registry.register_boolean_pref(AUTOFILL_PAYMENT_CARD_BENEFITS, true, SYNCABLE_PREF);
    registry.register_boolean_pref(AUTOFILL_GMAIL_OTP_FILLING_ENABLED, false, SYNCABLE_PREF);
    registry.register_time_pref(
        AUTOFILL_GMAIL_OTP_FILLING_ACTIVATION_DISMISSAL_TIMESTAMP,
        Time::default(),
        SYNCABLE_PREF,
    );
    registry.register_string_pref(
        AUTOFILL_NAME_AND_EMAIL_PROFILE_SIGNATURE,
        "",
        SYNCABLE_PRIORITY_PREF,
    );
    registry.register_string_pref(
        AUTOFILL_NAME_AND_EMAIL_PROFILE_SIGNATURE_V2,
        "",
        SYNCABLE_PRIORITY_PREF,
    );
    registry.register_integer_pref(
        AUTOFILL_NAME_AND_EMAIL_PROFILE_NOT_SELECTED_COUNTER,
        0,
        SYNCABLE_PRIORITY_PREF,
    );
    registry.register_boolean_pref(
        AUTOFILL_WAS_NAME_AND_EMAIL_PROFILE_USED,
        false,
        SYNCABLE_PRIORITY_PREF,
    );
    registry.register_dictionary_pref(AUTOFILL_AI_OPT_IN_STATUS, 0);
    registry.register_time_pref(
        AUTOFILL_AI_PRIVATE_INFERENCE_NOTICE_ACKNOWLEDGED_TIMESTAMP,
        Time::default(),
        0,
    );
    registry.register_time_pref(
        AUTOFILL_AI_PRIVATE_INFERENCE_NOTICE_SHOWN_TIMESTAMP,
        Time::default(),
        0,
    );
    registry.register_boolean_pref(AUTOFILL_EMAIL_VERIFICATION_ENABLED, true, 0);
    registry.register_dictionary_pref(AUTOFILL_EMAIL_VERIFICATION_STATE, 0);
    registry.register_boolean_pref(AUTOFILL_CREDIT_CARD_FIDO_AUTH_ENABLED, false, 0);
    registry.register_boolean_pref(AUTOFILL_OFFERS_AND_LOYALTY_CARDS_MIGRATED, false, 0);
    registry.register_integer_pref(AUTOCOMPLETE_LAST_VERSION_RETENTION_POLICY, 0, 0);
    registry.register_string_pref(AUTOFILL_UPLOAD_ENCODING_SEED, "", 0);
    registry.register_dictionary_pref(AUTOFILL_VOTE_UPLOAD_EVENTS, 0);
    registry.register_dictionary_pref(AUTOFILL_VOTE_SECONDARY_FORM_SIGNATURE_UPLOAD_EVENTS, 0);
    registry.register_dictionary_pref(AUTOFILL_METADATA_UPLOAD_EVENTS, 0);
    registry.register_time_pref(
        AUTOFILL_UPLOAD_EVENTS_LAST_RESET_TIMESTAMP,
        Time::default(),
        0,
    );
    registry.register_dictionary_pref(AUTOFILL_SYNC_TRANSPORT_OPT_IN, 0);
    registry.register_list_pref(AUTOFILL_TYPES_BLOCKED, 0);
    // Registered on Chrome OS only (the `chromeos` feature), as in the C++.
    if cfg!(feature = "chromeos") {
        registry.register_boolean_pref(AUTOFILL_PAYMENT_METHODS_MANDATORY_REAUTH, false, 0);
        registry.register_integer_pref(
            AUTOFILL_PAYMENT_METHODS_MANDATORY_REAUTH_PROMO_SHOWN_COUNTER,
            0,
            0,
        );
    }
    registry.register_boolean_pref(AUTOFILL_BNPL_ENABLED, true, SYNCABLE_PREF);
    registry.register_boolean_pref(AUTOFILL_HAS_SEEN_BNPL, false, SYNCABLE_PREF);
    registry.register_boolean_pref(
        AUTOFILL_AMOUNT_EXTRACTION_AI_TERMS_SEEN,
        false,
        SYNCABLE_PREF,
    );
    registry.register_dictionary_pref(AUTOFILL_HOME_METADATA, SYNCABLE_PRIORITY_PREF);
    registry.register_dictionary_pref(AUTOFILL_WORK_METADATA, SYNCABLE_PRIORITY_PREF);
    registry.register_integer_pref(AUTOFILL_SILENT_UPDATES_TO_HOME_ADDRESS, 0, 0);
    registry.register_integer_pref(AUTOFILL_SILENT_UPDATES_TO_WORK_ADDRESS, 0, 0);
    registry.register_integer_pref(
        AUTOFILL_AUTOCOMPLETE_LABEL_SENSITIVE_MIGRATION_GENERATION,
        0,
        0,
    );
    registry.register_boolean_pref(AUTOFILL_WALLET_REMINDER_NOTICE_SHOWN, false, SYNCABLE_PREF);
    registry.register_boolean_pref(AUTOFILL_ENABLED_DEPRECATED, true, 0);
    registry.register_string_pref(AUTOFILL_ABLATION_SEED_PREF, "", 0);
    registry.register_boolean_pref(AUTOFILL_RAN_EXTRA_DEDUPLICATION, false, 0);
    registry.register_boolean_pref(AUTOFILL_AI_SYNCED_OPT_IN_STATUS_DEPRECATED, false, 0);
}

/// `MigrateDeprecatedAutofillPrefs`: clears the deprecated preferences,
/// deduplicates the email verification state, and migrates the offers and
/// loyalty cards preference.
pub fn migrate_deprecated_autofill_prefs(pref_service: &PrefService, features: &FeatureList) {
    pref_service.clear_pref(AUTOFILL_ENABLED_DEPRECATED);
    pref_service.clear_pref(AUTOFILL_RAN_EXTRA_DEDUPLICATION);
    pref_service.clear_pref(AUTOFILL_AI_SYNCED_OPT_IN_STATUS_DEPRECATED);
    deduplicate_email_verification_state(pref_service);
    migrate_offers_and_loyalty_cards(pref_service, features);
}

/// `RegisterLocalStatePrefs`.
pub fn register_local_state_prefs(registry: &PrefRegistrySimple) {
    registry.register_string_pref(AUTOFILL_ABLATION_SEED_PREF, "", 0);
}

/// `IsAutocompleteEnabled`: the same as [`is_autofill_profile_enabled`].
pub fn is_autocomplete_enabled(prefs: &PrefService) -> bool {
    is_autofill_profile_enabled(prefs)
}

/// `IsCreditCardFIDOAuthEnabled`.
pub fn is_credit_card_fido_auth_enabled(prefs: &PrefService) -> bool {
    prefs.get_boolean(AUTOFILL_CREDIT_CARD_FIDO_AUTH_ENABLED)
}

/// `SetCreditCardFIDOAuthEnabled`.
pub fn set_credit_card_fido_auth_enabled(prefs: &PrefService, enabled: bool) {
    prefs.set_boolean(AUTOFILL_CREDIT_CARD_FIDO_AUTH_ENABLED, enabled);
}

/// `IsAutofillPaymentMethodsEnabled`.
pub fn is_autofill_payment_methods_enabled(prefs: &PrefService) -> bool {
    prefs.get_boolean(AUTOFILL_CREDIT_CARD_ENABLED)
}

/// `SetAutofillPaymentMethodsEnabled`.
pub fn set_autofill_payment_methods_enabled(prefs: &PrefService, enabled: bool) {
    prefs.set_boolean(AUTOFILL_CREDIT_CARD_ENABLED, enabled);
}

/// `HasSeenIban`.
pub fn has_seen_iban(prefs: &PrefService) -> bool {
    prefs.get_boolean(AUTOFILL_HAS_SEEN_IBAN)
}

/// `SetAutofillHasSeenIban`.
pub fn set_autofill_has_seen_iban(prefs: &PrefService) {
    prefs.set_boolean(AUTOFILL_HAS_SEEN_IBAN, true);
}

/// `IsAutofillProfileManaged`.
pub fn is_autofill_profile_managed(prefs: &PrefService) -> bool {
    prefs.is_managed_preference(AUTOFILL_PROFILE_ENABLED)
}

/// `IsAutofillCreditCardManaged`.
pub fn is_autofill_credit_card_managed(prefs: &PrefService) -> bool {
    prefs.is_managed_preference(AUTOFILL_CREDIT_CARD_ENABLED)
}

/// `IsAutofillProfileEnabled`.
pub fn is_autofill_profile_enabled(prefs: &PrefService) -> bool {
    prefs.get_boolean(AUTOFILL_PROFILE_ENABLED)
}

/// `SetAutofillProfileEnabled`. A change of the value is recorded in the
/// histogram `Autofill.Address.IsEnabled.Change`, as 0 for opt-in and 1 for
/// opt-out. Setting the same value again records nothing.
pub fn set_autofill_profile_enabled(prefs: &PrefService, histograms: &Histograms, enabled: bool) {
    if prefs.get_boolean(AUTOFILL_PROFILE_ENABLED) == enabled {
        return;
    }
    prefs.set_boolean(AUTOFILL_PROFILE_ENABLED, enabled);
    // `AutofillAddressOptInChange`: kOptIn = 0, kOptOut = 1.
    let sample = if enabled { 0 } else { 1 };
    histograms.record(AUTOFILL_ADDRESS_IS_ENABLED_CHANGE, sample);
}

/// `IsAutofillGmailOtpFillingEnabled`.
pub fn is_autofill_gmail_otp_filling_enabled(prefs: &PrefService) -> bool {
    prefs.get_boolean(AUTOFILL_GMAIL_OTP_FILLING_ENABLED)
}

/// `SetAutofillGmailOtpFillingEnabled`.
pub fn set_autofill_gmail_otp_filling_enabled(prefs: &PrefService, enabled: bool) {
    prefs.set_boolean(AUTOFILL_GMAIL_OTP_FILLING_ENABLED, enabled);
}

/// `GetAutofillGmailOtpFillingActivationDismissalTimestamp`.
pub fn get_autofill_gmail_otp_filling_activation_dismissal_timestamp(prefs: &PrefService) -> Time {
    prefs.get_time(AUTOFILL_GMAIL_OTP_FILLING_ACTIVATION_DISMISSAL_TIMESTAMP)
}

/// `SetAutofillGmailOtpFillingActivationDismissalTimestamp`.
pub fn set_autofill_gmail_otp_filling_activation_dismissal_timestamp(
    prefs: &PrefService,
    time: Time,
) {
    prefs.set_time(
        AUTOFILL_GMAIL_OTP_FILLING_ACTIVATION_DISMISSAL_TIMESTAMP,
        time,
    );
}

/// `ClearAutofillGmailOtpFillingActivationDismissalTimestamp`.
pub fn clear_autofill_gmail_otp_filling_activation_dismissal_timestamp(prefs: &PrefService) {
    prefs.clear_pref(AUTOFILL_GMAIL_OTP_FILLING_ACTIVATION_DISMISSAL_TIMESTAMP);
}

/// `IsAutofillAiReauthBeforeFillingEnabled`. On Chrome OS (the `chromeos`
/// feature) the preference is on and the feature is enabled. On Linux it is
/// always `false`.
pub fn is_autofill_ai_reauth_before_filling_enabled(
    prefs: &PrefService,
    features: &FeatureList,
) -> bool {
    cfg!(feature = "chromeos")
        && prefs.get_boolean(AUTOFILL_AI_REAUTH_BEFORE_VIEWING_SENSITIVE_DATA)
        && features.is_enabled(&AUTOFILL_AI_REAUTH_REQUIRED)
}

/// `SetAutofillAiReauthBeforeFillingEnabled`. Writes the preference on Chrome
/// OS only.
pub fn set_autofill_ai_reauth_before_filling_enabled(prefs: &PrefService, enabled: bool) {
    if cfg!(feature = "chromeos") {
        prefs.set_boolean(AUTOFILL_AI_REAUTH_BEFORE_VIEWING_SENSITIVE_DATA, enabled);
    }
}

/// `IsPaymentMethodsMandatoryReauthEnabled`. On Linux it is always `false`.
pub fn is_payment_methods_mandatory_reauth_enabled(prefs: &PrefService) -> bool {
    cfg!(feature = "chromeos") && prefs.get_boolean(AUTOFILL_PAYMENT_METHODS_MANDATORY_REAUTH)
}

/// `SetPaymentMethodsMandatoryReauthEnabled`. Writes the preference on Chrome
/// OS only. The C++ check that the device is not an automotive one is Android
/// only.
pub fn set_payment_methods_mandatory_reauth_enabled(prefs: &PrefService, enabled: bool) {
    if cfg!(feature = "chromeos") {
        prefs.set_boolean(AUTOFILL_PAYMENT_METHODS_MANDATORY_REAUTH, enabled);
    }
}

/// `IsPaymentMethodsMandatoryReauthSetExplicitly`: the user or the policy has
/// set the preference. Always `false` on Linux.
pub fn is_payment_methods_mandatory_reauth_set_explicitly(prefs: &PrefService) -> bool {
    cfg!(feature = "chromeos")
        && prefs
            .get_user_pref_value(AUTOFILL_PAYMENT_METHODS_MANDATORY_REAUTH)
            .is_some()
}

/// `IsPaymentMethodsMandatoryReauthPromoShownCounterBelowMaxCap`. Always
/// `false` on Linux.
pub fn is_payment_methods_mandatory_reauth_promo_shown_counter_below_max_cap(
    prefs: &PrefService,
) -> bool {
    cfg!(feature = "chromeos")
        && prefs.get_integer(AUTOFILL_PAYMENT_METHODS_MANDATORY_REAUTH_PROMO_SHOWN_COUNTER)
            < MAX_VALUE_FOR_MANDATORY_REAUTH_PROMO_SHOWN_COUNTER
}

/// `IncrementPaymentMethodsMandatoryReauthPromoShownCounter`. The counter stops
/// at the maximum. Does nothing on Linux.
pub fn increment_payment_methods_mandatory_reauth_promo_shown_counter(prefs: &PrefService) {
    if !cfg!(feature = "chromeos") {
        return;
    }
    let counter = prefs.get_integer(AUTOFILL_PAYMENT_METHODS_MANDATORY_REAUTH_PROMO_SHOWN_COUNTER);
    if counter >= MAX_VALUE_FOR_MANDATORY_REAUTH_PROMO_SHOWN_COUNTER {
        return;
    }
    prefs.set_integer(
        AUTOFILL_PAYMENT_METHODS_MANDATORY_REAUTH_PROMO_SHOWN_COUNTER,
        counter + 1,
    );
}

/// `IsPaymentCvcStorageEnabled`.
pub fn is_payment_cvc_storage_enabled(prefs: &PrefService) -> bool {
    prefs.get_boolean(AUTOFILL_PAYMENT_CVC_STORAGE)
}

/// `SetPaymentCvcStorage`.
pub fn set_payment_cvc_storage(prefs: &PrefService, value: bool) {
    prefs.set_boolean(AUTOFILL_PAYMENT_CVC_STORAGE, value);
}

/// `IsPaymentCardBenefitsEnabled`.
pub fn is_payment_card_benefits_enabled(prefs: &PrefService) -> bool {
    prefs.get_boolean(AUTOFILL_PAYMENT_CARD_BENEFITS)
}

/// `SetPaymentCardBenefits`.
pub fn set_payment_card_benefits(prefs: &PrefService, value: bool) {
    prefs.set_boolean(AUTOFILL_PAYMENT_CARD_BENEFITS, value);
}

/// `ClearSyncTransportOptIns`.
pub fn clear_sync_transport_opt_ins(prefs: &PrefService) {
    prefs.set_dict(AUTOFILL_SYNC_TRANSPORT_OPT_IN, Dict::new());
}

/// `ClearEmailVerificationState`: removes the entries whose timestamp is in the
/// range `[delete_begin, delete_end]`. A null `delete_begin`, with a null or
/// maximal `delete_end`, removes the whole state.
pub fn clear_email_verification_state(prefs: &PrefService, delete_begin: &Time, delete_end: &Time) {
    if delete_begin.is_null() && (delete_end.is_null() || *delete_end == Time::MAX) {
        prefs.clear_pref(AUTOFILL_EMAIL_VERIFICATION_STATE);
        return;
    }
    let state = prefs.get_dict(AUTOFILL_EMAIL_VERIFICATION_STATE);
    let keys_to_remove: Vec<String> = state
        .iter()
        .filter_map(|(email, email_data_value)| {
            let Value::Dict(email_dict) = email_data_value else {
                return None;
            };
            let timestamp = email_dict.get("timestamp").and_then(value_to_time)?;
            (timestamp >= *delete_begin && timestamp <= *delete_end).then(|| email.clone())
        })
        .collect();
    if !keys_to_remove.is_empty() {
        let mut update = ScopedDictPrefUpdate::new(prefs, AUTOFILL_EMAIL_VERIFICATION_STATE);
        update.get(|dict| {
            for key in &keys_to_remove {
                dict.remove(key);
            }
        });
    }
}

/// `DeduplicateEmailVerificationState`: the email addresses are lower cased.
/// Entries that differ only in case are merged. The entry that is allowed, or
/// that has the newer timestamp, wins. Values that are not dictionaries are
/// dropped.
pub fn deduplicate_email_verification_state(prefs: &PrefService) {
    let state = prefs.get_dict(AUTOFILL_EMAIL_VERIFICATION_STATE);
    if state.is_empty() {
        return;
    }
    let mut migrated_state = Dict::new();
    let mut needs_update = false;
    for (email, email_data_value) in &state {
        let Value::Dict(current_entry) = email_data_value else {
            needs_update = true;
            continue;
        };
        let lower_email = email.to_ascii_lowercase();
        if let Some(Value::Dict(migrated_entry)) = migrated_state.get_mut(&lower_email) {
            needs_update = true;
            let existing_allowed = bool_or_false(migrated_entry.get("allowed"));
            let current_allowed = bool_or_false(current_entry.get("allowed"));
            migrated_entry.insert(
                "allowed".to_string(),
                Value::Bool(existing_allowed || current_allowed),
            );
            let existing_time = migrated_entry.get("timestamp").and_then(value_to_time);
            let current_time = current_entry.get("timestamp").and_then(value_to_time);
            let take_current = match (existing_time, current_time) {
                (None, _) => true,
                (Some(existing), Some(current)) => current > existing,
                (Some(_), None) => false,
            };
            if take_current {
                if let Some(issuer) = current_entry.get("issuer_site").and_then(Value::as_str) {
                    migrated_entry
                        .insert("issuer_site".to_string(), Value::String(issuer.to_string()));
                }
                if let Some(current) = current_time {
                    migrated_entry.insert("timestamp".to_string(), time_to_value(current));
                }
            }
            continue;
        }
        if lower_email != *email {
            needs_update = true;
        }
        migrated_state.insert(lower_email, email_data_value.clone());
    }
    if needs_update {
        prefs.set_dict(AUTOFILL_EMAIL_VERIFICATION_STATE, migrated_state);
    }
}

/// `FindBool(...).value_or(false)`.
fn bool_or_false(value: Option<&Value>) -> bool {
    match value {
        Some(Value::Bool(flag)) => *flag,
        _ => false,
    }
}

/// `SetFacilitatedPaymentsEwallet`. The C++ body is empty off Android.
pub fn set_facilitated_payments_ewallet(_prefs: &PrefService, _value: bool) {}

/// `IsFacilitatedPaymentsEwalletEnabled`. Off Android the C++ returns `false`.
pub fn is_facilitated_payments_ewallet_enabled(_prefs: &PrefService) -> bool {
    false
}

/// `SetFacilitatedPaymentsEwalletAccountLinking`. The C++ body is empty off
/// Android.
pub fn set_facilitated_payments_ewallet_account_linking(_prefs: &PrefService, _value: bool) {}

/// `IsFacilitatedPaymentsEwalletAccountLinkingEnabled`. Off Android the C++
/// returns `false`.
pub fn is_facilitated_payments_ewallet_account_linking_enabled(_prefs: &PrefService) -> bool {
    false
}

/// `SetFacilitatedPaymentsPix`. The C++ body is empty off Android.
pub fn set_facilitated_payments_pix(_prefs: &PrefService, _value: bool) {}

/// `IsFacilitatedPaymentsPixEnabled`. Off Android the C++ returns `false`.
pub fn is_facilitated_payments_pix_enabled(_prefs: &PrefService) -> bool {
    false
}

/// `SetFacilitatedPaymentsPixAccountLinking`. The C++ body is empty off
/// Android.
pub fn set_facilitated_payments_pix_account_linking(_prefs: &PrefService, _value: bool) {}

/// `IsFacilitatedPaymentsPixAccountLinkingEnabled`. Off Android the C++ returns
/// `false`.
pub fn is_facilitated_payments_pix_account_linking_enabled(_prefs: &PrefService) -> bool {
    false
}

/// `IsFacilitatedPaymentsA2AEnabled`. Off Android the C++ returns `false`.
pub fn is_facilitated_payments_a2a_enabled(_prefs: &PrefService) -> bool {
    false
}

/// `SetFacilitatedPaymentsA2ATriggeredOnce`. The C++ body is empty off Android.
pub fn set_facilitated_payments_a2a_triggered_once(_prefs: &PrefService, _value: bool) {}

/// `SetAutofillBnplEnabled`.
pub fn set_autofill_bnpl_enabled(prefs: &PrefService, value: bool) {
    prefs.set_boolean(AUTOFILL_BNPL_ENABLED, value);
}

/// `IsAutofillBnplEnabled`.
pub fn is_autofill_bnpl_enabled(prefs: &PrefService) -> bool {
    prefs.get_boolean(AUTOFILL_BNPL_ENABLED)
}

/// `SetAutofillHasSeenBnpl`.
pub fn set_autofill_has_seen_bnpl(prefs: &PrefService) {
    prefs.set_boolean(AUTOFILL_HAS_SEEN_BNPL, true);
}

/// `HasSeenBnpl`.
pub fn has_seen_bnpl(prefs: &PrefService) -> bool {
    prefs.get_boolean(AUTOFILL_HAS_SEEN_BNPL)
}

/// `SetAutofillAmountExtractionAiTermsSeen`. The value is set only when the
/// feature is enabled.
pub fn set_autofill_amount_extraction_ai_terms_seen(prefs: &PrefService, features: &FeatureList) {
    if features.is_enabled(&AUTOFILL_ENABLE_AI_BASED_AMOUNT_EXTRACTION) {
        prefs.set_boolean(AUTOFILL_AMOUNT_EXTRACTION_AI_TERMS_SEEN, true);
    }
}

/// `AmountExtractionAiTermsSeen`. Always `false` when the feature is disabled.
pub fn amount_extraction_ai_terms_seen(prefs: &PrefService, features: &FeatureList) -> bool {
    features.is_enabled(&AUTOFILL_ENABLE_AI_BASED_AMOUNT_EXTRACTION)
        && prefs.get_boolean(AUTOFILL_AMOUNT_EXTRACTION_AI_TERMS_SEEN)
}

/// `SetHasShownWalletReminderNotice`. Does nothing without a service.
pub fn set_has_shown_wallet_reminder_notice(prefs: Option<&PrefService>) {
    if let Some(prefs) = prefs {
        prefs.set_boolean(AUTOFILL_WALLET_REMINDER_NOTICE_SHOWN, true);
    }
}

/// `HasShownWalletReminderNotice`. `false` without a service.
pub fn has_shown_wallet_reminder_notice(prefs: Option<&PrefService>) -> bool {
    prefs.is_some_and(|prefs| prefs.get_boolean(AUTOFILL_WALLET_REMINDER_NOTICE_SHOWN))
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_prefs_s1::dotted_path::{
        find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
    };
    use components_prefs_s1::persistent_pref_store::{
        PersistentPrefStore, PrefReadError, ReadErrorDelegate,
    };
    use components_prefs_s1::pref_store::PrefStore;
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// An in-memory pref store. It is always loaded and never writes anything
    /// to disk.
    #[derive(Default)]
    struct MemoryStore {
        values: RefCell<Dict>,
    }

    impl PrefStore for MemoryStore {
        fn get_value(&self, key: &str) -> Option<Value> {
            find_by_dotted_path(&self.values.borrow(), key).cloned()
        }

        fn get_values(&self) -> Dict {
            self.values.borrow().clone()
        }
    }

    impl WriteablePrefStore for MemoryStore {
        fn set_value(&self, key: &str, value: Value, flags: u32) {
            self.set_value_silently(key, value, flags);
        }

        fn remove_value(&self, key: &str, _flags: u32) {
            remove_by_dotted_path(&mut self.values.borrow_mut(), key);
        }

        fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
            match find_by_dotted_path_mut(&mut self.values.borrow_mut(), key) {
                Some(value) => {
                    visit(value);
                    true
                }
                None => false,
            }
        }

        fn report_value_changed(&self, _key: &str, _flags: u32) {}

        fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
            set_by_dotted_path(&mut self.values.borrow_mut(), key, value);
        }

        fn remove_values_by_prefix_silently(&self, prefix: &str) {
            let dotted = format!("{prefix}.");
            self.values
                .borrow_mut()
                .retain(|key, _| key != prefix && !key.starts_with(&dotted));
        }
    }

    impl PersistentPrefStore for MemoryStore {
        fn read_only(&self) -> bool {
            false
        }

        fn get_read_error(&self) -> PrefReadError {
            PrefReadError::None
        }

        fn read_prefs(&self) -> PrefReadError {
            PrefReadError::None
        }

        fn read_prefs_async(&self, _error_delegate: Option<Box<dyn ReadErrorDelegate>>) {}

        fn schedule_pending_lossy_writes(&self) {}

        fn on_store_deletion_from_disk(&self) {}

        fn has_read_error_delegate(&self) -> bool {
            false
        }
    }

    /// A service with the profile preferences, a user store and a managed store.
    fn make_service() -> (Rc<PrefService>, Rc<MemoryStore>, Rc<MemoryStore>) {
        let registry = Rc::new(PrefRegistry::new());
        register_profile_prefs(registry.as_ref());
        let user = Rc::new(MemoryStore::default());
        let managed = Rc::new(MemoryStore::default());
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(user.clone()));
        factory.set_managed_prefs(Some(managed.clone()));
        let service = factory.create(registry);
        (service, user, managed)
    }

    /// The feature list with the offers and loyalty cards migration enabled,
    /// as the C++ fixture of the migration tests does.
    fn migration_features() -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&AUTOFILL_ENABLE_OFFERS_AND_LOYALTY_CARDS_SETTINGS, true);
        features
    }

    fn json_dict(text: &str) -> Dict {
        match Value::from_json(text) {
            Some(Value::Dict(dict)) => dict,
            other => panic!("not a dictionary: {other:?}"),
        }
    }

    const SET_ENABLED_HISTOGRAM: &str = "Autofill.Address.IsEnabled.Change";

    #[test]
    fn set_autofill_profile_enabled_records_the_change() {
        let (prefs, _user, _managed) = make_service();
        assert!(is_autofill_profile_enabled(&prefs));
        let histograms = Histograms::default();

        set_autofill_profile_enabled(&prefs, &histograms, false);
        assert!(!is_autofill_profile_enabled(&prefs));
        assert_eq!(histograms.samples(SET_ENABLED_HISTOGRAM), vec![1]);

        set_autofill_profile_enabled(&prefs, &histograms, true);
        assert!(is_autofill_profile_enabled(&prefs));
        assert_eq!(histograms.samples(SET_ENABLED_HISTOGRAM), vec![1, 0]);
    }

    #[test]
    fn set_autofill_profile_enabled_as_no_op() {
        let (prefs, _user, _managed) = make_service();
        assert!(is_autofill_profile_enabled(&prefs));
        let histograms = Histograms::default();
        set_autofill_profile_enabled(&prefs, &histograms, true);
        assert!(is_autofill_profile_enabled(&prefs));
        assert_eq!(histograms.total(SET_ENABLED_HISTOGRAM), 0);
    }

    #[test]
    fn gmail_otp_filling_enabled_default() {
        let (prefs, _user, _managed) = make_service();
        assert!(!is_autofill_gmail_otp_filling_enabled(&prefs));
    }

    #[test]
    fn gmail_otp_filling_enabled_set() {
        let (prefs, _user, _managed) = make_service();
        assert!(!is_autofill_gmail_otp_filling_enabled(&prefs));
        set_autofill_gmail_otp_filling_enabled(&prefs, true);
        assert!(is_autofill_gmail_otp_filling_enabled(&prefs));
        set_autofill_gmail_otp_filling_enabled(&prefs, false);
        assert!(!is_autofill_gmail_otp_filling_enabled(&prefs));
    }

    #[test]
    fn gmail_otp_filling_activation_dismissal_timestamp_default() {
        let (prefs, _user, _managed) = make_service();
        assert!(get_autofill_gmail_otp_filling_activation_dismissal_timestamp(&prefs).is_null());
    }

    #[test]
    fn gmail_otp_filling_activation_dismissal_timestamp_set() {
        let (prefs, _user, _managed) = make_service();
        let now = Time::from_time_t(1_700_000_000);
        assert!(!now.is_null());
        set_autofill_gmail_otp_filling_activation_dismissal_timestamp(&prefs, now);
        assert_eq!(
            get_autofill_gmail_otp_filling_activation_dismissal_timestamp(&prefs),
            now
        );
    }

    #[test]
    fn deduplicate_email_verification_state_merges_case_variants() {
        let (prefs, _user, _managed) = make_service();
        assert!(prefs.get_dict(AUTOFILL_EMAIL_VERIFICATION_STATE).is_empty());
        deduplicate_email_verification_state(&prefs);
        assert!(prefs.get_dict(AUTOFILL_EMAIL_VERIFICATION_STATE).is_empty());

        prefs.set_dict(
            AUTOFILL_EMAIL_VERIFICATION_STATE,
            json_dict(
                r#"{
    "already.normalized@example.com": {
      "allowed": true,
      "issuer_site": "https://issuer-normal.com",
      "timestamp": "1000"
    },
    "SingleMixedCase@Example.COM": {
      "allowed": true,
      "issuer_site": "https://issuer-single.com",
      "timestamp": "1000"
    },
    "merge_user1@example.com": {
      "allowed": false,
      "issuer_site": "https://old-issuer1.com",
      "timestamp": "1000"
    },
    "MERGE_USER1@EXAMPLE.COM": {
      "allowed": true,
      "issuer_site": "https://new-issuer1.com",
      "timestamp": "2000"
    },
    "MERGE_USER2@EXAMPLE.COM": {
      "allowed": true,
      "issuer_site": "https://old-issuer2.com",
      "timestamp": "1000"
    },
    "merge_user2@example.com": {
      "allowed": false,
      "issuer_site": "https://new-issuer2.com",
      "timestamp": "2000"
    },
    "merge_user3@example.com": {
      "allowed": false,
      "issuer_site": "https://old-issuer3.com",
      "timestamp": "1000"
    },
    "Merge_User3@Example.Com": {
      "allowed": false,
      "issuer_site": "https://new-issuer3.com",
      "timestamp": "2000"
    },
    "corrupted_string": "not_a_dict",
    "corrupted_int": 42
  }"#,
            ),
        );
        migrate_deprecated_autofill_prefs(&prefs, &FeatureList::default());
        let expected_state = json_dict(
            r#"{
    "already.normalized@example.com": {
      "allowed": true,
      "issuer_site": "https://issuer-normal.com",
      "timestamp": "1000"
    },
    "singlemixedcase@example.com": {
      "allowed": true,
      "issuer_site": "https://issuer-single.com",
      "timestamp": "1000"
    },
    "merge_user1@example.com": {
      "allowed": true,
      "issuer_site": "https://new-issuer1.com",
      "timestamp": "2000"
    },
    "merge_user2@example.com": {
      "allowed": true,
      "issuer_site": "https://new-issuer2.com",
      "timestamp": "2000"
    },
    "merge_user3@example.com": {
      "allowed": false,
      "issuer_site": "https://new-issuer3.com",
      "timestamp": "2000"
    }
  }"#,
        );
        assert_eq!(
            prefs.get_dict(AUTOFILL_EMAIL_VERIFICATION_STATE),
            expected_state
        );
        deduplicate_email_verification_state(&prefs);
        assert_eq!(
            prefs.get_dict(AUTOFILL_EMAIL_VERIFICATION_STATE),
            expected_state
        );
    }

    #[test]
    fn wallet_reminder_notice_is_remembered() {
        let (prefs, _user, _managed) = make_service();
        assert!(!has_shown_wallet_reminder_notice(Some(&prefs)));
        set_has_shown_wallet_reminder_notice(Some(&prefs));
        assert!(has_shown_wallet_reminder_notice(Some(&prefs)));
        // Without a service nothing is set, and nothing is shown.
        assert!(!has_shown_wallet_reminder_notice(None));
        set_has_shown_wallet_reminder_notice(None);
    }

    #[test]
    fn migrate_offers_and_loyalty_cards_feature_disabled() {
        let (prefs, _user, _managed) = make_service();
        let mut features = FeatureList::default();
        features.set_enabled(&AUTOFILL_ENABLE_OFFERS_AND_LOYALTY_CARDS_SETTINGS, false);
        prefs.set_boolean(AUTOFILL_CREDIT_CARD_ENABLED, false);
        migrate_deprecated_autofill_prefs(&prefs, &features);
        assert!(prefs.get_boolean(AUTOFILL_OFFERS_AND_LOYALTY_CARDS_ENABLED));
        assert!(!prefs.get_boolean(AUTOFILL_OFFERS_AND_LOYALTY_CARDS_MIGRATED));
    }

    #[test]
    fn migrate_offers_and_loyalty_cards_feature_enabled_later() {
        let (prefs, _user, _managed) = make_service();
        prefs.set_boolean(AUTOFILL_CREDIT_CARD_ENABLED, false);
        let mut disabled = FeatureList::default();
        disabled.set_enabled(&AUTOFILL_ENABLE_OFFERS_AND_LOYALTY_CARDS_SETTINGS, false);
        migrate_deprecated_autofill_prefs(&prefs, &disabled);
        assert!(!prefs.get_boolean(AUTOFILL_OFFERS_AND_LOYALTY_CARDS_MIGRATED));

        migrate_deprecated_autofill_prefs(&prefs, &migration_features());
        assert!(!prefs.get_boolean(AUTOFILL_OFFERS_AND_LOYALTY_CARDS_ENABLED));
        assert!(prefs.get_boolean(AUTOFILL_OFFERS_AND_LOYALTY_CARDS_MIGRATED));
    }

    #[test]
    fn copies_disabled_payments_pref() {
        let (prefs, _user, _managed) = make_service();
        prefs.set_boolean(AUTOFILL_CREDIT_CARD_ENABLED, false);
        migrate_deprecated_autofill_prefs(&prefs, &migration_features());
        assert!(!prefs.get_boolean(AUTOFILL_OFFERS_AND_LOYALTY_CARDS_ENABLED));
        assert!(prefs.get_boolean(AUTOFILL_OFFERS_AND_LOYALTY_CARDS_MIGRATED));
    }

    #[test]
    fn copies_enabled_payments_pref() {
        let (prefs, _user, _managed) = make_service();
        prefs.set_boolean(AUTOFILL_CREDIT_CARD_ENABLED, true);
        migrate_deprecated_autofill_prefs(&prefs, &migration_features());
        assert_eq!(
            prefs.get_user_pref_value(AUTOFILL_OFFERS_AND_LOYALTY_CARDS_ENABLED),
            Some(Value::Bool(true))
        );
        assert!(prefs.get_boolean(AUTOFILL_OFFERS_AND_LOYALTY_CARDS_MIGRATED));
    }

    #[test]
    fn keeps_default_value() {
        let (prefs, _user, _managed) = make_service();
        migrate_deprecated_autofill_prefs(&prefs, &migration_features());
        assert!(prefs.get_boolean(AUTOFILL_OFFERS_AND_LOYALTY_CARDS_ENABLED));
        assert_eq!(
            prefs.get_user_pref_value(AUTOFILL_OFFERS_AND_LOYALTY_CARDS_ENABLED),
            None
        );
        assert!(prefs.get_boolean(AUTOFILL_OFFERS_AND_LOYALTY_CARDS_MIGRATED));
    }

    #[test]
    fn keeps_user_set_value() {
        let (prefs, _user, _managed) = make_service();
        prefs.set_boolean(AUTOFILL_CREDIT_CARD_ENABLED, false);
        prefs.set_boolean(AUTOFILL_OFFERS_AND_LOYALTY_CARDS_ENABLED, true);
        migrate_deprecated_autofill_prefs(&prefs, &migration_features());
        assert!(prefs.get_boolean(AUTOFILL_OFFERS_AND_LOYALTY_CARDS_ENABLED));
        assert!(prefs.get_boolean(AUTOFILL_OFFERS_AND_LOYALTY_CARDS_MIGRATED));
    }

    #[test]
    fn keeps_user_set_value_overridden_by_policy() {
        let (prefs, _user, managed) = make_service();
        prefs.set_boolean(AUTOFILL_CREDIT_CARD_ENABLED, false);
        prefs.set_boolean(AUTOFILL_OFFERS_AND_LOYALTY_CARDS_ENABLED, true);
        managed.set_value(
            AUTOFILL_OFFERS_AND_LOYALTY_CARDS_ENABLED,
            Value::Bool(false),
            0,
        );
        migrate_deprecated_autofill_prefs(&prefs, &migration_features());
        assert_eq!(
            prefs.get_user_pref_value(AUTOFILL_OFFERS_AND_LOYALTY_CARDS_ENABLED),
            Some(Value::Bool(true))
        );
        assert!(prefs.get_boolean(AUTOFILL_OFFERS_AND_LOYALTY_CARDS_MIGRATED));
    }

    #[test]
    fn skips_managed_payments_pref() {
        let (prefs, _user, managed) = make_service();
        managed.set_value(AUTOFILL_CREDIT_CARD_ENABLED, Value::Bool(false), 0);
        migrate_deprecated_autofill_prefs(&prefs, &migration_features());
        assert!(prefs.get_boolean(AUTOFILL_OFFERS_AND_LOYALTY_CARDS_ENABLED));
        assert_eq!(
            prefs.get_user_pref_value(AUTOFILL_OFFERS_AND_LOYALTY_CARDS_ENABLED),
            None
        );
        assert!(prefs.get_boolean(AUTOFILL_OFFERS_AND_LOYALTY_CARDS_MIGRATED));
    }

    #[test]
    fn skips_user_set_payments_pref_overridden_by_policy() {
        let (prefs, _user, managed) = make_service();
        prefs.set_boolean(AUTOFILL_CREDIT_CARD_ENABLED, false);
        managed.set_value(AUTOFILL_CREDIT_CARD_ENABLED, Value::Bool(true), 0);
        migrate_deprecated_autofill_prefs(&prefs, &migration_features());
        assert_eq!(
            prefs.get_user_pref_value(AUTOFILL_OFFERS_AND_LOYALTY_CARDS_ENABLED),
            None
        );
        assert!(prefs.get_boolean(AUTOFILL_OFFERS_AND_LOYALTY_CARDS_MIGRATED));
    }

    #[test]
    fn runs_only_once() {
        let (prefs, _user, _managed) = make_service();
        migrate_deprecated_autofill_prefs(&prefs, &migration_features());
        assert!(prefs.get_boolean(AUTOFILL_OFFERS_AND_LOYALTY_CARDS_MIGRATED));
        prefs.set_boolean(AUTOFILL_CREDIT_CARD_ENABLED, false);
        migrate_deprecated_autofill_prefs(&prefs, &migration_features());
        assert!(prefs.get_boolean(AUTOFILL_OFFERS_AND_LOYALTY_CARDS_ENABLED));
    }

    /// On Linux the Chrome OS preferences are not registered, and the functions
    /// that read or write them give the results of the C++ Linux build.
    #[cfg(not(feature = "chromeos"))]
    #[test]
    fn linux_side_does_not_register_chromeos_preferences() {
        let (prefs, _user, _managed) = make_service();
        assert!(prefs
            .find_preference(AUTOFILL_PAYMENT_METHODS_MANDATORY_REAUTH)
            .is_none());
        assert!(prefs
            .find_preference(AUTOFILL_AI_REAUTH_BEFORE_VIEWING_SENSITIVE_DATA)
            .is_none());

        set_payment_methods_mandatory_reauth_enabled(&prefs, true);
        assert!(!is_payment_methods_mandatory_reauth_enabled(&prefs));
        assert!(!is_payment_methods_mandatory_reauth_set_explicitly(&prefs));
        assert!(!is_payment_methods_mandatory_reauth_promo_shown_counter_below_max_cap(&prefs));
        increment_payment_methods_mandatory_reauth_promo_shown_counter(&prefs);
        assert!(prefs
            .find_preference(AUTOFILL_PAYMENT_METHODS_MANDATORY_REAUTH_PROMO_SHOWN_COUNTER)
            .is_none());

        let mut features = FeatureList::default();
        features.set_enabled(&AUTOFILL_AI_REAUTH_REQUIRED, true);
        set_autofill_ai_reauth_before_filling_enabled(&prefs, true);
        assert!(!is_autofill_ai_reauth_before_filling_enabled(
            &prefs, &features
        ));
    }

    /// On Chrome OS (with the `chromeos` feature) the preferences are registered
    /// with their defaults, and the reauth functions read and write them.
    #[cfg(feature = "chromeos")]
    #[test]
    fn chromeos_side_registers_and_uses_reauth_preferences() {
        let (prefs, _user, _managed) = make_service();
        assert!(!is_payment_methods_mandatory_reauth_enabled(&prefs));
        assert!(prefs.get_boolean(AUTOFILL_AI_REAUTH_BEFORE_VIEWING_SENSITIVE_DATA));
        assert!(is_payment_methods_mandatory_reauth_promo_shown_counter_below_max_cap(&prefs));

        let mut features = FeatureList::default();
        features.set_enabled(&AUTOFILL_AI_REAUTH_REQUIRED, true);
        assert!(is_autofill_ai_reauth_before_filling_enabled(
            &prefs, &features
        ));
        features.set_enabled(&AUTOFILL_AI_REAUTH_REQUIRED, false);
        assert!(!is_autofill_ai_reauth_before_filling_enabled(
            &prefs, &features
        ));

        set_payment_methods_mandatory_reauth_enabled(&prefs, true);
        assert!(is_payment_methods_mandatory_reauth_enabled(&prefs));
        assert!(is_payment_methods_mandatory_reauth_set_explicitly(&prefs));
        for _ in 0..=MAX_VALUE_FOR_MANDATORY_REAUTH_PROMO_SHOWN_COUNTER {
            increment_payment_methods_mandatory_reauth_promo_shown_counter(&prefs);
        }
        assert_eq!(
            prefs.get_integer(AUTOFILL_PAYMENT_METHODS_MANDATORY_REAUTH_PROMO_SHOWN_COUNTER),
            MAX_VALUE_FOR_MANDATORY_REAUTH_PROMO_SHOWN_COUNTER
        );
        assert!(!is_payment_methods_mandatory_reauth_promo_shown_counter_below_max_cap(&prefs));
    }
}
