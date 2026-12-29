// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/preferences/tracked/pref_hash_store_impl.h` and `.cc`.
//!
//! `PrefHashStoreImpl` stores preference hashes in a `HashStoreContents`.
//! Its transactions do not borrow the store: they share its state through an
//! `Rc`, because `PrefHashStore::begin_transaction` returns a box that outlives
//! the call. The feature values and the histogram sink are passed in, since
//! `base::FeatureList` and the UMA functions are global in C++.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::value::{Dict, Value};
use chromium_mojom::services::preferences::public::mojom::tracked_preference_validation_delegate::TrackedPreferenceValidationDelegate_ValueState as ValueState;
use components_services_s1::os_crypt_async::common::encryptor::Encryptor;
use crypto_s1::primitives::Primitives;
use services_preferences_tracked_1::device_id::{
    get_deterministic_machine_specific_id, MachineIdStatus,
};
use services_preferences_tracked_1::features as tracked;
use services_preferences_tracked_1::hash_store_contents::HashStoreContents;
use services_preferences_tracked_1::pref_hash_calculator::{PrefHashCalculator, ValidationResult};
use services_preferences_tracked_1::pref_hash_store::PrefHashStore;
use services_preferences_tracked_1::pref_hash_store_transaction::PrefHashStoreTransaction;

/// `PrefHashStoreImpl::StoreVersion`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StoreVersion {
    /// No hashes have been stored in this PrefHashStore yet.
    #[default]
    Uninitialized = 0,
    /// The hashes were stored before the introduction of a version number and
    /// should be re-initialized.
    PreMigration = 1,
    /// The hashes were stored using the latest algorithm.
    Latest = 2,
}

/// Suffix used to distinguish encrypted hash keys from HMAC keys in storage.
const ENCRYPTED_HASH_KEY_SUFFIX: &str = "_encrypted_hash";

/// Keys expected in the dictionary passed to `ImportAuthData` if it contains
/// structured data.
const IMPORT_HMAC_KEY: &str = "mac";
const IMPORT_ENCRYPTED_HASH_KEY: &str = "encrypted_hash";

const WEAK_ALGORITHM_HISTOGRAM: &str = "Settings.TrackedPreferences.WeakAlgorithm";
const KEY_LOSS_UNAVAILABLE_HISTOGRAM: &str =
    "Settings.TrackedPreferences.EncryptedHashKeyLoss.Unavailable";
const KEY_LOSS_UNDECRYPTABLE_HISTOGRAM: &str =
    "Settings.TrackedPreferences.EncryptedHashKeyLoss.Undecryptable";
const SUPER_AUTHENTICATOR_CALCULATED_HISTOGRAM: &str =
    "Settings.TrackedPreferences.SuperAuthenticatorCalculated";
const SUPER_ENCRYPTED_HASH_RESULT_HISTOGRAM: &str =
    "Settings.TrackedPreferenceSuperEncryptedHashResult3";

thread_local! {
    /// The device ID, cached once it has been obtained, as the C++ static
    /// `NoDestructor` is.
    static CACHED_DEVICE_ID: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Helper to create the key used for storing encrypted hashes.
fn get_encrypted_hash_key(path: &str) -> String {
    format!("{path}{ENCRYPTED_HASH_KEY_SUFFIX}")
}

/// `GenerateDeviceId()`: a deterministic ID for this machine, or an empty
/// string if there is none.
fn generate_device_id() -> String {
    let cached = CACHED_DEVICE_ID.with(|cached| cached.borrow().clone());
    if !cached.is_empty() {
        return cached;
    }

    let mut device_id = String::new();
    let status = get_deterministic_machine_specific_id(&mut device_id);
    debug_assert!(matches!(
        status,
        MachineIdStatus::NotImplemented | MachineIdStatus::Success
    ));

    if status == MachineIdStatus::Success {
        CACHED_DEVICE_ID.with(|cached| *cached.borrow_mut() = device_id.clone());
        return device_id;
    }

    String::new()
}

/// Converts a reporting id to the sample that is recorded.
fn sample(reporting_id: usize) -> i64 {
    i64::try_from(reporting_id).unwrap_or(i64::MAX)
}

fn maybe_report_weak_hash(
    validation_result: ValidationResult,
    reporting_id: Option<usize>,
    histograms: &Histograms,
) {
    let Some(reporting_id) = reporting_id else {
        return;
    };
    if validation_result != ValidationResult::WeakHashEncrypted {
        return;
    }
    histograms.record(WEAK_ALGORITHM_HISTOGRAM, sample(reporting_id));
}

/// `ShouldTreatAsMissing`: true if `validation_result` means an encrypted hash
/// could not be decrypted due to key loss and should be treated as missing.
fn should_treat_as_missing(validation_result: ValidationResult, features: &FeatureList) -> bool {
    PrefHashCalculator::is_key_loss(validation_result)
        && features.is_enabled(&tracked::TREAT_UNDECRYPTABLE_ENCRYPTED_HASH_AS_MISSING)
}

/// Records the id of a tracked preference whose encrypted hash could not be
/// decrypted. Only recorded for validations that report (i.e. at load), not for
/// every write.
fn maybe_report_key_loss(
    validation_result: ValidationResult,
    reporting_id: Option<usize>,
    histograms: &Histograms,
) {
    let Some(reporting_id) = reporting_id else {
        return;
    };
    if !PrefHashCalculator::is_key_loss(validation_result) {
        return;
    }
    let name = if validation_result == ValidationResult::UnavailableEncrypted {
        KEY_LOSS_UNAVAILABLE_HISTOGRAM
    } else {
        KEY_LOSS_UNDECRYPTABLE_HISTOGRAM
    };
    histograms.record(name, sample(reporting_id));
}

/// `SuperEncryptedHashResult`. The values are persisted to logs and must not be
/// renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SuperEncryptedHashResult {
    Match = 0,
    Mismatch = 1,
    Missing = 2,
    /// The super encrypted hash could not be decrypted with the current key.
    Undecryptable = 3,
    /// The key the super encrypted hash was encrypted with is unavailable.
    Unavailable = 4,
}

