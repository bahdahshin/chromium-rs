// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the notification scheduler, the captcha provider list, the
//! Picture-in-Picture helpers, the print preview data store, privacy guide
//! metrics, profile statistics, push notification metrics and API call flow,
//! lifecycle unit state, record upload request building, and suggestions of
//! `chrome/browser`.
//!
//! The 38 C++ source files and their 7 unit-test files are listed in
//! `PORTED.tsv`, one row per function.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! One declared function is not ported: `AutoPictureInPictureTabObserverHelperBase::Create`,
//! the platform factory of [`auto_picture_in_picture_tab_observer_helper_base`].
//! Its definitions are in the platform helper files, which are not in this
//! slice. Its row in `PORTED.tsv` says `missing`. Every other function of the
//! 38 source files has a row that names the Rust item that it became.
//!
//! ## Tests not ported
//!
//! None. Every `TEST`, `TEST_F` and `TEST_P` of the seven unit-test files is
//! ported:
//!
//! - `secure_dns_config_unittest.cc`: 3 tests in [`secure_dns_config`].
//! - `impression_types_unittest.cc`: 1 test in [`impression_types`].
//! - `stats_unittest.cc`: 4 tests in [`stats`].
//! - `captcha_provider_manager_unittest.cc`: 2 tests in
//!   [`captcha_provider_manager`].
//! - `record_upload_request_builder_unittest.cc`: 13 tests in
//!   [`record_upload_request_builder`]. Each `TEST_P` runs over all the
//!   combinations of its parameters in one test.
//! - `lifecycle_unit_unittest.cc`: 1 test in [`lifecycle_unit`].
//! - `suggestion_unittest.cc`: 4 tests in [`suggestion`], with 2 more that check
//!   the endpoint of another interface and the label and action.
//!
//! The gmock matchers of `test_request_payload` are written again as plain
//! checks in the test module of [`record_upload_request_builder`].
//!
//! ## Differences from the C++
//!
//! - Global singletons are per-thread instances returned as `Rc`, as in
//!   [`captcha_provider_manager`] and [`print_preview_data_service`]. The C++
//!   sequence checks are replaced by the thread affinity of `Rc`.
//! - Platform conditions (`BUILDFLAG(IS_CHROMEOS)`) and feature flags are
//!   passed in as arguments, not read from globals. Features are read from a
//!   [`chromium_base::feature::FeatureList`] that the caller passes.
//! - Histograms are recorded into a [`chromium_base::metrics::Histograms`]
//!   passed by the caller. Times are recorded in milliseconds, booleans as 0
//!   or 1, and enums as their numeric value.
//! - Types of other components that no crate in this tree has are written
//!   with associated types or generics: `message_center::Notification` in
//!   [`notification_blocker`], `views::Widget` and the occlusion observer in
//!   [`picture_in_picture_occlusion_tracker_observer`], and the identity manager,
//!   URL loader factory and profile downloader in [`profile_downloader_delegate`].
//!   The lifecycle unit state enums, which are defined in a mojom file, are
//!   written in [`lifecycle_unit`].
//! - Mojo associated endpoints are modelled in [`suggestion`] by a typed
//!   receiver that keeps its interface name. The `selection` mojom union and
//!   the `Echo` interface of the tests are written here, since their generated
//!   modules are not in `chromium-mojom`.
//! - Fields named after Rust keywords are renamed: `type` becomes `type_`
//!   (`Impression`), and `NotificationData::Button::type` becomes `button_type`.
//! - Enums without `Ord` that are keys of a `BTreeMap` are wrapped in a
//!   newtype that orders by the numeric value (`IconTypeKey`,
//!   `UserFeedbackKey`).
//! - `RefCountedMemory` is `Rc<[u8]>`.
//! - Display texts of the C++ `std::u16string` (notification titles, messages
//!   and button texts) are `String`.
//! - `DCHECK` checks that run only in debug builds are `debug_assert!`, and
//!   `CHECK` checks are `assert!`.
//! - Raw pointers of the C++ are references with lifetimes, such as the
//!   `raw_ptr` of [`auto_picture_in_picture_tab_observer_helper_base`].
//! - The test of [`secure_dns_config`] uses a small expander in place of the
//!   `SubsetExpander`, which is private to its crate.
//!
//! The `PORTED.tsv` check counts 37 of the 38 files as ported. The header with
//! `Create` is the one that does not count. The `(file)` row of each file says
//! what became of the constants and types outside functions.

pub mod auto_picture_in_picture_tab_observer_helper_base;
pub mod captcha_provider_manager;
pub mod histogram_suffixes;
pub mod icon_bundle;
pub mod impression_types;
pub mod lifecycle_unit;
pub mod notification_blocker;
pub mod notification_data;
pub mod picture_in_picture_occlusion_tracker_observer;
pub mod print_preview_data_service;
pub mod privacy_guide;
pub mod profile_downloader_delegate;
pub mod profile_statistics_common;
pub mod push_notification_desktop_api_call_flow;
pub mod push_notification_metrics;
pub mod record_upload_request_builder;
pub mod scoped_prewarm_feature_list;
pub mod secure_dns_config;
pub mod stats;
pub mod suggestion;
