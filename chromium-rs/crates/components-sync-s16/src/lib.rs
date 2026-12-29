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
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Tests
//!
//! All 43 `TEST_F` cases of `components/sync/service/sync_service_crypto_unittest.cc`
//! are ported in [`sync_service_crypto`]'s test module, with the same inputs
//! and expected values. The fakes are in `sync_service_crypto/test_support.rs`:
//! a trusted vault client that keeps a server and queues its responses, a sync
//! engine that records its calls and holds its completion callbacks, and a
//! delegate that records its calls. The C++ `EXPECT_CALL` counts are checked as
//! deltas of the fake's call counts, and the histogram checks use a histogram
//! tester. One test is not from the C++ file: it covers
//! `is_encrypt_everything_enabled`.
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
//!   `Update()` calls `store_observer_` directly. Here the call is skipped
//!   when no store observer is set, or when the set one was dropped.
//! - `StreamModel::dump_state_for_testing` quotes the shared state data as
//!   JSON with lossy UTF-8 conversion. The C++ quotes the bytes as they are.
//! - The `root_event_id` of [`logging_parameters::LoggingParameters`] is a
//!   `Vec<u8>`, as the proto field is bytes.
//! - [`sync_service_crypto::SyncServiceCrypto`] does not call the trusted
//!   vault client re-entrantly. A client callback that runs before its call
//!   returns queues its continuation, which runs after the call has returned,
//!   so the client is not borrowed while the continuation runs.
//! - The completion of `get_is_recoverability_degraded` borrows the engine. If
//!   a client runs that callback inside an engine call, the borrow conflicts.
//!   The fake client does not do this: its callbacks run only when the test
//!   completes the request.
//! - `SyncEncryptionObserverProxy::OnCryptographerStateChanged` posts a task
//!   that does nothing. The C++ posts the call with a null cryptographer. The
//!   Rust observer trait takes a reference, which cannot be null, so the call
//!   itself is not made; the observer does nothing with it in either language.
//! - The fake client's shared key on enrollment is a deterministic byte vector
//!   (the counter repeated), not a random key. The fake does not complete
//!   requests on its own; a test completes them with
//!   `FakeClient::complete_all_pending_requests`.

pub mod logging_parameters;
pub mod stream_model;
pub mod sync_service_crypto;

#[cfg(test)]
pub mod stream_builder;
