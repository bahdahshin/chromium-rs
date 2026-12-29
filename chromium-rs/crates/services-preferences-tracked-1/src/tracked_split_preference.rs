// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/preferences/tracked/tracked_split_preference.h` and `.cc`.
//! A tracked preference whose value is a dictionary, with one authenticator
//! for each key.

use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::value::{Dict, Value};
use chromium_mojom::services::preferences::public::mojom::preferences::{
    TrackedPreferenceMetadata_EnforcementLevel, TrackedPreferenceMetadata_ValueType,
};
use chromium_mojom::services::preferences::public::mojom::tracked_preference_validation_delegate::{
    TrackedPreferenceValidationDelegate, TrackedPreferenceValidationDelegate_ValueState as ValueState,
};
use components_prefs_s1::dotted_path::{
    find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path,
};
use components_services_s1::os_crypt_async::common::encryptor::Encryptor;

use crate::pref_hash_store_transaction::PrefHashStoreTransaction;
use crate::pref_names::TRACKED_PREFERENCES_RESET;
use crate::tracked_atomic_preference::ensure_list;
use crate::tracked_preference::{TrackedPreference, TrackedPreferenceType};
use crate::tracked_preference_helper::{ResetAction, TrackedPreferenceHelper};

/// `TrackedSplitPreference`.
pub struct TrackedSplitPreference {
    pref_path: String,
    helper: TrackedPreferenceHelper,
    delegate: Option<Rc<dyn TrackedPreferenceValidationDelegate>>,
}

impl TrackedSplitPreference {
    /// `TrackedSplitPreference(...)`. `delegate` is notified of each
    /// validation, and may be `None`.
    pub fn new(
        pref_path: &str,
        reporting_id: usize,
        reporting_ids_count: usize,
        enforcement_level: TrackedPreferenceMetadata_EnforcementLevel,
        value_type: TrackedPreferenceMetadata_ValueType,
        delegate: Option<Rc<dyn TrackedPreferenceValidationDelegate>>,
        histograms: Histograms,
    ) -> Self {
        Self {
            pref_path: pref_path.to_owned(),
            helper: TrackedPreferenceHelper::new(
                reporting_id,
                reporting_ids_count,
                enforcement_level,
                value_type,
                histograms,
            ),
            delegate,
        }
    }
}

/// The dictionary at `path`, if the value there is one.
fn find_dict<'a>(dict: &'a Dict, path: &str) -> Option<&'a Dict> {
    find_by_dotted_path(dict, path).and_then(Value::as_dict)
}

impl TrackedPreference for TrackedSplitPreference {
    fn get_type(&self) -> TrackedPreferenceType {
        TrackedPreferenceType::Split
    }

    fn get_reporting_id(&self) -> usize {
        self.helper.get_reporting_id()
    }

    /// # Panics
    ///
    /// Panics if `value` is not a dictionary (NOTREACHED in the C++).
    fn on_new_value_with_encryptor(
        &self,
        value: Option<&Value>,
        transaction: &mut dyn PrefHashStoreTransaction,
        encryptor: Option<&Encryptor>,
    ) {
        let dict = match value {
            None => None,
            Some(value) => match value.as_dict() {
                Some(dict) => Some(dict),
                None => panic!("a split preference must be a dictionary"),
            },
        };
        transaction.store_split_hmac(&self.pref_path, dict);
        if encryptor.is_some() {
            transaction.store_split_encrypted_hash(&self.pref_path, dict);
        }
        self.helper.report_auth_data_calculated();
    }

