// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the delivery, inference and manifest-broker files of
//! `components/optimization_guide/core` and the payments requests and the
//! shared database client that are listed with them.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//! - `components/optimization_guide/core/delivery/prediction_model_fetch_timer.h`
//! - `components/optimization_guide/core/delivery/prediction_model_fetch_timer.cc`,
//!   in [`prediction_model_fetch_timer`]
//! - `components/optimization_guide/core/inference/model_handler.h`, in
//!   [`model_handler`]
//! - `components/optimization_guide/core/model_execution/manifest_broker/solution_states.h`
//! - `components/optimization_guide/core/model_execution/manifest_broker/solution_states.cc`,
//!   in [`solution_states`]
//! - `components/optimization_guide/core/model_execution/manifest_broker/override_manifest_asset_manager_delegate.h`
//! - `components/optimization_guide/core/model_execution/manifest_broker/override_manifest_asset_manager_delegate.cc`,
//!   in [`override_manifest_asset_manager_delegate`]
//! - `components/autofill/core/browser/payments/payments_requests/get_iban_upload_details_request.h`
//! - `components/autofill/core/browser/payments/payments_requests/get_iban_upload_details_request.cc`,
//!   in [`get_iban_upload_details_request`]
//! - `components/autofill/core/browser/payments/payments_requests/select_challenge_option_request.h`
//! - `components/autofill/core/browser/payments/payments_requests/select_challenge_option_request.cc`,
//!   in [`select_challenge_option_request`]
//! - `components/autofill/core/browser/payments/payments_requests/update_virtual_card_enrollment_request.h`
//! - `components/autofill/core/browser/payments/payments_requests/update_virtual_card_enrollment_request.cc`,
//!   in [`update_virtual_card_enrollment_request`]
//! - `components/leveldb_proto/internal/shared_proto_database_client.h` and
//!   `.cc`, in [`shared_proto_database_client`]
//!
//! ## Not ported
//! - `shared_proto_database_client.h`: `GetInitCallback()` is declared in the
//!   header, and no file of the source tree defines it. It is not ported.
//! - `shared_proto_database_client.h`: the `is_corrupt_` member is declared, but
//!   neither the header nor the `.cc` reads or writes it. It is not kept.
//! - `DCHECK_CALLED_ON_VALID_SEQUENCE`, `SEQUENCE_CHECKER` and
//!   `DETACH_FROM_SEQUENCE` in both files. Each object runs on one
//!   [`chromium_base::task::TaskQueue`], so the checks have nothing to check.
//! - `TRACE_EVENT` in `model_handler.h`. The slice records no traces.
//! - The C++ test helpers `test_model_handler.h`, `test_model_executor.{h,cc}`
//!   and `test_optimization_guide_model_provider.{h,cc}` are not ported as
//!   files. The tests of `model_handler` use fakes with the same behaviour,
//!   which are written in that module.
//! - `ProtoDbType::LAST` is not in the Rust enum, see the differences below.
//!
//! ## Tests not ported
//!
//! All 12 TESTs of `model_handler_unittest.cc` and all 13 TESTs of
//! `shared_proto_database_client_unittest.cc` are ported with the same inputs
//! and expected values. Three differences apply:
//!
//! - The `ParsedSupportedFeaturesForLoadedModel` tests use a test message type
//!   with the one field of `optimization_guide.proto.Duration` that they read.
//!   The `MessageTypeName` trait is in another crate, and it has no impl for
//!   `Duration`, so this crate cannot write one for it.
//! - The shared database of `components-leveldb-proto-s2` hands out its own
//!   part of a client. The tests of `shared_proto_database_client` build this
//!   crate's client on the same LevelDB, after the shared database has
//!   initialized the client, and set its migration status from the callback.
//! - The tests use [`chromium_base::task::TaskQueue`] and a
//!   [`components_leveldb_proto_s1::leveldb::MemoryEnv`] in place of the
//!   `TaskEnvironment` and the temporary directory.
//!
//! ## Differences from the C++
//! - `base::FeatureList` is passed to the timer. `base::RandTimeDelta` takes
//!   the random source of the timer.
//! - The clock of the timer is the system clock, and `SetClockForTesting` takes
//!   an `Rc<dyn Clock>`.
//! - The payments requests take the Chrome major version as a constructor
//!   argument, since no crate has `version_info::GetMajorVersionNumberAsInt`.
//! - The override delegate takes the task queue that the C++ gets from
//!   `SequencedTaskRunner::GetCurrentDefault()`.
//! - The `base::CallbackListSubscription()` of `ListenForManifestReady` is an
//!   empty subscription of a list that nothing else holds.
//! - `u16` strings of the payments responses are `String`s.
//! - The keys of the shared database client are binary, so they are `Vec<u8>`
//!   in [`shared_proto_database_client::KeyPrefix`],
//!   [`shared_proto_database_client::LogicalKey`] and
//!   [`shared_proto_database_client::PhysicalKey`]. The prefix is `"%d_"` of the
//!   database type, as in C++.
//! - `SharedProtoDatabaseClient` is a [`components_leveldb_proto_s1::unique_proto_database::UniqueProtoDatabase`]
//!   that it owns, not a base class. Each C++ override forwards to it. The
//!   parent database is an `Rc`, which is the `scoped_refptr` of C++.
//! - The C++ `NOTREACHED()` of `Init` and `InitWithDatabase` is a panic.
//! - The obsolete client list is a slice without the `LAST` entry. The C++
//!   `nullptr` is `None`. The list is per thread, as the tests run on several.
//! - A load that gets no keys or entries (`None`) passes `None` on, without
//!   the prefix stripping. The C++ code reads the list directly, and never
//!   gets a null list from its database.
//! - `GetSharedDatabaseInitStatusAsync` takes the calling queue, where C++ uses
//!   the current sequence.
//! - `ModelHandler` takes the model provider as an `Rc<P>`, the executor as a
//!   `Box<dyn ModelExecutor>` that the handler keeps in an `Rc`, the reply task
//!   queue and the histograms as arguments. The executor is dropped on the
//!   model task queue, which is where `DeleteSoon` drops it in C++.
//! - The executor of `ModelHandler` runs its callback while it is borrowed.
//!   The handler therefore posts each reply to the reply task queue, as the C++
//!   executor does, so that a callback may use the handler.
//! - The observer that the provider holds is a separate object with a `Weak`
//!   reference to the handler's shared state. The handler is not registered
//!   itself, so the provider does not keep it alive.
//! - `OnceClosureList` is a `Vec` of callbacks that run once at the next model
//!   update. A callback that is added while the callbacks run waits for the
//!   next update.
//! - `base::CancelableTaskTracker` is ported as
//!   [`cancelable_task_tracker::CancelableTaskTracker`], with the part that the
//!   handler uses. Its tasks have no `TaskId`. Dropping it cancels its tasks.
//! - The output of an execution and the inputs of a batch are passed by value.
//!   C++ passes a const reference. A batch's inputs are owned by the task that
//!   runs the batch.
//! - The latency histograms record milliseconds, from
//!   [`chromium_base::metrics::Histograms`], where C++ records through
//!   `UmaHistogramMediumTimes`.

pub mod cancelable_task_tracker;
pub mod get_iban_upload_details_request;
pub mod model_handler;
pub mod override_manifest_asset_manager_delegate;
pub mod prediction_model_fetch_timer;
pub mod select_challenge_option_request;
pub mod shared_proto_database_client;
pub mod solution_states;
#[cfg(test)]
mod test_pref_store;
pub mod update_virtual_card_enrollment_request;
