// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/preferences/tracked/tracked_atomic_preference.h` and `.cc`.
//! A tracked preference whose whole value is one authenticator.

use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::value::{Dict, Value};
use chromium_mojom::services::preferences::public::mojom::preferences::{
    TrackedPreferenceMetadata_EnforcementLevel, TrackedPreferenceMetadata_ValueType,
};
use chromium_mojom::services::preferences::public::mojom::tracked_preference_validation_delegate::{
    TrackedPreferenceValidationDelegate, TrackedPreferenceValidationDelegate_ValueState as ValueState,
};
use components_prefs_s1::dotted_path::{find_by_dotted_path, remove_by_dotted_path};
use components_services_s1::os_crypt_async::common::encryptor::Encryptor;

use crate::pref_hash_store_transaction::PrefHashStoreTransaction;
use crate::pref_names::TRACKED_PREFERENCES_RESET;
use crate::tracked_preference::{TrackedPreference, TrackedPreferenceType};
use crate::tracked_preference_helper::{ResetAction, TrackedPreferenceHelper};

/// `TrackedAtomicPreference`.
pub struct TrackedAtomicPreference {
    pref_path: String,
    helper: TrackedPreferenceHelper,
    delegate: Option<Rc<dyn TrackedPreferenceValidationDelegate>>,
}

impl TrackedAtomicPreference {
    /// `TrackedAtomicPreference(...)`. `delegate` is notified of each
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

impl TrackedPreference for TrackedAtomicPreference {
    fn get_type(&self) -> TrackedPreferenceType {
        TrackedPreferenceType::Atomic
    }

    fn get_reporting_id(&self) -> usize {
        self.helper.get_reporting_id()
    }

    fn on_new_value_with_encryptor(
        &self,
        value: Option<&Value>,
        transaction: &mut dyn PrefHashStoreTransaction,
        encryptor: Option<&Encryptor>,
    ) {
        transaction.store_hmac(&self.pref_path, value);
        if encryptor.is_some() {
            transaction.store_encrypted_hash(&self.pref_path, value);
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
        let had_value = find_by_dotted_path(pref_store_contents, path).is_some();
        let value_state = transaction.check_value(
            path,
            find_by_dotted_path(pref_store_contents, path),
            Some(self.get_reporting_id()),
        );
        self.helper
            .report_validation_result(value_state, transaction.get_store_uma_suffix());

        let mut external_validation_value_state = ValueState::UNSUPPORTED;
        let mut external_validation_transaction = external_validation_transaction;
        if let Some(external) = external_validation_transaction.as_deref_mut() {
            external_validation_value_state = external.check_value(
                path,
                find_by_dotted_path(pref_store_contents, path),
                Some(self.get_reporting_id()),
            );
            self.helper.report_validation_result(
                external_validation_value_state,
                external.get_store_uma_suffix(),
            );
        }

        if let Some(delegate) = &self.delegate {
            delegate.on_atomic_preference_validation(
                self.pref_path.clone(),
                find_by_dotted_path(pref_store_contents, path).cloned(),
                value_state,
                external_validation_value_state,
                self.helper.is_personal(),
            );
        }

        let reset_action = self.helper.get_action(value_state);
        self.helper.report_action(reset_action);

        let mut was_reset = false;
        if reset_action == ResetAction::DoReset || reset_action == ResetAction::DoResetEncrypted {
            if had_value {
                let list = ensure_list(pref_store_contents, TRACKED_PREFERENCES_RESET);
                if !list.iter().any(|item| item.as_str() == Some(path)) {
                    list.push(Value::String(self.pref_path.clone()));
                }
            }
            remove_by_dotted_path(pref_store_contents, path);
            was_reset = true;
        }

        if value_state != ValueState::UNCHANGED_HMAC
            && value_state != ValueState::UNCHANGED_ENCRYPTED
        {
            let new_value = find_by_dotted_path(pref_store_contents, path);
            transaction.store_hmac(path, new_value);
            if encryptor.is_some() {
                transaction.store_encrypted_hash(path, new_value);
            }
        }

        if let Some(external) = external_validation_transaction {
            if was_reset || external_validation_value_state != ValueState::UNCHANGED_HMAC {
                let new_value = find_by_dotted_path(pref_store_contents, path);
                external.store_hmac(path, new_value);
                if encryptor.is_some() {
                    external
                        .store_encrypted_hash(path, find_by_dotted_path(pref_store_contents, path));
                }
            }
        }

        was_reset
    }
}

/// `base::DictValue::EnsureList`: the list stored under `key` (not a dotted
/// path). A missing value, or one that is not a list, is replaced by an empty
/// list.
pub(crate) fn ensure_list<'a>(dict: &'a mut Dict, key: &str) -> &'a mut Vec<Value> {
    let entry = dict
        .entry(key.to_owned())
        .or_insert_with(|| Value::List(Vec::new()));
    if !matches!(entry, Value::List(_)) {
        *entry = Value::List(Vec::new());
    }
    match entry {
        Value::List(list) => list,
        _ => unreachable!("the entry was just made a list"),
    }
}
