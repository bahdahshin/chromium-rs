// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/sync/base`, and of the other
//! files of this slice.
//!
//! ## State
//!
//! This crate has not been accepted, because 15 of 21 C++ tests of the Nigori
//! encryption are not ported.
//!
//! ## C++ files covered
//!
//! - `components/sync/base`: `account_pref_utils`, `extensions_activity`,
//!   `pref_names`, `sync_invalidation_adapter`, in [`base`]
//! - `components/sync/engine`: `commit_contributor`, `cryptographer`,
//!   `cycle/entity_change_metric_recording`, `data_type_configurer`,
//!   `data_type_processor_metrics`, `keystore_keys_handler`, `net/url_translator`,
//!   `nudge_handler`, `polling_constants`, `required_passphrase_verifier`,
//!   `sync_access_token_fetcher` and `sync_string_conversions`, in [`engine`]
//! - `components/sync/invalidations`: `fcm_registration_token_observer` and
//!   `invalidations_listener`, in [`invalidations`]
//! - `components/sync/model/crypto`: `key_derivation_params` and `nigori`, in
//!   [`model::crypto`]
//! - `components/sync/nigori`: `nigori_local_change_processor` and
//!   `nigori_sync_bridge`, in [`nigori`]
//! - `components/sync/service`: `bookmark_sync_error_state`,
//!   `data_type_encryption_handler`, `device_statistics_request`, `sync_client`,
//!   `sync_engine_factory`, `sync_error`, `sync_token_status`,
//!   `trusted_vault_synthetic_field_trial`, and `glue/sync_transport_data_prefs`,
//!   in [`service`]
//! - `components/paint_preview/common/version`, in [`paint_preview_version`]
//! - `components/url_formatter/spoof_checks/idn_spoof_checker_types.h`, in
//!   [`idn_spoof_checker_types`]
//!
//! ## Not ported
//!
//! - `LOG`, `DLOG` and `DVLOG` calls. The `operator<<` streams of `NigoriStream`
//!   are ported as methods that append bytes.
//! - `LogUpdatesReceivedByProcessorHistogram` is declared in
//!   `data_type_processor_metrics.h`, but no file of the source tree defines it,
//!   so there is nothing to port.
//! - `SEQUENCE_CHECKER` in `SyncTransportDataPrefs`.
//! - `base::DefaultTickClock` and `base::Time::Now()`. Each function that reads
//!   the time takes a [`chromium_base::time::Clock`] instead.
//! - Classes that no crate of the tree has. The traits take them as associated
//!   types, so their owners name them: `CommitContribution`
//!   ([`engine::commit_contributor::CommitContributor`]),
//!   `DataTypeActivationResponse` ([`engine::data_type_configurer::DataTypeConfigurer`]),
//!   `EntityData` ([`nigori::nigori_local_change_processor::NigoriLocalChangeProcessor`],
//!   [`nigori::nigori_sync_bridge::NigoriSyncBridge`]), `SyncEngine`
//!   ([`service::sync_engine_factory::SyncEngineFactory`]), `IdentityManager` and
//!   `NetworkTimeTracker` ([`service::sync_client::SyncClient`]). `TrustedVaultClient`
//!   is in `components-trusted-vault-s1`, which this crate does not depend on.
//! - Implementations of `Primitives` and `SecureRandom`. The crate takes them as
//!   parameters.
//!
//! ## Tests not ported
//!
//! - `components/sync/model/crypto/nigori_unittest.cc`: `GetKeyName`,
//!   `GetKeyNameIsConstant`, `EncryptDifferentIv`, `DecryptNonAuthenticatedIvGolden`,
//!   `DecryptNonAuthenticatedIvGoldenWithFeatureEnabled`,
//!   `DecryptAuthenticatedIvGolden`, `EncryptDecrypt`, `EncryptDecryptEmptyString`,
//!   `CorruptedIv_FeatureDisabled`, `CorruptedIv_FeatureEnabled`,
//!   `DecryptNonAuthenticatedIvEncryptedDataWithFeatureEnabled`,
//!   `CorruptedCiphertext`, `ExportImport`,
//!   `CreateByDerivationShouldDeriveCorrectKeyUsingPbkdf2` and
//!   `CreateByDerivationShouldDeriveCorrectKeyUsingScrypt`. Their expected values
//!   are outputs of AES-CBC, HMAC-SHA256, PBKDF2 and scrypt. This crate takes those
//!   as [`crypto_s1::primitives::Primitives`], and the tree has no implementation of
//!   it that a test could use. The port does not write its own cryptography, so these
//!   tests wait for one. The other six tests of the file are ported, but they use
//!   a stand-in key derivation, so the real derivation and encryption output is
//!   not checked by this crate.
//!
//! ## Differences from the C++
//!
//! - `Nigori` takes the [`crypto_s1::primitives::Primitives`] and the random
//!   source at each call. The `kSyncNigoriAuthenticateIV` feature is read from a
//!   [`chromium_base::feature::FeatureList`] passed to `encrypt`, when each value is
//!   encrypted, as the C++ reads it then.
//! - The C++ `std::string` values that can hold any bytes (passwords, salts, keys,
//!   encrypted data, the bag of chips, invalidation payloads) are byte slices and
//!   vectors. The `Base64` text of the prefs is a `String`.
//! - `PrefService` getters return owned values, so the account getters return
//!   [`chromium_base::value::Value`] by value and not a pointer.
//! - `SyncTransportDataPrefs::ClearCurrentSyncingGaiaId(PrefService*)` is named
//!   `clear_current_syncing_gaia_id_pref`, since Rust does not allow the method and
//!   the function to share a name.
//! - An unknown `TrustedVaultAutoUpgradeExperimentGroup` type gives an invalid
//!   group, where the C++ `NOTREACHED()` is reached. The type comes from the
//!   server, so the port treats it as data.
//! - `GaiaIdHash` values of the prefs tests are the Gaia ID bytes, padded to 32
//!   bytes, since the tests check only that two accounts have different keys.
//! - The scrypt cost parameter of the tests is a thread-local value.
//! - `url_translator` uses the client name "Chromium", the name of a build without
//!   Google Chrome branding.
//! - `ExtensionsActivity` uses a `Mutex`, and its counts wrap, as `uint32_t` does.
//! - `pref_names` defines every name, including the ChromeOS-only and Windows
//!   names, since the constants do not depend on the platform.
//! - `SyncInvalidationAdapter::version` returns 0 for an unknown version in a build
//!   without debug assertions. The C++ `DCHECK` is a `debug_assert!`.
//! - The `UmaHistogramCustomTimes` and `UmaHistogramTimes` calls of
//!   `data_type_processor_metrics` and of `nigori` record the sample only, in
//!   milliseconds. The bucket ranges and bucket counts are not kept, since the
//!   [`chromium_base::metrics::Histograms`] stand-in does not have them.

