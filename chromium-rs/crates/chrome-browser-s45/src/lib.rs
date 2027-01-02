// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files of the Chromium slice chrome-browser-s45.
//!
//! The C++ files covered are, with one Rust module for each pair:
//!
//! - `chrome/browser/ash/app_list/search/essential_search/socs_cookie_fetcher`
//!   (`socs_cookie_fetcher`)
//! - `chrome/browser/ash/app_mode/auto_sleep/weekly_interval_timer`
//!   (`weekly_interval_timer`)
//! - `chrome/browser/ash/app_mode/kiosk_app` (`kiosk_app`)
//! - `chrome/browser/ash/app_mode/kiosk_web_contents_observer`
//!   (`kiosk_web_contents_observer`)
//! - `chrome/browser/ash/arc/fileapi/arc_select_files_util` (`arc_select_files_util`)
//! - `chrome/browser/ash/arc/fileapi/chrome_content_provider_url_util`
//!   (`chrome_content_provider_url_util`)
//! - `chrome/browser/ash/arc/input_method_manager/input_method_prefs`
//!   (`input_method_prefs`)
//! - `chrome/browser/ash/borealis/borealis_hardware_checker`
//!   (`borealis_hardware_checker`)
//! - `chrome/browser/ash/borealis/borealis_prefs` (`borealis_prefs`)
//! - `chrome/browser/ash/borealis/infra/transition.h` (`transition`)
//! - `chrome/browser/ash/child_accounts/on_device_controls/blocked_app_store`
//!   (`blocked_app_store`)
//! - `chrome/browser/ash/child_accounts/time_limits/app_time_limits_policy_builder`
//!   (`app_time_limits_policy_builder`)
//! - `chrome/browser/ash/dbus/drive_file_stream_service_provider`
//!   (`drive_file_stream_service_provider`)
//! - `chrome/browser/ash/file_system_provider/fileapi/buffering_file_stream_writer`
//!   (`buffering_file_stream_writer`)
//! - `chrome/browser/ash/fileapi/file_access_permissions` (`file_access_permissions`)
//! - `chrome/browser/ash/fileapi/file_accumulator` (`file_accumulator`)
//! - `chrome/browser/ash/login/gaia_reauth_token_fetcher` (`gaia_reauth_token_fetcher`)
//! - `chrome/browser/ash/login/hwid_checker` (`hwid_checker`)
//! - `chrome/browser/ash/browser_delegate/browser_type_conversion` (`browser_type_conversion`)
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The network transport of `gaia_reauth_token_fetcher` and
//!   `socs_cookie_fetcher`. The C++ classes send the request with
//!   `network::SimpleURLLoader` over a `SharedURLLoaderFactory`. Here the
//!   request, its URL and headers, and the handling of the response are
//!   ported, and the transport is the trait `ReauthTokenTransport` or
//!   `SocsCookieTransport`. No production transport is written in this crate.
//! - The production timers and the time zone settings of `weekly_interval_timer`.
//!   The C++ code uses `base::WallClockTimer` and the `TimezoneSettings`
//!   singleton. Here they are the traits `WallClockTimer`,
//!   `WallClockTimerFactory` and `TimezoneSource`.
//! - The dispatch of `OnDidAddMessageToConsole` by a `WebContents`. The C++
//!   class derives from `content::WebContentsObserver`, whose event methods
//!   are the trait `WebContentsObserver` of `content-public-s3`. That trait has
//!   about 30 associated types, and this crate does not implement it. The
//!   attachment is `WebContentsObserverBase` over `ObservableWebContents`
//!   (`KioskWebContentsObserver::with_web_contents`), and the override is the
//!   method `on_did_add_message_to_console`.
//! - The D-Bus export of `drive_file_stream_service_provider`. The export and
//!   the reading of the D-Bus message are the caller's job, through the trait
//!   `DriveFsMethodExporter` and the struct `OpenIpcChannelRequest`.
//! - The UMA histograms of `gaia_reauth_token_fetcher`. They are the trait
//!   `FetchMetrics`; the histogram names are not recorded by this crate.
//! - The `base::ElapsedTimer` of `gaia_reauth_token_fetcher` is a
//!   `std::time::Instant`.
//!
//! ## Tests not ported
//!
//! No C++ test is left out. Each C++ test has a Rust test with the same
//! inputs and expected values, under the name given here, except the
//! differences named below.
//!
//! - `weekly_interval_timer_unittest.cc`: all nine tests, as
//!   `weekly_interval_timer::tests`. The test environment is a fake clock,
//!   fake timers and a fake time zone, not `base::test::TaskEnvironment`.
//! - `kiosk_web_contents_observer_unittest.cc`: `ShouldSaveLogWhenMessageAddedToConsole`
//!   is `kiosk_web_contents_observer::tests::should_save_log_when_message_added_to_console`,
//!   with the same two messages and the same checks. It calls the handler
//!   directly, without a `WebContents`.
//! - `gaia_reauth_token_fetcher_unittest.cc`: `FetchSuccess`,
//!   `FetchHttpErrorFails` and `FetchInvalidJsonFails` are ported as
//!   `valid_response_gives_the_token`, `http_error_gives_an_empty_token` and
//!   `missing_field_or_bad_json_gives_an_empty_token`. The test
//!   `FetchHttpOkWithMissingBodyOnTimeoutFailsGracefully` is covered by the
//!   missing body case of `missing_field_or_bad_json_gives_an_empty_token`;
//!   the timeout itself is done by the transport, which is not in this crate.
//!   The histogram checks are made as counts of the `FetchMetrics` calls, not
//!   by a histogram tester.
//! - `socs_cookie_fetcher_unittest.cc`: `FetchSocsCookieSucceed` is
//!   `fetch_socs_cookie_succeed`. The request is checked by
//!   `request_is_a_get_with_the_api_key_and_headers`.
//! - `transition_unittest.cc`: all three tests, with the same names in
//!   `transition::tests`.
//! - `file_access_permissions_unittest.cc`: `FileAccessChecks` is
//!   `file_access_checks`, with the same grants, checks and revokes. The
//!   other tests of the module are additional.
//! - `buffering_file_stream_writer_unittest.cc`: all seven tests, with the
//!   same inputs and expected values, as `buffering_file_stream_writer::tests`
//!   `write`, `write_negative_length`, `write_with_error`, `write_directly`,
//!   `cancel`, `flush` and `flush_after_write_error`. The fake inner writer
//!   completes its operations when the test calls `run_until_idle`, in the
//!   order they were started, where the C++ fake posts them as tasks.
//! - `borealis_hardware_checker_unittest.cc`: all eight tests, as
//!   `borealis_hardware_checker::tests`. The model that the C++ `Volteer` test
//!   sets in the statistics provider is not an input of the check, so the
//!   test `volteer_with_any_model` has the board, CPU and memory only.
//! - The other unit tests of the slice are ported under the names of the
//!   modules that hold them: `arc_select_files_util`,
//!   `chrome_content_provider_url_util`, `input_method_prefs`,
//!   `borealis_hardware_checker`, `blocked_app_store`, `file_accumulator`
//!   and `hwid_checker`.
//!
//! ## Differences from the C++
//!
//! - `weekly_interval_timer`: the time zone tests use fixed offsets instead of
//!   ICU rules. `PST` is -8 hours, `CET` is 0 hours (so CET is 8 hours ahead of
//!   PST, as the C++ test comment says), `GMT` is 0 hours, and `GMT+1` is -1
//!   hour. Real ICU zones are not available in the crate.
//! - `socs_cookie_fetcher`: the Chrome version is a constructor argument,
//!   instead of `version_info::GetVersionNumber()`.
//! - `gaia_reauth_token_fetcher`: the reauth token URL and the API key are
//!   constructor arguments, instead of the command line and the API key cache.
//! - `buffering_file_stream_writer`: a write whose length is negative, or
//!   whose span is shorter than the length, returns `ERR_INVALID_ARGUMENT` at
//!   once.
//! - `borealis_hardware_checker`: the CPU brand of the tests is set with a
//!   thread-local, as the C++ global is per process.
//! - `hwid_checker`: the force-hwid-check value that is not a known value
//!   panics. The CRC32 is computed here.
//! - `buffering_file_stream_writer`: the inner writer is taken out of the
//!   shared state for each call to it, and put back when the call returns, so
//!   no borrow of the shared state is held across the call. The bytes that the
//!   inner writer reads are copied into a buffer for that call.

pub mod app_time_limits_policy_builder;
pub mod arc_select_files_util;
pub mod blocked_app_store;
pub mod borealis_hardware_checker;
pub mod borealis_prefs;
pub mod browser_type_conversion;
pub mod buffering_file_stream_writer;
pub mod chrome_content_provider_url_util;
pub mod drive_file_stream_service_provider;
pub mod file_access_permissions;
pub mod file_accumulator;
pub mod gaia_reauth_token_fetcher;
pub mod hwid_checker;
pub mod input_method_prefs;
pub mod kiosk_app;
pub mod kiosk_web_contents_observer;
pub mod socs_cookie_fetcher;
pub mod transition;
pub mod weekly_interval_timer;
