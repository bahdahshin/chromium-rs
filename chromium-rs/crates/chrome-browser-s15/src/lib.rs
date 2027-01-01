// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of `chrome/browser` in slice `chrome-browser-s15`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `chrome/browser/contextual_tasks/smart_tab_sharing_metrics.{h,cc}`:
//!   [`smart_tab_sharing_metrics`].
//! - `chrome/browser/desktop_to_mobile_promos/promos_pref_names.h`:
//!   [`promos_pref_names`].
//! - `chrome/browser/devtools/device/adb/adb_client_socket.{h,cc}`:
//!   [`adb_client_socket`].
//! - `chrome/browser/devtools/devtools_toggle_action.{h,cc}`:
//!   [`devtools_toggle_action`].
//! - `chrome/browser/dictation/features.{h,cc}`: [`dictation_features`].
//! - `chrome/browser/dictation/stream_provider.h`: [`dictation_stream_provider`].
//! - `chrome/browser/enterprise/connectors/device_trust/key_management/core/persistence/metrics_utils.{h,cc}`:
//!   [`device_trust_persistence_metrics`].
//! - `chrome/browser/enterprise/profile_management/profile_management_features.{h,cc}`:
//!   [`profile_management_features`].
//! - `chrome/browser/enterprise/signin/oidc_metrics_utils.{h,cc}`:
//!   [`oidc_metrics_utils`].
//! - `chrome/browser/extensions/activity_log/activity_log_task_runner.{h,cc}`:
//!   [`activity_log_task_runner`].
//! - `chrome/browser/extensions/api/declarative_content/content_predicate.{h,cc}`:
//!   [`content_predicate`].
//! - `chrome/browser/extensions/api/declarative_content/content_predicate_evaluator.{h,cc}`:
//!   [`content_predicate_evaluator`].
//! - `chrome/browser/extensions/api/identity/identity_constants.h`:
//!   [`identity_constants`].
//! - `chrome/browser/extensions/api/identity/identity_get_auth_token_error.{h,cc}`:
//!   [`identity_get_auth_token_error`].
//! - `chrome/browser/extensions/api/tabs/tabs_constants.h`: [`tabs_constants`],
//!   for Linux and ChromeOS.
//! - `chrome/browser/external_protocol/xdg_scheme_handler_cache_linux.{h,cc}`:
//!   [`xdg_scheme_handler_cache_linux`].
//! - `chrome/browser/feedback/public/feedback_source.h`: [`feedback_source`].
//! - `chrome/browser/glic/experimental_opt_in/glic_experimental_opt_in_ui_host.h`:
//!   [`glic_experimental_opt_in_ui_host`].
//!
//! ## Not ported
//!
//! `GlicExperimentalOptInUIHost::Create`, the factory of the platform host
//! implementations. Its definitions are in `glic_experimental_opt_in_ui_host_desktop.cc`
//! and `glic_experimental_opt_in_ui_host_android.cc`, which are not in this
//! slice. The Rust caller makes the host.
//! Everything else in the C++ files is ported.
//!
//! ## Tests not ported
//!
//! None. `adb_client_socket_browsertest.cc` is a browser test, not a unit test,
//! and is not ported. The tests of `adb_client_socket` and of
//! `activity_log_task_runner` are written here, against a fake socket and a
//! fake factory. The fifteen tests of
//! `chrome/browser/external_protocol/xdg_scheme_handler_cache_linux_unittest.cc`
//! are ported in [`xdg_scheme_handler_cache_linux`]: the thirteen
//! `XdgSchemeHandlerCacheScanTest` tests, and the two `XdgSchemeHandlerCacheTest`
//! tests, which run the cache with a fake environment and a fake watcher. The
//! other files have no unit tests in the list. Their tests are written here.
//!
//! ## Differences from the C++
//!
//! - Histograms are recorded into a [`chromium_base::metrics::Histograms`] that
//!   the caller passes in, not into the global histogram system.
//! - Feature flags are read from the [`chromium_base::feature::FeatureList`]
//!   that the caller passes in.
//! - The XDG cache reads its environment through the `Environment` trait.
//!   The C++ scan runs on a background sequence; the Rust caller runs the scan
//!   and then calls `on_scanned`. The file watcher is the `FilePathWatcher`
//!   trait. The watcher sets a flag, which the caller reads with
//!   `Backend::take_rescan_pending`. The C++ rescan timer of `RESCAN_DELAY` is
//!   not started here: the caller waits that long before it scans.
//!   `XdgSchemeHandlerCache::get_or_create` creates the cache without a scan,
//!   so the constructor does not start one.
//! - The string values that the C++ keeps as `std::string` are bytes
//!   (`Vec<u8>`) where the data comes from outside, such as scheme names and
//!   desktop IDs.
//! - `adb_client_socket`: the TCP socket is made by an `AdbSocketFactory`,
//!   since the crate has no platform TCP socket. The socket is a
//!   `Box<dyn StreamSocket>`. The ADB objects are `Rc<RefCell<_>>` that live
//!   until their last callback runs. Response data is `Vec<u8>`. The C++
//!   `CHECK` on the length of an encoded message is an `assert!`.
//! - `activity_log_task_runner`: the shared runner is a background thread with
//!   a `TaskQueue`, started on the first call, and it is a
//!   `RemotePoster` handle. The C++ test override is per thread, not global.
//! - `DevToolsToggleAction` and `IdentityGetAuthTokenError` are `Clone` instead
//!   of having a copy constructor, and `Display` gives `ToString()`. Copying a
//!   `DevToolsToggleAction` replaces its parameters with those of the source,
//!   so a copy of an action without parameters has none.

pub mod activity_log_task_runner;
pub mod adb_client_socket;
pub mod content_predicate;
pub mod content_predicate_evaluator;
pub mod device_trust_persistence_metrics;
pub mod devtools_toggle_action;
pub mod dictation_features;
pub mod dictation_stream_provider;
pub mod feedback_source;
pub mod glic_experimental_opt_in_ui_host;
pub mod identity_constants;
pub mod identity_get_auth_token_error;
pub mod oidc_metrics_utils;
pub mod profile_management_features;
pub mod promos_pref_names;
pub mod smart_tab_sharing_metrics;
pub mod tabs_constants;
pub mod xdg_scheme_handler_cache_linux;