/// `FilterEncryptedHashesRecursive`: copies the encrypted hashes of `src` into
/// `dest`, and only the dictionaries that contain one.
fn filter_encrypted_hashes_recursive(src: &Dict, dest: &mut Dict) {
    for (key, value) in src {
        let is_encrypted_key = key.ends_with("_encrypted_hash");

        if is_encrypted_key {
            dest.insert(key.clone(), value.clone());
        } else if let Value::Dict(sub_src) = value {
            let mut sub_dest = Dict::new();
            filter_encrypted_hashes_recursive(sub_src, &mut sub_dest);
            if !sub_dest.is_empty() {
                dest.insert(key.clone(), Value::Dict(sub_dest));
            }
        }
    }
}

/// The string under `key` in `dict`, if it is a string.
fn find_string<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
    dict.get(key).and_then(Value::as_str)
}

/// The state of a `PrefHashStoreImpl` that its transactions share.
struct Inner {
    pref_hash_calculator: PrefHashCalculator,
    features: FeatureList,
    histograms: Histograms,
    use_super_hmac: bool,
    use_super_encrypted_hash: bool,
}

impl Inner {
    /// `ComputeHmac(path, value)`: the legacy HMAC.
    fn compute_hmac(&self, path: &str, value: Option<&Value>) -> String {
        self.pref_hash_calculator.calculate_hmac(path, value)
    }

    /// `ComputeHmac(path, dict)`: the legacy HMAC of a dictionary.
    fn compute_hmac_dict(&self, path: &str, dict: Option<&Dict>) -> String {
        self.pref_hash_calculator.calculate_hmac_dict(path, dict)
    }

    /// `ComputeSplitHmacs`: the HMAC of each entry of a split preference, keyed
    /// by the entry's key.
    fn compute_split_hmacs(&self, path: &str, split_values: Option<&Dict>) -> Dict {
        let Some(split_values) = split_values else {
            return Dict::new();
        };

        let mut keyed_path = format!("{path}.");
        let common_part_length = keyed_path.len();

        let mut split_macs = Dict::new();
        for (key, split_value) in split_values {
            // Keep the common part of `keyed_path` and replace the key.
            keyed_path.truncate(common_part_length);
            keyed_path.push_str(key);

            split_macs.insert(
                key.clone(),
                Value::String(self.compute_hmac(&keyed_path, Some(split_value))),
            );
        }

        split_macs
    }

    /// `ComputeEncryptedHash(path, value, encryptor)`. Returns an empty string
    /// if encryption fails.
    fn compute_encrypted_hash(
        &self,
        path: &str,
        value: Option<&Value>,
        encryptor: &Encryptor,
    ) -> String {
        self.pref_hash_calculator
            .calculate_encrypted_hash(path, value, encryptor)
            .unwrap_or_default()
    }

    /// `ComputeEncryptedHash(path, dict, encryptor)`. Returns an empty string if
    /// encryption fails.
    fn compute_encrypted_hash_dict(
        &self,
        path: &str,
        dict: Option<&Dict>,
        encryptor: &Encryptor,
    ) -> String {
        self.pref_hash_calculator
            .calculate_encrypted_hash_dict(path, dict, encryptor)
            .unwrap_or_default()
    }

    /// `ComputeSplitEncryptedHashes`: the encrypted hash of each entry that can
    /// be encrypted.
    fn compute_split_encrypted_hashes(
        &self,
        path: &str,
        split_values: Option<&Dict>,
        encryptor: &Encryptor,
    ) -> Dict {
        let Some(split_values) = split_values else {
            return Dict::new();
        };

        let mut keyed_path = format!("{path}.");
        let common_part_length = keyed_path.len();

        let mut split_encrypted_hashes = Dict::new();
        for (key, split_value) in split_values {
            keyed_path.truncate(common_part_length);
            keyed_path.push_str(key);

            if let Some(encrypted_hash) = self.pref_hash_calculator.calculate_encrypted_hash(
                &keyed_path,
                Some(split_value),
                encryptor,
            ) {
                split_encrypted_hashes.insert(key.clone(), Value::String(encrypted_hash));
            }
        }
        split_encrypted_hashes
    }
}

/// `PrefHashStoreImpl`: stores preference hashes in a `HashStoreContents`.
pub struct PrefHashStoreImpl {
    inner: Rc<Inner>,
}

