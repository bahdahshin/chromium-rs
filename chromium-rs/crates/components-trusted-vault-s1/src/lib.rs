// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of Chromium's `components/trusted_vault` (the standalone trusted
//! vault client and storage interfaces, the server constants, and the key
//! types), and of the `components/omnibox` files that are in this slice.
//!
//! C++ files covered:
//!
//! - `components/trusted_vault/features.h` and `features.cc` as [`features`]
//! - `components/trusted_vault/product_key_and_version.h` and `.cc` as
//!   [`product_key_and_version`]
//! - `components/trusted_vault/proto_string_bytes_conversion.h` and `.cc` as
//!   [`proto_string_bytes_conversion`]
//! - `components/trusted_vault/trusted_vault_key_and_version.h` and `.cc` as
//!   [`trusted_vault_key_and_version`]
//! - `components/trusted_vault/trusted_vault_server_constants.h` and `.cc` as
//!   [`trusted_vault_server_constants`]
//! - `components/trusted_vault/standalone_trusted_vault_server_constants.h`
//!   and `.cc` as [`standalone_trusted_vault_server_constants`]
//! - `components/trusted_vault/standalone_trusted_vault_storage.h` as
//!   [`standalone_trusted_vault_storage`]
//! - `components/trusted_vault/trusted_vault_access_token_fetcher.h` as
//!   [`trusted_vault_access_token_fetcher`]
//! - `components/trusted_vault/trusted_vault_client.h` as [`trusted_vault_client`]
//! - `components/omnibox/browser/actions/omnibox_action_concepts.h` as
//!   [`omnibox_action_concepts`]
//! - `components/omnibox/browser/actions/omnibox_pedal_concepts.h` as
//!   [`omnibox_pedal_concepts`]
//! - `components/omnibox/browser/autocomplete_controller_config.h` as
//!   [`autocomplete_controller_config`]
//! - `components/omnibox/browser/autocomplete_enums.h` as [`autocomplete_enums`]
//! - `components/omnibox/browser/autocomplete_i18n.h` as [`autocomplete_i18n`]
//! - `components/omnibox/browser/autocomplete_provider_listener.h` as
//!   [`autocomplete_provider_listener`]
//! - `components/omnibox/browser/omnibox_pref_names.h` as [`omnibox_pref_names`]
//! - `components/omnibox/browser/omnibox_triggered_feature_service.h` and `.cc`
//!   as [`omnibox_triggered_feature_service`]
//! - `components/omnibox/browser/url_prefix.h` and `.cc` as [`url_prefix`]
//! - `components/omnibox/common/input_state.h` and `.cc` as [`input_state`]
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `features.cc`: `kTrustedVaultRefreshStalePreEnrollmentKey` is compiled
//!   only for Android, so it is not here.
//! - `CoreAccountInfo` and `LocalRecoveryFactorType` are in headers that no
//!   crate has. `signin::AccessTokenInfo` is in `components-signin-s1`, which
//!   this crate does not depend on. The traits take these types as associated
//!   types, which the caller chooses.
//! - `base::FunctionRef` is `&mut dyn FnMut`, and `base::OnceCallback` is
//!   `Box<dyn FnOnce>`.
//! - `base::CheckedObserver` is not needed: observers are `Rc`s, and an
//!   `ObserverList` of `chromium_base` skips an observer once it is dropped.
//! - `input_state.cc`: `EstimateMemoryUsage`, which is four overloads for the
//!   configs and the `InputState` method. They use
//!   `base::trace_event::EstimateMemoryUsage`, which is not ported. Its values
//!   depend on the capacities and sizes of C++ containers, so they cannot be
//!   reproduced by a Rust port. These functions are `missing`.
//! - `AutocompleteProvider` is not in a crate yet, so
//!   [`autocomplete_provider_listener::AutocompleteProviderListener`] takes it
//!   as a type parameter.
//! - `OmniboxEventProto::Feature_MIN` and `Feature_MAX` are constants here.
//! - The `DCHECK` in the `URLPrefix` constructor, that the prefix is lower
//!   case, is not made.
//!
//! ## Tests not ported
//!
//! - `components/trusted_vault/standalone_trusted_vault_server_constants_unittest.cc`:
//!   the first test checks the length of the key with
//!   `SecureBoxKeyPair::GenerateRandom()`, which is not ported. Here the
//!   length is written as 65 bytes, the length of an uncompressed P-256 point.
//!   The rest of that test is ported.
//! - `components/trusted_vault/proto_string_bytes_conversion_unittest.cc`,
//!   `trusted_vault_key_and_version_unittest.cc`,
//!   `trusted_vault_server_constants_unittest.cc` and
//!   `standalone_trusted_vault_server_constants_unittest.cc` are ported in the
//!   `tests` modules of their files.
//! - `components/omnibox/browser/omnibox_triggered_feature_service_unittest.cc`,
//!   `url_prefix_unittest.cc` and `common/input_state_unittest.cc` are ported in
//!   the `tests` modules of their files. The `url_prefix` test uses a
//!   lower-casing `TextServices` in place of ICU, which the test cases need
//!   for ASCII input only.
//!
//! ## Differences from the C++
//!
//! - A protobuf `bytes` field is a `Vec<u8>` in `chromium-proto`, so
//!   `AssignBytesToProtoString` takes a `Vec<u8>` in place of `std::string`.
//! - `GetTrustedVaultKeysWithVersions` uses wrapping arithmetic for the key
//!   versions.
//! - GURLs are built with `url_parse_s1::gurl`, whose default parser has no
//!   IDNA support.
//! - The `CHECK`s of the URL functions are `assert!`s, with a `# Panics`
//!   note on each function.
//! - `URLPrefix::GetInlineAutocompleteOffset` returns `None` where C++ returns
//!   `std::u16string::npos`.
//! - `OmniboxTriggeredFeatureService::Features` is a sorted set of the feature
//!   values, not a bit set over `Feature_MIN` to `Feature_MAX`. Both hold the
//!   same values.
//! - `RecordToLogs` returns the two sets, where C++ writes two out parameters.
//! - `TrustedVaultClient` takes its callbacks as boxed `FnOnce` values and its
//!   observers as `Rc` trait objects. `AutocompleteProviderListener` takes the
//!   provider as an `Option` reference, with no callback.
//! - `SimpleCaseInsensitiveCompareUCS2` is a struct with a `call` method that
//!   takes the case mapping from [`autocomplete_i18n::UToLower`].

pub mod autocomplete_controller_config;
pub mod autocomplete_enums;
pub mod autocomplete_i18n;
pub mod autocomplete_provider_listener;
pub mod features;
pub mod input_state;
pub mod omnibox_action_concepts;
pub mod omnibox_pedal_concepts;
pub mod omnibox_pref_names;
pub mod omnibox_triggered_feature_service;
pub mod product_key_and_version;
pub mod proto_string_bytes_conversion;
pub mod standalone_trusted_vault_server_constants;
pub mod standalone_trusted_vault_storage;
pub mod trusted_vault_access_token_fetcher;
pub mod trusted_vault_client;
pub mod trusted_vault_key_and_version;
pub mod trusted_vault_server_constants;
pub mod url_prefix;
