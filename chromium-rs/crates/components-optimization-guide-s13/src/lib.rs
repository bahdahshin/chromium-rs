// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files of Chromium's `components/zucchini` ensemble matching
//! and of the model broker of `components/optimization_guide/core/model_execution`.
//!
//! ## State
//!
//! This crate has not been accepted, because the last check of three C++ tests
//! needs the session class of `components-optimization-guide-s12`.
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
//! - `components/zucchini/imposed_ensemble_matcher.{h,cc}` is in no slice of
//!   this crate.
//! - The sessions of the broker (`SessionImpl`, `session_impl.cc`) are in
//!   `components-optimization-guide-s12`, which does not port them yet. The
//!   broker creates sessions through [`model_broker_client::SessionFactory`],
//!   and the tests use a fake of it.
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
//! that are not in the crate, with the reason for each:
//!
//! - `ModelBrokerClientTest` tests that run through `FakeManifestBroker` and
//!   `ScenarioBuilder` (`manifest_broker/test/`). The fixture drives
//!   `ManifestBrokerState`, whose implementation file
//!   `manifest_broker/manifest_broker_state.cc` is in no slice, and the fixture
//!   files of `manifest_broker/test/` are in no slice either. The tests are
//!   `ReentrantDestructionInCheckAvailabilityCallback`,
//!   `CheckAvailabilityDoesNotCreateSubscriber`,
//!   `CheckAvailabilityRejectsUnknownUseCase`,
//!   `CheckAvailabilityReportsTransientErrorDetailedReason`,
//!   `CheckAvailabilityToolUseMatchesModelClient`,
//!   `BrokerDestructionWithQueuedCheckAvailability`, `PendingClient`,
//!   `ReadyWithSetupClient`, `ReadyWithUseCaseClient`, `GetConfigNulloptWhenNotSet`
//!   and `UnavailableAdaptationRejectsSession`.
//! - `UnavailableDisconnectsOpenSessionsImmediately`,
//!   `DrainingClientDisconnectInvalidatesSessions` and
//!   `UnavailableDestroysDrainingClientsAndDisconnectsSessions` are ported up to
//!   their last check. That check calls `ExecuteModel()` on a session and expects
//!   it to fail. The call runs `SessionImpl::ExecuteModel` (`session_impl.cc`,
//!   in the slice of `components-optimization-guide-s12`, not ported there yet),
//!   so the check is missing from these three tests.
//!
//! The tests that are written are in `model_broker_client::tests`,
//! `model_broker_client::unavailable_tests` and `model_broker_impl::tests`.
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
//! - The fake sessions of the tests do not run a model: their `execute_model` does
//!   nothing.

pub mod ensemble_matcher;
pub mod heuristic_ensemble_matcher;
pub mod model_broker_client;
pub mod model_broker_impl;
#[cfg(test)]
mod test_support;
