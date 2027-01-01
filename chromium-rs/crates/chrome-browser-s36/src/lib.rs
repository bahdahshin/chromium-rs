// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of 27 C++ files of `chrome/browser` (metrics, nearby sharing,
//! notifications scheduler, page load metrics, password change, permissions,
//! picture-in-picture, policy messaging and schema registry, preloading,
//! PWC policy, safe browsing incident reporting and selection).
//!
//! The C++ files covered are the 17 `.h`/`.cc` pairs and the single headers
//! listed in `PORTED.tsv`:
//!
//! - `chrome/browser/metrics/perf/process_type_collector`
//! - `chrome/browser/metrics/perf/random_selector`
//! - `chrome/browser/metrics/tab_footprint_aggregator`
//! - `chrome/browser/nearby_sharing/contacts/nearby_share_contacts_sorter`
//! - `chrome/browser/notifications/scheduler/public/impression_detail`
//! - `chrome/browser/notifications/scheduler/public/schedule_service_utils`
//! - `chrome/browser/page_load_metrics/observers/https_engagement_metrics/https_engagement_service`
//! - `chrome/browser/password_manager/password_change/password_change_actuator.h`
//! - `chrome/browser/permissions/system/system_permission_common.h`
//! - `chrome/browser/picture_in_picture/picture_in_picture_window_manager_uma_helper`
//! - `chrome/browser/policy/messaging_layer/upload/network_condition_service`
//! - `chrome/browser/policy/messaging_layer/util/upload_response_parser`
//! - `chrome/browser/policy/schema_registry_service`
//! - `chrome/browser/preloading/prefetch/search_prefetch/search_prefetch_url_loader`
//! - `chrome/browser/pwc/pwc_component_policy`
//! - `chrome/browser/safe_browsing/incident_reporting/incident_report_uploader`
//! - `chrome/browser/selection/suggestion_tool`
//!
//! Each module has the same name as its C++ file, in snake case.
//!
//! ## State
//!
//! This crate has not been accepted, because no reviewer has compared all of
//! its files with the C++ yet.
//!
//! ## Not ported
//!
//! - `network_condition_service`: the C++ subscribes to the network quality
//!   tracker of the browser process from the UI thread, through posted tasks,
//!   and it destroys its observer through a posted task too (`MakeUnique`, the
//!   `OnTaskRunnerDeleter`). The Rust subscribes in `NetworkConditionService::new`
//!   and removes the observer in `Drop`, on the calling thread. The browser
//!   process, the UI thread and the task runner are not in this crate.
//! - `nearby_share_contacts_sorter`: the collation is the ICU collator of the C++
//!   (`icu::Collator`). The crate has no ICU, so the collator is a trait
//!   (`Collator`, `CollatorProvider`). No collator is implemented in the crate.
//! - `schedule_service_utils`: the C++ uses the local time zone of the
//!   `base::Time` functions. The crate has no time zone data, so the local
//!   calendar is a trait (`LocalCalendar`). `UtcCalendar` is the one
//!   implementation, and it is used in the tests.
//! - `https_engagement_service`: the base class `KeyedService` of the C++ is not
//!   ported. The service is a plain struct. `store_metrics_and_clear` records
//!   the percentage of time on HTTPS and then resets the times.
//! - `tab_footprint_aggregator`: the C++ records through the UKM builders of the
//!   generated metrics code. `EntryRecorder` is the trait that takes the entries,
//!   because the generated `ukm.xml` is not in the source tree.
//! - `password_change_actuator` and `suggestion_tool`: the C++ classes are
//!   interfaces. The Rust traits take the types of the implementations as
//!   associated types. No implementation is in this crate.
//!
//! ## Tests not ported
//!
//! - `NearbyShareContactsSorter.US`, `NearbyShareContactsSorter.Sweden` and
//!   `NearbyShareContactsSorter.China` (`nearby_share_contacts_sorter_unittest.cc`).
//!   Their expected orders are the orders of the ICU collation of the locales
//!   US, Sweden and China. The ICU collation is a third-party library that the
//!   crate takes as a trait, so these tests have no crate logic to check. The
//!   crate's own sorting logic is tested with a byte-order collator in
//!   `nearby_share_contacts_sorter::tests`.
//!
//! The one C++ test of `network_condition_service_unittest.cc` is ported as
//! `network_condition_service::tests::successful_initialization_and_update_and_destroy`
//! with a fake tracker. The C++ test first checks that the upload rate is
//! `u64::MAX` until the UI thread has run the subscription task. That step does
//! not exist in the Rust, because the subscription is synchronous, so the Rust
//! test starts from the rate of the current throughput.
//!
//! The 10 tests of `upload_response_parser_unittest.cc` are ported. The C++
//! `TEST_P` runs over 16 combinations of its four flags, and the Rust tests loop
//! over the same 16 combinations. The ChromeOS-only tests
//! (`InvalidGenerationGuid`, `MissingGenerationGuidFailsWhenRequired`,
//! `MissingGenerationGuidOkWhenNotRequired`) are ported as tests that run with
//! `Platform::ChromeOs`. The C++ `SuccessfulUpload` and the other tests that
//! check the generation GUID on Linux are ported with the `Platform::Linux`
//! result, where the GUID is not read.
//!
//! ## Differences from the C++
//!
//! - Global state is passed in. The histograms of `process_type_collector`,
//!   `upload_response_parser` and `picture_in_picture_window_manager_uma_helper`
//!   are a `&Histograms` argument, not a process-wide recorder. The feature
//!   flags of `upload_response_parser` are a `&FeatureList` argument, not
//!   `base::FeatureList::IsEnabled`.
//! - The feature IDs of `pwc_component_policy` are kept in a process-wide
//!   `static Mutex<BTreeMap<..>>`, as the C++ keeps them in a static map. The
//!   value of a feature ID is the one given at its first use.
//! - `process_type_collector` reads the output of `ps` as bytes (`&[u8]`). The
//!   C++ regular expressions are emulated by hand on bytes, with the same
//!   `\s`, `\d` and `.` rules of RE2. A line that does not match the pattern
//!   stops the parse, and the result is marked truncated. The C++ loops without
//!   progress in that case.
//! - `upload_response_parser`: an event config entry that is not a dictionary
//!   is an `INVALID_ARGUMENT` error, and a missing destination is treated as an
//!   empty string, which is a `NOT_FOUND` error. The C++ dereferences both
//!   without a check. The sequencing id of the gap record is a wrapping `+ 1`.
//!   The `Platform` argument selects the ChromeOS branch. `new` is the Linux
//!   branch.
//! - `random_selector`: `select` takes a `&dyn Random`, and `select_with` takes
//!   the random number function of the C++ test. The C++ `operator==` is the
//!   derived `PartialEq`.
//! - `schedule_service_utils::to_local_hour` asserts that the hour is in range,
//!   as the C++ `CHECK` does. The other inputs are checked and reported.
//! - `pwc_component_policy`: the C++ `CHECK` that the delegate is not null cannot
//!   happen, because the delegate is a `Box<dyn PwcPolicyDelegate>`. The C++
//!   death test is a `catch_unwind` test of the `assert!` of the feature ID.
//! - `picture_in_picture_window_manager_uma_helper`: the default clock is the
//!   system clock, through `std::time`. `set_clock_for_test` replaces it.
//! - `tab_footprint_aggregator`: the event and metric names are the names used
//!   by the C++ generated builders (`Memory.TabFootprint`, and the metrics
//!   `MainFrameProcessPMF`, `SubFrameProcessPMF.Total`, `SubFrameProcessPMF.Included`,
//!   `SubFrameProcessPMF.Excluded` and `TabPMF`). The `ukm.xml` of the source
//!   tree is not available, so the metric hashes are not compared.
//! - `network_condition_service`: the upload rate is an `AtomicU64`, as in the
//!   C++. The conversion of kilobits to bytes wraps on a negative value, as the
//!   unsigned conversion of the C++ does.

pub mod https_engagement_service;
pub mod impression_detail;
pub mod incident_report_uploader;
pub mod nearby_share_contacts_sorter;
pub mod network_condition_service;
pub mod password_change_actuator;
pub mod picture_in_picture_window_manager_uma_helper;
pub mod process_type_collector;
pub mod pwc_component_policy;
pub mod random_selector;
pub mod schedule_service_utils;
pub mod schema_registry_service;
pub mod search_prefetch_url_loader;
pub mod suggestion_tool;
pub mod system_permission_common;
pub mod tab_footprint_aggregator;
pub mod upload_response_parser;