impl PrefHashStoreImpl {
    /// Constructs a PrefHashStoreImpl that calculates hashes using `seed`.
    ///
    /// The same `seed` must be used to load and validate previously stored
    /// hashes. `use_super_hmac` controls whether a Super HMAC is calculated and
    /// verified. `use_super_encrypted_hash` controls whether a Super Encrypted
    /// Hash is verified on startup.
    pub fn new(
        seed: impl AsRef<[u8]>,
        use_super_hmac: bool,
        use_super_encrypted_hash: bool,
        primitives: Rc<dyn Primitives>,
        features: FeatureList,
        histograms: Histograms,
    ) -> Self {
        let device_id = generate_device_id();
        Self {
            inner: Rc::new(Inner {
                pref_hash_calculator: PrefHashCalculator::new(seed, &device_id, primitives),
                features,
                histograms,
                use_super_hmac,
                use_super_encrypted_hash,
            }),
        }
    }
}

impl PrefHashStore for PrefHashStoreImpl {
    fn begin_transaction<'a>(
        &self,
        storage: &'a mut dyn HashStoreContents,
        encryptor: Option<Arc<Encryptor>>,
    ) -> Box<dyn PrefHashStoreTransaction + 'a> {
        Box::new(PrefHashStoreTransactionImpl::new(
            Rc::clone(&self.inner),
            storage,
            encryptor,
        ))
    }

    fn compute_hmac(&self, path: &str, value: Option<&Value>) -> String {
        self.inner.compute_hmac(path, value)
    }

    fn compute_split_hmacs(&self, path: &str, split_values: Option<&Dict>) -> Dict {
        self.inner.compute_split_hmacs(path, split_values)
    }

    fn compute_encrypted_hash(
        &self,
        path: &str,
        value: Option<&Value>,
        encryptor: &Encryptor,
    ) -> String {
        self.inner.compute_encrypted_hash(path, value, encryptor)
    }

    fn compute_encrypted_hash_dict(
        &self,
        path: &str,
        dict: Option<&Dict>,
        encryptor: &Encryptor,
    ) -> String {
        self.inner
            .compute_encrypted_hash_dict(path, dict, encryptor)
    }

    fn compute_split_encrypted_hashes(
        &self,
        path: &str,
        split_values: Option<&Dict>,
        encryptor: &Encryptor,
    ) -> Dict {
        self.inner
            .compute_split_encrypted_hashes(path, split_values, encryptor)
    }
}

/// `PrefHashStoreImpl::PrefHashStoreTransactionImpl`.
struct PrefHashStoreTransactionImpl<'a> {
    inner: Rc<Inner>,
    contents: &'a mut dyn HashStoreContents,
    encryptor: Option<Arc<Encryptor>>,

    super_hmac_valid: bool,
    super_hmac_dirty: bool,
    super_encrypted_hash_valid: bool,
    super_encrypted_hash_dirty: bool,
    super_encrypted_hash_mismatch: bool,
    /// The result of verifying the super encrypted hash at the start of this
    /// transaction. Only set if the store uses a super encrypted hash and an
    /// encryptor was provided.
    super_encrypted_hash_result: Option<SuperEncryptedHashResult>,
}

impl<'a> PrefHashStoreTransactionImpl<'a> {
    /// Constructs a transaction. Validates the super HMAC and the super
    /// encrypted hash that are stored in `contents`, as of the start of the
    /// transaction.
    fn new(
        inner: Rc<Inner>,
        contents: &'a mut dyn HashStoreContents,
        encryptor: Option<Arc<Encryptor>>,
    ) -> Self {
        let mut transaction = Self {
            inner,
            contents,
            encryptor,
            super_hmac_valid: false,
            super_hmac_dirty: false,
            super_encrypted_hash_valid: false,
            super_encrypted_hash_dirty: false,
            super_encrypted_hash_mismatch: false,
            super_encrypted_hash_result: None,
        };
        transaction.load_super_authenticators();
        transaction
    }

    fn load_super_authenticators(&mut self) {
        // Super HMAC validation is skipped if the outer store does not use it or
        // if the specific hash store contents implementation does not support it.
        if self.inner.use_super_hmac && self.contents.supports_super_authenticator() {
            let super_hmac = self.contents.get_super_hmac();
            if !super_hmac.is_empty() {
                self.super_hmac_valid = self.inner.pref_hash_calculator.validate_hmac_dict(
                    "",
                    self.contents.get_contents(),
                    &super_hmac,
                ) == ValidationResult::ValidHmac;
            }
        }

        // Load and validate the new Super Encrypted Hash if enabled and the
        // encryptor is available. `use_super_encrypted_hash` controls the
        // loading and verification. It is disabled for the unprotected store, and
        // stores such as the Windows registry do not support super
        // authenticators.
        let super_encrypted_hash_enabled =
            self.inner.use_super_encrypted_hash && self.contents.supports_super_authenticator();
        if !super_encrypted_hash_enabled {
            return;
        }
        let Some(encryptor) = self.encryptor.clone() else {
            return;
        };

        let super_encrypted_hash = self.contents.get_super_encrypted_hash();
        if super_encrypted_hash.is_empty() {
            self.super_encrypted_hash_result = Some(SuperEncryptedHashResult::Missing);
            return;
        }

        // Filter out legacy HMACs to compute the hash over encrypted hashes only.
        let filtered_dict = self.contents.get_contents().map(|contents| {
            let mut filtered_dict = Dict::new();
            filter_encrypted_hashes_recursive(contents, &mut filtered_dict);
            filtered_dict
        });
        if let Some(filtered_dict) = filtered_dict {
            let filtered_value = Value::Dict(filtered_dict);
            let result = self.inner.pref_hash_calculator.validate_encrypted_hash(
                "",
                Some(&filtered_value),
                &super_encrypted_hash,
                &encryptor,
            );
            if result == ValidationResult::ValidEncrypted {
                self.super_encrypted_hash_valid = true;
            } else if PrefHashCalculator::is_key_loss(result) {
                // The super encrypted hash can not be decrypted because the key is
                // unavailable or has changed. Treat it as missing rather than as a
                // mismatch, so that key loss alone does not make preferences
                // without an individual authenticator untrusted. This is no weaker
                // than the super encrypted hash being deleted.
                self.super_encrypted_hash_mismatch =
                    !should_treat_as_missing(result, &self.inner.features);
                self.super_encrypted_hash_result =
                    Some(if result == ValidationResult::UnavailableEncrypted {
                        SuperEncryptedHashResult::Unavailable
                    } else {
                        SuperEncryptedHashResult::Undecryptable
                    });
                return;
            } else {
                self.super_encrypted_hash_mismatch = true;
            }
        }

        self.super_encrypted_hash_result = Some(if self.super_encrypted_hash_valid {
            SuperEncryptedHashResult::Match
        } else {
            SuperEncryptedHashResult::Mismatch
        });
    }

