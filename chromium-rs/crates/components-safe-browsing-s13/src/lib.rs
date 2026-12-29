// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files of `components/safe_browsing/core/browser`, and of
//! `components/variations/variations_seed_simulator.{h,cc}`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported
//!
//! - `components/safe_browsing/core/browser/hashprefix_realtime/hash_realtime_service.h`
//!   and `.cc`: complete, in [`hash_realtime_service`], with the 39 TEST_F of
//!   `hash_realtime_service_unittest.cc` ported as `#[test]` in
//!   [`hash_realtime_service::tests`].
//! - `components/safe_browsing/core/browser/safe_browsing_token_fetch_tracker.h`
//!   and `.cc`: complete, in [`safe_browsing_token_fetch_tracker`], with the
//!   5 TEST_F of `safe_browsing_token_fetch_tracker_unittest.cc` ported as
//!   `#[test]`.
//! - `components/variations/variations_seed_simulator.h` and `.cc`: complete,
//!   in [`variations_seed_simulator`], with the 13 TEST_F of
//!   `variations_seed_simulator_unittest.cc` ported as `#[test]` in
//!   [`variations_seed_simulator::tests`].
//! - `components/safe_browsing/core/browser/db/v5_update_protocol_manager.h`
//!   and `.cc`: complete, in [`v5_update_protocol_manager`], with the 27 TEST_F
//!   of `v5_update_protocol_manager_unittest.cc` ported as `#[test]` in
//!   `v5_update_protocol_manager::tests`.
//!
//! ## Not ported
//!
//! Nothing in the files above is left out.
//!
//! ## Tests not ported
//!
//! Every TEST_F of the four unit test files above is ported. The 39 tests of
//! `hash_realtime_service_unittest.cc` were compared with the Rust tests on
//! inputs and expected values. The iOS branches of that file are not ported:
//! the Rust tests take the non-iOS expectations, such as CANARY giving
//! `SUSPICIOUS_SITE`.
//!
//! ## Differences from the C++
//!
//! - The V5 update protocol manager issues its requests through
//!   [`v5_update_protocol_manager::UpdateRequestFactory`]. Its update timer and
//!   request timeout are deadlines that the host runs with
//!   `run_update_timer_if_due` and `run_timeout_if_due`. The timeout completes
//!   the request with `ERR_TIMED_OUT`, as the loader does. The update callback
//!   cannot call back into the manager; the host schedules the next update after
//!   it returns. The API key comes in as a value, in place of
//!   `google_apis::GetAPIKey()`. Histograms go to the thread's sink. When the
//!   response is parsed with no list requested, the Rust returns
//!   `Err(MismatchedSizeError)`.
//! - The token fetch tracker takes the [`chromium_base::task::TaskQueue`] that
//!   its timeouts are posted to, in place of the current sequenced task runner.
//! - The variations seed simulator takes the process state as arguments: the
//!   field trial list, a [`variations_seed_simulator::FieldTrialParamsRead`] in
//!   place of `base::GetFieldTrialParams`, and the histograms.
//! - The hash-prefix real-time service takes its process-wide objects as the
//!   fields of [`hash_realtime_service::HashRealTimeDeps`]. The network context
//!   and the OHTTP key service are traits, and the callbacks are `Rc`-based. Its
//!   `OhttpRequest` keeps the OHTTP key config as bytes, where the mojom
//!   request has a `String`. The WebUI key is bytes too.
//! - The `base::WeakPtr` of the service is a `Weak` reference that stops
//!   working at `Shutdown()`. The sequence checker is not ported: the service
//!   lives on one thread.

pub mod hash_realtime_service;
pub mod safe_browsing_token_fetch_tracker;
pub mod v5_update_protocol_manager;
pub mod variations_seed_simulator;