pub mod base {
    pub mod account_pref_utils;
    pub mod extensions_activity;
    pub mod pref_names;
    pub mod sync_invalidation_adapter;
}

pub mod engine {
    pub mod commit_contributor;
    pub mod cryptographer;
    pub mod cycle {
        pub mod entity_change_metric_recording;
    }
    pub mod data_type_configurer;
    pub mod data_type_processor_metrics;
    pub mod keystore_keys_handler;
    pub mod net {
        pub mod url_translator;
    }
    pub mod nudge_handler;
    pub mod polling_constants;
    pub mod required_passphrase_verifier;
    pub mod sync_access_token_fetcher;
    pub mod sync_string_conversions;
}

pub mod invalidations {
    pub mod fcm_registration_token_observer;
    pub mod invalidations_listener;
}

pub mod model {
    pub mod crypto {
        pub mod key_derivation_params;
        pub mod nigori;
    }
}

pub mod nigori {
    pub mod nigori_local_change_processor;
    pub mod nigori_sync_bridge;
}

pub mod service {
    pub mod bookmark_sync_error_state;
    pub mod data_type_encryption_handler;
    pub mod device_statistics_request;
    pub mod glue {
        pub mod sync_transport_data_prefs;
    }
    pub mod sync_client;
    pub mod sync_engine_factory;
    pub mod sync_error;
    pub mod sync_token_status;
    pub mod trusted_vault_synthetic_field_trial;
}

pub mod idn_spoof_checker_types;
pub mod paint_preview_version;