    /// `ComputeSplitEncryptedHashes`'s entries for `path`, read from the store.
    /// `None` if there are none.
    fn get_split_encrypted_hashes(&self, path: &str) -> Option<BTreeMap<String, String>> {
        self.contents
            .get_split_pref_authenticators(&get_encrypted_hash_key(path))
    }

    /// `ShouldKeepEncryptedHashOnEncryptionFailure`.
    fn should_keep_encrypted_hash_on_encryption_failure(
        &self,
        path: &str,
        value: Option<&Value>,
        existing_encrypted_hash: &str,
        encryptor: &Encryptor,
    ) -> bool {
        let result = self.inner.pref_hash_calculator.validate_encrypted_hash(
            path,
            value,
            existing_encrypted_hash,
            encryptor,
        );
        if result == ValidationResult::ValidEncrypted {
            // The value is unchanged and its encrypted hash is still valid.
            return true;
        }
        // The existing hash can not be checked because its key is unavailable or
        // lost. With the legacy fallback disallowed, removing it can only leave an
        // HMAC-only value, which is reset on the next load whether or not it
        // changed. Keeping it resets the value only if it did change. Either way,
        // nothing is trusted without a valid encrypted hash. With the fallback
        // allowed, removing it lets a changed value heal through the legacy HMAC.
        PrefHashCalculator::is_key_loss(result)
            && self
                .inner
                .features
                .is_enabled(&tracked::DISALLOW_LEGACY_PREF_MAC_FALLBACK)
    }

    /// `CheckValueInternal`: the helper for `check_value`.
    fn check_value_internal(
        &self,
        path: &str,
        value: Option<&Value>,
        stored_encrypted_hash: Option<String>,
        stored_hmac: Option<String>,
        reporting_id: Option<usize>,
    ) -> ValueState {
        let disallow_legacy = self
            .inner
            .features
            .is_enabled(&tracked::DISALLOW_LEGACY_PREF_MAC_FALLBACK);

        if let Some(encryptor) = self.encryptor.as_deref() {
            // Priority 1: Check encrypted hash.
            if let Some(stored) = &stored_encrypted_hash {
                let result = self
                    .inner
                    .pref_hash_calculator
                    .validate_encrypted_hash(path, value, stored, encryptor);
                if result == ValidationResult::ValidEncrypted {
                    return ValueState::UNCHANGED_ENCRYPTED;
                }
                maybe_report_weak_hash(result, reporting_id, &self.inner.histograms);
                maybe_report_key_loss(result, reporting_id, &self.inner.histograms);
                // If the encrypted hash can not be decrypted because the key is
                // unavailable or has changed, the value can not be compared against
                // it. Treat it as if no encrypted hash was stored, which is no
                // weaker than the encrypted hash having been deleted.
                if !should_treat_as_missing(result, &self.inner.features) {
                    return if value.is_some() {
                        ValueState::CHANGED_ENCRYPTED
                    } else {
                        ValueState::CLEARED_ENCRYPTED
                    };
                }
            }
            // Priority 2: Fallback to legacy HMAC for healing.
            if !disallow_legacy {
                if let Some(stored) = &stored_hmac {
                    let result = self
                        .inner
                        .pref_hash_calculator
                        .validate_hmac(path, value, stored);
                    if result == ValidationResult::ValidHmac {
                        return ValueState::UNCHANGED_VIA_HMAC_FALLBACK;
                    }
                    return if value.is_some() {
                        ValueState::CHANGED_VIA_HMAC_FALLBACK
                    } else {
                        ValueState::CLEARED_VIA_HMAC_FALLBACK
                    };
                }
            }
        } else if let Some(stored) = &stored_hmac {
            // Encryptor is NOT available: legacy path.
            let result = self
                .inner
                .pref_hash_calculator
                .validate_hmac(path, value, stored);
            // If we fell through from encrypted (which was unusable), a valid HMAC
            // still means the value is UNCHANGED_HMAC.
            if result == ValidationResult::ValidHmac {
                return ValueState::UNCHANGED_HMAC;
            }
            return if value.is_some() {
                ValueState::CHANGED_HMAC
            } else {
                ValueState::CLEARED_HMAC
            };
        }

        // No usable authenticators found. This happens if there are none stored,
        // if only an encrypted hash is stored and there is no encryptor, or if the
        // encryptor is present but the encrypted hash is missing (or undecryptable
        // due to key loss) and the legacy fallback is disabled or no legacy HMAC
        // is stored.
        if value.is_none() {
            // A null value is always trusted if no usable authenticator is present.
            return ValueState::TRUSTED_NULL_VALUE;
        }

        // If we got here ONLY because an encrypted hash was present but unusable
        // (due to missing encryptor), treat the value as untrusted regardless of
        // the (potentially stale) super HMAC validity flag.
        if stored_encrypted_hash.is_some() && stored_hmac.is_none() && self.encryptor.is_none() {
            return ValueState::UNTRUSTED_UNKNOWN_VALUE;
        }

        // If the encryptor is present and fallback is disabled, but a legacy HMAC
        // was present (meaning an old or downgraded pref with no encrypted hash),
        // treat it as untrusted.
        if self.encryptor.is_some() && stored_hmac.is_some() && disallow_legacy {
            return ValueState::UNTRUSTED_UNKNOWN_VALUE;
        }

        // Otherwise (genuinely no authenticators stored), base trust on the
        // validity state of the super hash cached at the start of the transaction.
        // If the super encrypted hash was present but failed verification
        // (mismatch), do not trust the state even if the legacy super HMAC was
        // valid.
        if self.super_encrypted_hash_mismatch {
            return ValueState::UNTRUSTED_UNKNOWN_VALUE;
        }

        let is_trusted = if self.encryptor.is_some() && disallow_legacy {
            // When os_crypt is available and legacy fallback is disallowed, trust
            // must be anchored in the Super Encrypted Hash, not the forgeable
            // legacy Super HMAC.
            self.super_encrypted_hash_valid
        } else {
            self.super_hmac_valid || self.super_encrypted_hash_valid
        };

        if is_trusted {
            ValueState::TRUSTED_UNKNOWN_VALUE
        } else {
            ValueState::UNTRUSTED_UNKNOWN_VALUE
        }
    }

