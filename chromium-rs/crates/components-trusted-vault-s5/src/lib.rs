// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of `components/trusted_vault`, `components/feed/core/v2` and
//! `components/optimization_guide/core/model_quality`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! Ported:
//!
//! - `components/trusted_vault/chrome_sync_enrollment_handler.{h,cc}`, in
//!   [`chrome_sync_enrollment_handler`].
//! - `components/trusted_vault/security_domain_service_client_impl.{h,cc}`, in
//!   [`security_domain_service_client_impl`].
//! - `components/feed/core/v2/image_fetcher.{h,cc}`, in [`image_fetcher`].
//! - `components/feed/core/v2/stream/info_card_tracker.{h,cc}`, in
//!   [`info_card_tracker`].
//! - `components/optimization_guide/core/model_quality/model_quality_logs_uploader_service.{h,cc}`,
//!   in [`model_quality_logs_uploader_service`].
//!
//! ## Not ported
//!
//! - Nothing from the `.h` and `.cc` files above is left out, apart from the
//!   tracing calls and the `DLOG` lines listed under Differences. The network
//!   stack is the trait
//!   [`model_quality_logs_uploader_service::ModelQualityUrlLoaderFactory`]. The
//!   command line, the clock, the random source, the histograms and the default
//!   API key are fields of
//!   [`model_quality_logs_uploader_service::ModelQualityLogsUploaderDeps`], which
//!   the caller fills in.
//!
//! ## Tests not ported
//!
//! None. Every test file of the files above is ported, with the same number of
//! tests as the C++ file:
//!
//! - `components/trusted_vault/chrome_sync_enrollment_handler_unittest.cc`: 13
//!   of 13 tests, in `chrome_sync_enrollment_handler::tests`. The collaborators
//!   (storage, connection, random source and the SecureBox crypto) are fakes in
//!   that module, because the test support of the crates is not public.
//! - `components/trusted_vault/security_domain_service_client_impl_unittest.cc`:
//!   26 of 26 tests, in `security_domain_service_client_impl::tests`. The C++
//!   tests are `TEST_P`, instantiated for each security domain. Each Rust test
//!   loops over all the security domain ids. The fake of the URL loader factory
//!   records the requests and answers them.
//! - `components/feed/core/v2/stream/info_card_tracker_unittest.cc`: 9 of 9
//!   tests, in `info_card_tracker::tests`. They use an in-memory pref service
//!   and the clock of the task queue.
//! - `components/feed/core/v2/image_fetcher_unittest.cc`: 8 of 8 tests, in
//!   [`image_fetcher`].
//! - `components/optimization_guide/core/model_quality/model_quality_logs_uploader_service_unittest.cc`:
//!   9 of 9 tests, in [`model_quality_logs_uploader_service`]. The Rust module
//!   has 4 more tests, for the hooks, the default URL and API key, the command
//!   line switches, and the replacement of the URL loader factory.
//!
//! The Rust fixture of the uploader does not use `TaskEnvironment` or
//! `ScopedVariationsIdsProvider`, since the uploader posts no task and adds no
//! variations header itself. The fake of the network answers at once, so
//! `RunUntilIdle` is not needed. The pref registration is done on one
//! `PrefRegistry` with the same default as `RegisterModelQualityLocalStatePrefs`.
//! The C++ `ScopedFeatureList` is not set: the uploader never reads
//! `kModelQualityLogging`, so the outcome of the tests does not depend on it.
//! The C++ compose and wallpaper search UMA tests are compiled only off
//! Android. The Rust tests run on every platform.
//!
//! ## Differences from the C++
//!
//! - `SharedURLLoaderFactory` is `Rc<dyn UrlLoaderFactory>` in
//!   [`security_domain_service_client_impl`]. The pending factory is moved into
//!   the shared slot on first use, as the C++ does. The C++ `CHECK`s that the
//!   access token fetcher and the callbacks are set are not run, because the
//!   Rust types cannot be empty.
//! - `ListSecurityDomainMembersRequest` is a handle over shared state. Its page
//!   callbacks hold a weak pointer to that state, which replaces `WeakPtr`.
//! - [`chrome_sync_enrollment_handler::ChromeSyncEnrollmentHandler`] keeps its
//!   state in an `Rc`. Its connection callbacks hold a `Weak`, in place of
//!   `base::Unretained(this)`. The OS random source of
//!   `crypto::RandBytesAsVector` is passed to the constructor as a
//!   [`third_party_api::crypto::SecureRandom`].
//! - [`image_fetcher::ImageFetcher`] takes its network loader as the trait
//!   [`image_fetcher::ImageUrlLoader`]. The tracing calls are left out, and the
//!   track id helper is kept. The `virtual` methods are inherent methods.
//!   The track id is the fetch id added to the address of the shared state of
//!   the fetcher. The C++ adds it to the address of the `ImageFetcher` object.
//!   The values differ, and only the trace track uses them.
//! - [`info_card_tracker::InfoCardTracker`] reads the time from the clock of the
//!   current task queue, as `base::Time::Now()` reads the clock of the test.
//!   Its order of equal card types is the key order, where `std::sort` gives
//!   no fixed order. A base64 value that does not decode gives an empty state,
//!   as in the C++. A parse error keeps the fields read before it, as the
//!   C++ `ParseFromString` does.
//! - Debug logging (`DLOG`) is left out.
//! - [`model_quality_logs_uploader_service::ModelQualityLogsUploaderService`]
//!   takes its clock, random source, histograms and command line as values in
//!   its deps. Its three virtual methods are the trait
//!   [`model_quality_logs_uploader_service::ModelQualityLogsUploaderHooks`].
//!   Its `UploadModelQualityLogs` is public in Rust, where the C++ makes it
//!   private and befriends the log entry.

pub mod chrome_sync_enrollment_handler;
pub mod image_fetcher;
pub mod info_card_tracker;
pub mod model_quality_logs_uploader_service;
pub mod security_domain_service_client_impl;
