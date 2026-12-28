// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files:
//!
//! - `components/feed/core/v2/public/logging_parameters.{h,cc}`:
//!   [`logging_parameters`].
//! - `components/feed/core/v2/stream_model/ephemeral_change.{h,cc}`:
//!   [`stream_model::ephemeral_change`].
//! - `components/feed/core/v2/stream_model.{h,cc}`: [`stream_model`].
//! - `components/sync/service/sync_service_crypto.{h,cc}`:
//!   [`sync_service_crypto`].
//!
//! The file `components/feed/core/v2/test/stream_builder.{h,cc}` is ported as
//! the test-only module [`stream_builder`].
//!
//! ## State
//!
//! This crate has not been accepted, because 43 C++ tests of the sync service
//! crypto class are not ported.
//!
//! ## Not ported
//!
//! - `SyncEncryptionObserverProxy::OnCryptographerStateChanged` does not
//!   forward its call. The C++ proxy passes a null cryptographer, and the Rust
//!   observer trait takes a reference, which cannot be null. The target
//!   `SyncServiceCrypto::on_cryptographer_state_changed` does nothing with the
//!   call, so the observable behaviour is the same, but the call is not
//!   posted.
//!
//! ## Tests not ported
//!
//! - `components/sync/service/sync_service_crypto_unittest.cc`: these 43
//!   `TEST_F` cases are not ported yet. They are still to be written, with
//!   these fakes, which are also not written yet: a trusted vault client that
//!   queues its responses and keeps a server (the C++ `FakeTrustedVaultClient`
//!   of `components/trusted_vault/test`, whose source is in the tree), a sync
//!   engine that records its calls and holds its completion callbacks (the C++
//!   `MockSyncEngine`), a delegate, and the Nigori keys for the passphrase
//!   verifier (through `NigoriFactory`, with `crypto_s1::reference` as the
//!   primitives in tests). The histogram checks need a histogram tester. The
//!   cases are:
//!
//!   ShouldRequireNoUserAction, ShouldSetUpNewCustomPassphrase,
//!   ShouldExposePassphraseRequired, ShouldHandleKeystoreKeysRequired,
//!   ShouldHandleKeystoreKeysAcceptedAfterPassphraseRequired,
//!   ShouldStoreBootstrapTokenBeforeReconfiguringDataTypes,
//!   ShouldSetupDecryptionWithBootstrapToken,
//!   ShouldSetupDecryptionWithBootstrapTokenUponEngineInitialization,
//!   ShouldIgnoreNotMatchingBootstrapToken,
//!   ShouldIgnoreCorruptedBootstrapToken,
//!   ShouldReadValidTrustedVaultKeysFromClientBeforeInitialization,
//!   ShouldRecordTrustedVaultAddKeysSuccessfullyHistogram,
//!   ShouldReadValidTrustedVaultKeysFromClientAfterInitialization,
//!   ShouldReadNoTrustedVaultKeysFromClientAfterInitialization,
//!   ShouldReadInvalidTrustedVaultKeysFromClient,
//!   ShouldFollowKeyRotationDueToSecondFetch,
//!   ShouldRefetchTrustedVaultKeysWhenChangeObserved,
//!   ShouldDeferTrustedVaultKeyFetchingWhenChangeObservedWhileOngoingFetch,
//!   ShouldDeferTrustedVaultKeyFetchingWhenChangeObservedWhileOngoingRefetch,
//!   ShouldNotGetRecoverabilityIfKeystorePassphraseUsed,
//!   ShouldNotReportDegradedRecoverabilityUponInitialization,
//!   ShouldReportDegradedRecoverabilityUponInitialization,
//!   ShouldReportDegradedRecoverabilityUponChange,
//!   ShouldStopReportingDegradedRecoverabilityUponChange,
//!   ShouldReportDegradedRecoverabilityUponRetrieval,
//!   ShouldClearDegradedRecoverabilityIfCustomPassphraseIsSet,
//!   ShouldIgnoreDegradedRecoverabilityRequestCompletionAfterReset,
//!   ShouldIgnoreFetchKeysCompletionAfterReset,
//!   ShouldDelegateIsTrustedVaultEnrollmentPossibleToClient,
//!   ShouldCoalesceConcurrentIsTrustedVaultEnrollmentPossibleCalls,
//!   ShouldReportTrustedVaultEnrollmentNotPossibleWhenUserActionRequired,
//!   ShouldReportTrustedVaultEnrollmentNotPossibleWhenUserActionBecomesRequiredWhileCanEnrollInFlight,
//!   ShouldReportTrustedVaultEnrollmentNotPossibleWhenPassphraseTypeChangesWhileCanEnrollInFlight,
//!   ShouldResolveIsTrustedVaultEnrollmentPossibleWithSyncResetOnReset,
//!   ShouldEnrollAndSetTrustedVaultEncryptionPassphrase,
//!   ShouldCoalesceConcurrentEnrollInTrustedVaultCalls,
//!   ShouldFailEnrollWhenUserActionRequired,
//!   ShouldFailEnrollWhenUserActionBecomesRequiredWhileClientEnrollmentInFlight,
//!   ShouldFailEnrollWhenPassphraseTypeChangesWhileClientEnrollmentInFlight,
//!   ShouldFailEnrollWhenClientEnrollmentFails,
//!   ShouldFailEnrollWhenResetWhileClientEnrollmentInFlight,
//!   ShouldFailEnrollWhenSetTrustedVaultEncryptionPassphraseFails,
//!   ShouldFailEnrollWhenResetWhileSetTrustedVaultEncryptionPassphraseInFlight
//!
//! All other C++ tests of the four files are ported: the two tests of
//! `logging_parameters_unittest.cc` and the 22 tests of `stream_model_unittest.cc`.
//!
//! ## Differences from the C++
//!
//! - `SyncServiceCrypto` is always held in an `Rc`, because it registers
//!   itself with the trusted vault client. Its callbacks hold a `Weak` to it.
//!   `Reset` invalidates them with an epoch counter, as the C++ weak pointers
//!   are invalidated.
//! - The C++ `SequencedTaskRunner::GetCurrentDefault()` is the
//!   [`chromium_base::task::TaskQueue`] passed to `SyncServiceCrypto::new`.
//! - The engine is a [`sync_service_crypto::CryptoSyncEngine`], which every
//!   [`components_sync_s14::engine::sync_engine::SyncEngine`] implements.
//! - `GetFeedConfig().send_signed_out_session_logs` is passed to
//!   `make_logging_parameters` as an argument.
//! - `StreamModel` holds its store observer and the observers of the UI
//!   weakly and `Rc`-shared. A dropped observer is no longer called. The C++
//!   `Update()` calls `store_observer_` without a null check. Here the call is
//!   skipped when no store observer is set.
//! - `StreamModel::dump_state_for_testing` quotes the shared state data as
//!   JSON with lossy UTF-8 conversion. The C++ quotes the bytes as they are.
//! - The `root_event_id` of [`logging_parameters::LoggingParameters`] is a
//!   `Vec<u8>`, as the proto field is bytes.

pub mod logging_parameters;
pub mod stream_model;
pub mod sync_service_crypto;

#[cfg(test)]
pub mod stream_builder;