    /// `CheckSplitValueInternal`: the helper for `check_split_value`.
    #[allow(clippy::too_many_arguments)]
    fn check_split_value_internal(
        &self,
        path: &str,
        initial_split_value: Option<&Dict>,
        has_encrypted_hashes: bool,
        split_encrypted_hashes: &BTreeMap<String, String>,
        has_hmacs: bool,
        split_hmacs: &BTreeMap<String, String>,
        invalid_keys: &mut Vec<String>,
        reporting_id: Option<usize>,
    ) -> ValueState {
        debug_assert!(invalid_keys.is_empty());

        let is_initial_value_empty = initial_split_value.is_none_or(Dict::is_empty);
        let disallow_legacy = self
            .inner
            .features
            .is_enabled(&tracked::DISALLOW_LEGACY_PREF_MAC_FALLBACK);
        let mut only_unusable_encrypted_present = false;

        if let Some(encryptor) = self.encryptor.as_deref() {
            // The encryptor is available.
            if has_encrypted_hashes {
                // Priority 1: check split encrypted hashes.
                let mut current_encrypted = split_encrypted_hashes.clone();
                // Number of encrypted hashes that could not be decrypted due to key
                // loss, and whether any encrypted hash could be decrypted (valid or
                // not).
                let mut key_loss_count: usize = 0;
                let mut any_decrypted = false;
                if let Some(initial_split_value) = initial_split_value {
                    for (key, value) in initial_split_value {
                        match current_encrypted.remove(key) {
                            None => invalid_keys.push(key.clone()),
                            Some(stored) => {
                                let keyed_path = format!("{path}.{key}");
                                let validation_result =
                                    self.inner.pref_hash_calculator.validate_encrypted_hash(
                                        &keyed_path,
                                        Some(value),
                                        &stored,
                                        encryptor,
                                    );
                                if should_treat_as_missing(validation_result, &self.inner.features)
                                {
                                    key_loss_count += 1;
                                } else {
                                    any_decrypted = true;
                                }
                                if validation_result != ValidationResult::ValidEncrypted {
                                    maybe_report_weak_hash(
                                        validation_result,
                                        reporting_id,
                                        &self.inner.histograms,
                                    );
                                    maybe_report_key_loss(
                                        validation_result,
                                        reporting_id,
                                        &self.inner.histograms,
                                    );
                                    invalid_keys.push(key.clone());
                                }
                            }
                        }
                    }
                }
                for key in current_encrypted.keys() {
                    invalid_keys.push(key.clone());
                }

                // If none of the encrypted hashes could be decrypted because the key
                // is unavailable or has changed, treat the encrypted hashes as
                // missing and fall through to the legacy fallback below. This is no
                // weaker than all of the encrypted hashes for this preference having
                // been deleted. If any encrypted hash could be decrypted, the key is
                // not lost and the result stands, so that individual entries can not
                // be downgraded.
                if key_loss_count > 0 && !any_decrypted {
                    invalid_keys.clear();
                } else {
                    if invalid_keys.is_empty() {
                        return ValueState::UNCHANGED_ENCRYPTED;
                    }
                    return if is_initial_value_empty {
                        ValueState::CLEARED_ENCRYPTED
                    } else {
                        ValueState::CHANGED_ENCRYPTED
                    };
                }
            }

            // Priority 2: fall back to the legacy HMACs for healing.
            if !disallow_legacy && has_hmacs {
                let mut current_macs = split_hmacs.clone();
                if let Some(initial_split_value) = initial_split_value {
                    for (key, value) in initial_split_value {
                        let keyed_path = format!("{path}.{key}");
                        let is_valid = match current_macs.remove(key) {
                            Some(stored) => {
                                self.inner.pref_hash_calculator.validate_hmac(
                                    &keyed_path,
                                    Some(value),
                                    &stored,
                                ) == ValidationResult::ValidHmac
                            }
                            None => false,
                        };
                        if !is_valid {
                            invalid_keys.push(key.clone());
                        }
                    }
                }
                for key in current_macs.keys() {
                    invalid_keys.push(key.clone());
                }

                if invalid_keys.is_empty() {
                    return ValueState::UNCHANGED_VIA_HMAC_FALLBACK;
                }
                return if is_initial_value_empty {
                    ValueState::CLEARED_VIA_HMAC_FALLBACK
                } else {
                    ValueState::CHANGED_VIA_HMAC_FALLBACK
                };
            }
        } else if has_hmacs {
            // No encryptor: legacy-only path.
            let mut current_macs = split_hmacs.clone();
            if let Some(initial_split_value) = initial_split_value {
                for (key, value) in initial_split_value {
                    let keyed_path = format!("{path}.{key}");
                    let is_valid = match current_macs.remove(key) {
                        Some(stored) => {
                            self.inner.pref_hash_calculator.validate_hmac(
                                &keyed_path,
                                Some(value),
                                &stored,
                            ) == ValidationResult::ValidHmac
                        }
                        None => false,
                    };
                    if !is_valid {
                        invalid_keys.push(key.clone());
                    }
                }
            }
            for key in current_macs.keys() {
                invalid_keys.push(key.clone());
            }

            if invalid_keys.is_empty() {
                return ValueState::UNCHANGED_HMAC;
            }
            return if is_initial_value_empty {
                ValueState::CLEARED_HMAC
            } else {
                ValueState::CHANGED_HMAC
            };
        } else if has_encrypted_hashes {
            only_unusable_encrypted_present = true;
        }

        // No usable authenticators found. This happens if none are stored, if
        // only encrypted hashes are stored and there is no encryptor, or if the
        // encryptor is present but the encrypted hashes are missing (or all
        // undecryptable due to key loss) and the legacy fallback is disabled or no
        // legacy HMACs are stored.
        if is_initial_value_empty {
            return ValueState::UNCHANGED_HMAC;
        }

        if only_unusable_encrypted_present {
            return ValueState::UNTRUSTED_UNKNOWN_VALUE;
        }

        // If the encryptor is present and fallback is disabled, but legacy HMACs
        // were present (meaning old or downgraded split prefs with no encrypted
        // hashes), treat them as untrusted.
        if self.encryptor.is_some() && has_hmacs && disallow_legacy {
            return ValueState::UNTRUSTED_UNKNOWN_VALUE;
        }

        // Otherwise (genuinely no authenticators at all, or HMACs were checked and
        // failed), base trust on the validity state of the super hash cached at
        // the start of the transaction. If the super encrypted hash was present
        // but failed verification (mismatch), do not trust the state even if the
        // legacy super HMAC was valid.
        if self.super_encrypted_hash_mismatch {
            return ValueState::UNTRUSTED_UNKNOWN_VALUE;
        }

        let is_trusted = if self.encryptor.is_some() && disallow_legacy {
            // When os_crypt is available and legacy fallback is disallowed, trust
            // must be anchored in the Super Encrypted Hash, not the forgeable
            // legacy Super HMAC.
            self.super_encrypted_hash_valid
        } else {
            self.super_hmac_valid || self.super_encrypted_hash_valid
        };

        if is_trusted {
            ValueState::TRUSTED_UNKNOWN_VALUE
        } else {
            ValueState::UNTRUSTED_UNKNOWN_VALUE
        }
    }
}