    fn enforce_and_report_with_encryptor(
        &self,
        pref_store_contents: &mut Dict,
        transaction: &mut dyn PrefHashStoreTransaction,
        external_validation_transaction: Option<&mut dyn PrefHashStoreTransaction>,
        encryptor: Option<&Encryptor>,
    ) -> bool {
        let path = self.pref_path.as_str();
        let mut was_reset = false;
        let mut had_value = find_by_dotted_path(pref_store_contents, path).is_some();
        let is_non_dict = find_by_dotted_path(pref_store_contents, path)
            .is_some_and(|value| value.as_dict().is_none());
        if is_non_dict {
            // There should be a dictionary or nothing here. A non-dictionary is
            // reset, and then treated as if it was never present (crbug.com/1512724).
            assert!(
                remove_by_dotted_path(pref_store_contents, path),
                "the value at the path was just found"
            );
            was_reset = true;
            had_value = false;
        }

        let mut invalid_keys: Vec<String> = Vec::new();
        let value_state = transaction.check_split_value(
            path,
            find_dict(pref_store_contents, path),
            &mut invalid_keys,
            Some(self.get_reporting_id()),
        );
        self.helper
            .report_validation_result(value_state, transaction.get_store_uma_suffix());

        let mut external_validation_value_state = ValueState::UNSUPPORTED;
        let mut external_invalid_keys: Vec<String> = Vec::new();
        let mut external_validation_transaction = external_validation_transaction;
        if let Some(external) = external_validation_transaction.as_deref_mut() {
            external_validation_value_state = external.check_split_value(
                path,
                find_dict(pref_store_contents, path),
                &mut external_invalid_keys,
                Some(self.get_reporting_id()),
            );
            self.helper.report_validation_result(
                external_validation_value_state,
                external.get_store_uma_suffix(),
            );
        }

        if let Some(delegate) = &self.delegate {
            delegate.on_split_preference_validation(
                self.pref_path.clone(),
                invalid_keys.clone(),
                external_invalid_keys,
                value_state,
                external_validation_value_state,
                self.helper.is_personal(),
            );
        }

        let reset_action = self.helper.get_action(value_state);
        self.helper.report_action(reset_action);

        if reset_action == ResetAction::DoReset || reset_action == ResetAction::DoResetEncrypted {
            let key = TRACKED_PREFERENCES_RESET;
            // The C++ EnsureList creates the list before anything else.
            ensure_list(pref_store_contents, key);
            if value_state == ValueState::CHANGED_HMAC
                || value_state == ValueState::CHANGED_VIA_HMAC_FALLBACK
                || value_state == ValueState::CHANGED_ENCRYPTED
            {
                // The dictionary can be missing here, when only its hash is
                // stored. Then there is no key to remove.
                let mut new_paths: Vec<String> = Vec::new();
                if let Some(dict) =
                    find_by_dotted_path_mut(pref_store_contents, path).and_then(Value::as_dict_mut)
                {
                    for invalid_key in &invalid_keys {
                        new_paths.push(format!("{path}.{invalid_key}"));
                        dict.remove(invalid_key);
                    }
                }
                let list = ensure_list(pref_store_contents, key);
                for new_path in new_paths {
                    if !list
                        .iter()
                        .any(|item| item.as_str() == Some(new_path.as_str()))
                    {
                        list.push(Value::String(new_path));
                    }
                }
            } else {
                if had_value {
                    let list = ensure_list(pref_store_contents, key);
                    if !list.iter().any(|item| item.as_str() == Some(path)) {
                        list.push(Value::String(self.pref_path.clone()));
                    }
                }
                remove_by_dotted_path(pref_store_contents, path);
            }
            was_reset = true;
        }

        if value_state != ValueState::UNCHANGED_HMAC
            && value_state != ValueState::UNCHANGED_ENCRYPTED
        {
            // Store authenticators for the new value, whether it was reset or not.
            transaction.store_split_hmac(path, find_dict(pref_store_contents, path));
            if encryptor.is_some() {
                transaction.store_split_encrypted_hash(path, find_dict(pref_store_contents, path));
            }
        }

        // The external store is updated when there was a reset, or when the
        // external validation failed.
        if let Some(external) = external_validation_transaction {
            if was_reset || external_validation_value_state != ValueState::UNCHANGED_HMAC {
                external.store_split_hmac(path, find_dict(pref_store_contents, path));
                if encryptor.is_some() {
                    external.store_split_encrypted_hash(path, find_dict(pref_store_contents, path));
                }
            }
        }

        was_reset
    }
}
