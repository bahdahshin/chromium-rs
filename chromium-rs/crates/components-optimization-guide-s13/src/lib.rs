// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files of Chromium's `components/zucchini` ensemble matching
//! and of the model broker of `components/optimization_guide/core/model_execution`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/zucchini/ensemble_matcher.{h,cc}`: [`ensemble_matcher`].
//! - `components/zucchini/heuristic_ensemble_matcher.{h,cc}`:
//!   [`heuristic_ensemble_matcher`].
//! - `components/optimization_guide/core/model_execution/model_broker_client.{h,cc}`:
//!   [`model_broker_client`].
//! - `components/optimization_guide/core/model_execution/model_broker_impl.{h,cc}`:
//!   [`model_broker_impl`].
//!
//! ## Not ported
//!
//! - `components/zucchini/imposed_ensemble_matcher.{h,cc}` is not in this crate.
//!   It is ported in `components-update-client-s3`.
//! - The sessions of the broker are `SessionImpl` of
//!   `components-optimization-guide-s12`. The broker creates them through
//!   [`model_broker_client::SessionFactory`]. The broker tests use fakes of it,
//!   except the three tests that end with `ExecuteModel()` on a session, which
//!   use [`test_support::SessionImplFactory`]. `SessionImpl` cannot be a
//!   `dyn OnDeviceSession`, so its handle serves `execute_model()`, `add_context()`,
//!   `score()` and the accessors, and panics on the other calls.
//! - The mojo bad-message close is not in the mojo bindings of this workspace:
//!   the broker calls the `ReportBadMessageCallback` it is given.
//! - `LOG()` messages are not written, as in the rest of the workspace (see
//!   `chromium-base`). This covers the `LOG(INFO)` of
//!   `MatchingInfoOutTerse::OutputScores`, the `LOG(WARNING)` of `Trim()` and of
//!   the element search, and the other `LOG(INFO)` calls of the matcher. The
//!   verbose output is written.
//!
//! ## Tests not ported
//!
//! The tests of `model_broker_client_unittest.cc` and `model_broker_impl_unittest.cc`
//! that are not in the crate, with the reason for each: none.
//!
//! Three tests of `model_broker_client_unittest.cc` run through
//! `FakeManifestBroker` and `ScenarioBuilder` (`manifest_broker/test/`), which
//! are in no slice. Their ported versions, `reentrant_destruction_in_check_availability_callback`,
//! `check_availability_does_not_create_subscriber` and
//! `check_availability_reports_transient_error_detailed_reason`, use a fake of
//! `ManifestBrokerState` instead (see the next section).
//!
//! The tests that are written are in `model_broker_client::tests`,
//! `model_broker_client::unavailable_tests` and `model_broker_impl::tests`. The
//! three tests that end with `ExecuteModel()` on a session (the C++ names
//! `UnavailableDisconnectsOpenSessionsImmediately`,
//! `DrainingClientDisconnectInvalidatesSessions` and
//! `UnavailableDestroysDrainingClientsAndDisconnectsSessions`) run that check on
//! a real `SessionImpl` made with the options of the client. Its final status is
//! the error of the C++ `ResponseHolder`.
//!
//! ## Differences from the C++
//!
//! - [`heuristic_ensemble_matcher::HeuristicEnsembleMatcher`] takes the
//!   disassemblers as a [`components_zucchini_s1::element_detection::Disassemblers`]
//!   value. The C++ uses the disassemblers that are compiled in.
//! - The verbose output goes to the `std::io::Write` that the caller gives. The
//!   terse output (no stream) writes nothing, since the C++ writes it to the
//!   logging system only.
//! - The text of a `printf("%.5f")` is `{:.5}`. Infinity is the same in both,
//!   NaN is written as `NaN` by Rust and as `nan` by C++.
//! - `ModelBrokerClient` takes the [`FeatureList`] it reads at construction and
//!   keeps it. The C++ reads the process-wide feature list.
//! - The session environment (task queue, histograms, the bitmap converter, the
//!   response parser factory and the session factory) is one value,
//!   [`model_broker_client::SessionEnv`], passed to the broker and to its clients.
//! - Mojo calls to a remote are posted to the task queue of the session
//!   environment, so they run in order, after the caller has ended its borrows.
//!   The subscribers of a solution provider are kept in a map of this crate, with
//!   their ids, and a disconnect removes the subscriber from that map.
//! - `OnDeviceOptionsClientImpl::start_session` drops the pending receiver when
//!   there is no client, which closes the pipe. Callers check `should_use()`
//!   first.
//! - [`model_broker_client::ModelClient::new`] panics when the feature
//!   configuration or the model versions of its config cannot be read as their
//!   proto messages.
//! - Decoding a `ProtoWrapper` does not compare its proto name with the requested
//!   message type. The bytes are decoded as that type.
//! - `UsageTracker` is `components_omnibox_s2::usage_tracker::UsageTracker`, which
//!   has a `PrefService`. The broker takes it through the trait
//!   [`model_broker_impl::UsageTracker`], which that type implements. The priority
//!   is [`model_broker_impl::UsagePriority`], the type of the same crate.
//! - `ManifestBrokerState` (slice `components-optimization-guide-core-model-execution-manifest-broker-3`,
//!   no crate) is replaced in the three availability tests by a test-only fake,
//!   `FakeManifestState` in `model_broker_client::tests`. It has the eligibility
//!   rule of `ManifestSolutionFactory`: a use case that was not requested is
//!   `NoOnDeviceFeatureUsed`, and a requested one is `InsufficientDiskSpaceForCaches`
//!   when `is_free_disk_space_too_low_for_on_device_model_caches_build` of
//!   `components-optimization-guide-s9` holds for its free space. Asset downloads,
//!   the 10 second freshness of the disk space and the refresh timing are not
//!   modelled: the fake refreshes synchronously and reads the free space each time.
//! - The fake sessions of the tests do not run a model: their `execute_model` does
//!   nothing.
//! - The request of the session tests is [`test_support::ExampleRequest`], which
//!   has only `string_value` (field 2) of `ExampleForTestingRequest`. Its other
//!   fields are kept as unknown bytes. The C++ tests read only that field.
//! - In the session tests, [`test_support::SessionImplHandle`] keeps the token
//!   limits and the feature metadata of a session out of its `dyn` calls. Only
//!   the calls listed in the module are served.

pub mod ensemble_matcher;
pub mod heuristic_ensemble_matcher;
pub mod model_broker_client;
pub mod model_broker_impl;
#[cfg(test)]
mod test_support;