impl Drop for PrefHashStoreTransactionImpl<'_> {
    /// Stores the super authenticators that changed during the transaction.
    fn drop(&mut self) {
        if !self.contents.supports_super_authenticator() {
            return;
        }

        let need_super_hmac = self.super_hmac_dirty && self.inner.use_super_hmac;
        let need_super_encrypted_hash = self.super_encrypted_hash_dirty
            && self.encryptor.is_some()
            && self.inner.use_super_encrypted_hash;

        if !need_super_hmac && !need_super_encrypted_hash {
            return;
        }

        if need_super_hmac {
            let super_hmac = self
                .inner
                .compute_hmac_dict("", self.contents.get_contents());
            self.contents.set_super_hmac(&super_hmac);
        }

        if need_super_encrypted_hash {
            let filtered_dict = self.contents.get_contents().map(|hashes_dict| {
                let mut filtered_dict = Dict::new();
                filter_encrypted_hashes_recursive(hashes_dict, &mut filtered_dict);
                filtered_dict
            });
            if let (Some(filtered_dict), Some(encryptor)) =
                (filtered_dict, self.encryptor.as_deref())
            {
                if !filtered_dict.is_empty() {
                    let super_encrypted_hash =
                        self.inner
                            .compute_encrypted_hash_dict("", Some(&filtered_dict), encryptor);
                    if !super_encrypted_hash.is_empty() {
                        self.contents
                            .set_super_encrypted_hash(&super_encrypted_hash);
                    }
                }
            }
        }

        self.inner
            .histograms
            .record(SUPER_AUTHENTICATOR_CALCULATED_HISTOGRAM, 1);
    }
}

