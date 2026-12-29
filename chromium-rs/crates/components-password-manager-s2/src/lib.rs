// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part 2 of Chromium's `components/password_manager/core/browser`.
//!
//! The modules are under [`browser`], with the same layout as the C++ directory.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! Every function of these files is ported, except `CanStartLeakCheck` and
//! `IsURLBlockedByPolicy` in `leak_detection/leak_detection_check.h` (see "Not
//! ported"). The entries are in `PORTED.tsv`.
//!
//! - `actor_login/actor_login_permission_service.h`
//! - `actor_login/actor_login_types.{h,cc}`
//! - `actor_login/federated_permission.{h,cc}`
//! - `actor_login/internal/actor_login_credentials_fetcher.h`
//! - `actor_login/internal/actor_login_permission_cleaning_service.h`
//! - `actor_login/internal/actor_login_web_content_interface.h`
//! - `generation/password_requirements_spec_fetcher.h`
//! - `generation/password_requirements_spec_printer.{h,cc}`
//! - `hash_password_manager.{h,cc}`
//! - `hsts_query.{h,cc}`
//! - `http_auth_manager.h`
//! - `import/csv_field_parser.{h,cc}`
//! - `import/csv_password.{h,cc}`
//! - `import/csv_password_sequence.{h,cc}`
//! - `import/import_results.{h,cc}`
//! - `leak_detection/bulk_leak_check_delegate_interface.h`
//! - `leak_detection/leak_detection_check.h`
//! - `leak_detection/single_lookup_response.{h,cc}`
//! - `password_change/password_change_credentials_provider.h`
//! - `password_hash_data.{h,cc}`
//! - `password_manager_setting.h`
//! - `password_manager_settings_service.h`
//!
//! ## Not ported
//!
//! - `CanStartLeakCheck` and `IsURLBlockedByPolicy` (`leak_detection_check.h`):
//!   their definitions are in `leak_detection_check.cc`, which is not in the
//!   source tree. The trait `LeakDetectionCheck` declares `can_start_leak_check`
//!   without a body, so the allowlist check is not here.
//! - Implementations of the interfaces: `HttpAuthManagerImpl`,
//!   `PasswordRequirementsSpecFetcherImpl`, the `LeakDetectionCheck` subclasses
//!   and the actor login services are in files outside this slice.
//! - Logging (`SavePasswordProgressLogger`, `LeakDetectionCheck`'s logger
//!   parameter) and `DCHECK`s are not ported. Panics stand in for `CHECK`.
//! - `PasswordForm`, `PasswordFormManager`, `PasswordManagerClient`,
//!   `LeakDetectionInitiator`, `LeakCheckCredential` and `HttpAuthObserver` have
//!   no crate here. The interfaces use associated types for them.
//!
//! ## Tests not ported
//!
//! - `generation/password_requirements_spec_fetcher_unittest.cc`: six tests
//!   (`PasswordRequirementsSpecFetcherTest.FetchData`, `.FetchDataInterleaved`,
//!   `.FetchDataWithoutURLLoaderFactory`,
//!   `.StopDispatchingBatchedCallbacksWhenDestroyedOnComplete`,
//!   `.StopDispatchingBatchedCallbacksWhenDestroyedOnError`,
//!   `.StopDispatchingBatchedCallbacksWhenDestroyedOnTimeout`). They test
//!   `PasswordRequirementsSpecFetcherImpl` (`generation/password_requirements_spec_fetcher_impl.cc`),
//!   which is in no crate (not in `INDEX.tsv`), and they need a URL loader factory.
//! - `http_auth_manager_unittest.cc`: twelve tests (`HttpAuthManagerReauthTest`:
//!   `HttpAuthFillingReauthNotRequired`, `HttpAuthFillingReauthSuccess`,
//!   `HttpAuthFillingReauthFailure`, `HttpAuthFillingReauthOriginMismatch`,
//!   `CrossOriginLeakViaStaleBiometricObserver`,
//!   `HttpAuthFillingReauthMessageUsesChallengerOrigin`; `HttpAuthManagerTest`:
//!   `HttpAuthSaving`, `UpdateLastUsedTimeWhenSubmittingSavedCredentials`,
//!   `DontSaveEmptyPasswords`, `NavigationWithoutSubmission`,
//!   `NavigationWhenMatchingNotReady`, `FillingDisabled`). They test
//!   `HttpAuthManagerImpl` (`http_auth_manager_impl.cc`), which is in no crate,
//!   and they need `PasswordFormManager`, which has no crate.
//!
//! All other tests are ported: `password_hash_data_unittest.cc`,
//! `import/csv_field_parser_unittest.cc`, `import/csv_password_sequence_unittest.cc`
//! and `hash_password_manager_unittest.cc` (including
//! `EnterprisePasswordHashesAreMigratedToLocalState`). `hsts_query_unittest.cc` is
//! ported with a fake network context in place of the real one, so its two tests
//! check what the query does with each answer, not the HSTS state.
//!
//! ## Differences from the C++
//!
//! - Interfaces that the C++ code declares with virtual methods are traits. The
//!   types from other crates that they name are associated types, and the
//!   callbacks are boxed `FnOnce` values.
//! - `SubtlePassKey`, the random bytes and the clock are passed in
//!   (`Primitives`, `SecureRandom` and `Clock`) instead of being global.
//!   `HashPasswordManager::new` takes them.
//! - `PasswordHashData` hashes the UTF-16 code units as little-endian bytes, as
//!   the C++ code does on little-endian machines.
//! - A stored value that is not UTF-8, or cannot be decrypted, reads as empty.
//!   The C++ code keeps the bytes.
//! - Preference services are `Option` references set with `set_prefs` and
//!   `set_local_prefs`. A missing service panics where the C++ code `CHECK`s it.
//! - `HstsReply` runs the error result from `Drop` directly, not as a posted
//!   task, when the reply is dropped without an answer. The C++ drop handler of
//!   `HSTSCallbackHelper` also reports the error when the reply is destroyed.
//! - The `FederatedPermission` comparison asserts that the credential is a
//!   federated one, and returns false when it has no federation details.
//! - `base::Time` is a `chromium_base::time::Time` read from a `Clock`. The last
//!   sign-in time is stored in seconds since the Unix epoch, with the fraction,
//!   as `InSecondsFSinceUnixEpoch` gives it.
//! - The CSV parsers (`CSVFieldParser`, `CSVPasswordSequence`) take `&str`, so
//!   their input must be UTF-8. The C++ code takes the bytes of the file, which
//!   may hold anything. The caller must check the file first.
//! - `OnPasswordFormSubmitted` and the other `HttpAuthManager` methods take
//!   the observer and the form as parameters of the associated types.

pub mod browser;