impl PrefHashStoreTransaction for PrefHashStoreTransactionImpl<'_> {
    fn get_store_uma_suffix(&self) -> &'static str {
        self.contents.get_uma_suffix()
    }

    fn check_value(
        &self,
        path: &str,
        initial_value: Option<&Value>,
        reporting_id: Option<usize>,
    ) -> ValueState {
        // Attempt to retrieve both types of authenticator.
        let encrypted_hash = self.get_encrypted_hash(path);
        let hmac = self.get_hmac(path);
        self.check_value_internal(path, initial_value, encrypted_hash, hmac, reporting_id)
    }

    fn store_hmac(&mut self, path: &str, new_value: Option<&Value>) {
        let hmac = self.inner.compute_hmac(path, new_value);
        self.contents.set_atomic_pref_authenticator(path, &hmac);
        self.super_hmac_dirty = true;

        // Maintain dual stamping behavior: if the store is being updated, the
        // super encrypted hash should also be updated unconditionally if the
        // encryptor is available.
        if self.encryptor.is_some() {
            self.super_encrypted_hash_dirty = true;
        }
    }

    fn check_split_value(
        &self,
        path: &str,
        initial_split_value: Option<&Dict>,
        invalid_keys: &mut Vec<String>,
        reporting_id: Option<usize>,
    ) -> ValueState {
        // Attempt to retrieve both types of split authenticators.
        let split_encrypted = self.get_split_encrypted_hashes(path);
        let has_encrypted = split_encrypted.is_some();
        let split_encrypted = split_encrypted.unwrap_or_default();

        let split_macs = self.contents.get_split_pref_authenticators(path);
        let has_macs = split_macs.is_some();
        let split_macs = split_macs.unwrap_or_default();

        self.check_split_value_internal(
            path,
            initial_split_value,
            has_encrypted,
            &split_encrypted,
            has_macs,
            &split_macs,
            invalid_keys,
            reporting_id,
        )
    }

    fn store_split_hmac(&mut self, path: &str, split_value: Option<&Dict>) {
        self.contents.remove_authenticator(path);

        if let Some(split_value) = split_value {
            let split_macs = self.inner.compute_split_hmacs(path, Some(split_value));
            for (key, value) in &split_macs {
                if let Some(mac) = value.as_str() {
                    self.contents.set_split_pref_authenticator(path, key, mac);
                }
            }
        }
        self.super_hmac_dirty = true;
    }

    fn has_authenticator(&self, path: &str) -> bool {
        self.has_encrypted_hash(path)
            || self.contents.get_atomic_pref_authenticator(path).is_some()
            || self.contents.get_split_pref_authenticators(path).is_some()
    }

    fn import_auth_data(&mut self, path: &str, auth_data: &Value) {
        match auth_data {
            Value::String(_) => {
                // Legacy HMAC. Import it and clear any existing encrypted hash.
                self.contents.import_authenticator(path, auth_data);
                if self
                    .contents
                    .remove_authenticator(&get_encrypted_hash_key(path))
                {
                    self.super_encrypted_hash_dirty = true;
                }
            }
            Value::Dict(dict) => {
                // Handle the HMAC part.
                if let Some(hmac) = find_string(dict, IMPORT_HMAC_KEY) {
                    self.contents
                        .import_authenticator(path, &Value::String(hmac.to_owned()));
                } else {
                    // No "mac" key: clear any existing HMAC for this path.
                    self.contents.remove_authenticator(path);
                }

                // Handle the encrypted hash part, which uses the derived key.
                let encrypted_key = get_encrypted_hash_key(path);
                if let Some(encrypted_hash) = find_string(dict, IMPORT_ENCRYPTED_HASH_KEY) {
                    self.contents.import_authenticator(
                        &encrypted_key,
                        &Value::String(encrypted_hash.to_owned()),
                    );
                    if self.inner.use_super_encrypted_hash {
                        self.super_encrypted_hash_dirty = true;
                    }
                } else if self.contents.remove_authenticator(&encrypted_key)
                    && self.inner.use_super_encrypted_hash
                {
                    // No "encrypted_hash" key: clear any existing encrypted hash.
                    self.super_encrypted_hash_dirty = true;
                }
            }
            _ => return,
        }

        // If the store was considered valid, mark the super HMAC as dirty. The
        // C++ also tests whether anything changed, but both branches above mark
        // the super HMAC dirty whenever it is valid.
        if self.super_hmac_valid {
            self.super_hmac_dirty = true;
        }
    }

    fn clear_authenticators(&mut self, path: &str) {
        let mut changed = false;
        let encrypted_key = get_encrypted_hash_key(path);

        // Remove the atomic HMAC entry or the split HMAC dictionary at `path`.
        if self.contents.remove_authenticator(path) {
            changed = true;
        }

        // Remove the atomic encrypted hash entry or the split encrypted hash
        // dictionary at the derived key.
        if self.contents.remove_authenticator(&encrypted_key) {
            changed = true;
            self.super_encrypted_hash_dirty = true;
        }

        // Mark the super HMAC dirty only if something was actually removed and
        // the super HMAC was considered valid at the start of the transaction.
        if changed && self.super_hmac_valid {
            self.super_hmac_dirty = true;
        }
    }

    fn is_super_hmac_valid(&self) -> bool {
        self.super_hmac_valid
    }

    fn stamp_super_hmac(&mut self) -> bool {
        if !self.inner.use_super_hmac {
            return false;
        }
        self.super_hmac_dirty = true;
        self.super_hmac_valid = true;
        true
    }

    fn record_super_encrypted_hash_result(&self) {
        if let Some(result) = self.super_encrypted_hash_result {
            self.inner
                .histograms
                .record(SUPER_ENCRYPTED_HASH_RESULT_HISTOGRAM, result as i64);
        }
    }

    fn clear_encrypted_hash(&mut self, path: &str) {
        // Clear only the encrypted hash (atomic and split) using the derived key.
        if self
            .contents
            .remove_authenticator(&get_encrypted_hash_key(path))
            && self.super_hmac_valid
        {
            self.super_hmac_dirty = true;
        }
    }

    fn store_encrypted_hash(&mut self, path: &str, value: Option<&Value>) {
        let Some(encryptor) = self.encryptor.clone() else {
            return;
        };

        let encrypted_hash = self.inner.compute_encrypted_hash(path, value, &encryptor);
        let enc_key = get_encrypted_hash_key(path);

        // The computation returns an empty string on failure.
        if !encrypted_hash.is_empty() {
            // Calculation and encryption were successful, store it.
            self.contents
                .set_atomic_pref_authenticator(&enc_key, &encrypted_hash);
            self.super_hmac_dirty = true;
            self.super_encrypted_hash_dirty = true;
            return;
        }

        // Encryption is unavailable. Keep an existing encrypted hash if it is
        // still valid for `value`, or if removing it could only make things worse.
        if let Some(existing_encrypted_hash) = self.contents.get_atomic_pref_authenticator(&enc_key)
        {
            if self.should_keep_encrypted_hash_on_encryption_failure(
                path,
                value,
                &existing_encrypted_hash,
                &encryptor,
            ) {
                return;
            }
        }
        // Otherwise, ensure no (potentially old or empty) hash is stored.
        if self.contents.remove_authenticator(&enc_key) {
            self.super_hmac_dirty = true;
            self.super_encrypted_hash_dirty = true;
        }
    }

    fn store_split_encrypted_hash(&mut self, path: &str, split_value: Option<&Dict>) {
        // Encrypted hash requires the encryptor.
        let Some(encryptor) = self.encryptor.clone() else {
            return;
        };

        // Use the derived key for storing split encrypted hashes.
        let encrypted_hash_base_key = get_encrypted_hash_key(path);

        // Remember the existing split encrypted hashes, so that entries whose hash
        // can not be recomputed (encryption unavailable) can be kept.
        let existing_split_encrypted_hashes =
            self.get_split_encrypted_hashes(path).unwrap_or_default();

        // Also remove any existing single encrypted hash entry for the base path.
        self.contents.remove_authenticator(&encrypted_hash_base_key);

        if let Some(split_value) = split_value {
            let split_encrypted_hashes =
                self.inner
                    .compute_split_encrypted_hashes(path, Some(split_value), &encryptor);

            for (key, split_entry) in split_value {
                if let Some(split_encrypted_hash) =
                    split_encrypted_hashes.get(key).and_then(Value::as_str)
                {
                    // Store using the derived base key.
                    self.contents.set_split_pref_authenticator(
                        &encrypted_hash_base_key,
                        key,
                        split_encrypted_hash,
                    );
                    continue;
                }
                // Encryption is unavailable for this entry. See store_encrypted_hash.
                if let Some(existing) = existing_split_encrypted_hashes.get(key) {
                    if self.should_keep_encrypted_hash_on_encryption_failure(
                        &format!("{path}.{key}"),
                        Some(split_entry),
                        existing,
                        &encryptor,
                    ) {
                        self.contents.set_split_pref_authenticator(
                            &encrypted_hash_base_key,
                            key,
                            existing,
                        );
                    }
                }
            }
        }
        self.super_hmac_dirty = true;
        self.super_encrypted_hash_dirty = true;
    }

    fn get_encrypted_hash(&self, path: &str) -> Option<String> {
        self.contents
            .get_atomic_pref_authenticator(&get_encrypted_hash_key(path))
    }

    fn get_hmac(&self, path: &str) -> Option<String> {
        self.contents.get_atomic_pref_authenticator(path)
    }

    fn has_encrypted_hash(&self, path: &str) -> bool {
        let encrypted_key = get_encrypted_hash_key(path);
        self.contents
            .get_atomic_pref_authenticator(&encrypted_key)
            .is_some()
            || self
                .contents
                .get_split_pref_authenticators(&encrypted_key)
                .is_some()
    }
}

#[cfg(test)]
mod tests;
