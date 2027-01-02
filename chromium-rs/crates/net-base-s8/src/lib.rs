// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the C++ files of one slice of Chromium: `net/base`,
//! `net/proxy_resolution`, `net/cert`, `net/nqe`, `net/log`, and a few files
//! of `chrome/`.
//!
//! ## State
//!
//! This crate has not been accepted, because the trace observer of the net
//! log, the chunked upload stream, the task scheduler and the instant ID cache
//! are not ported.
//!
//! ## Files ported
//!
//! - `net/base/net_platform_api_util.cc` and `.h`: [`net_platform_api_util`].
//! - `net/base/prioritized_dispatcher.cc` and `.h`: [`prioritized_dispatcher`].
//!   The random numbers and histograms of the additional capacity come from
//!   the caller, or from the system with [`prioritized_dispatcher::SystemRandomSource`].
//!   The jobs are shared `Rc<dyn Job>` values, and no borrow is held while a
//!   job starts.
//! - `net/base/host_mapping_rules.cc` and `.h`: [`host_mapping_rules`]. The
//!   IDNA is the caller's `Idna`.
//! - `net/nqe/socket_watcher.cc` and `.h`: [`socket_watcher`]. The task runner
//!   is the caller's [`socket_watcher::TaskRunner`], and the clock is a
//!   `chromium_base::time::Clock`.
//! - `chrome/renderer/accessibility/phrase_segmentation/tokenizer.cc` and
//!   `.h`: [`phrase_segmentation_tokenizer`]. The word breaks come from the
//!   caller's `TextServices`.
//! - `chrome/renderer/media/flash_embed_rewrite.cc` and `.h`:
//!   [`flash_embed_rewrite`].
//! - `chrome/common/extensions/api/notifications/notification_style.cc` and
//!   `.h`: [`notification_style`].
//!
//! ## Not ported
//!
//! - `net/base/chunked_upload_data_stream.cc` and `.h`. The stream must
//!   complete a pending read when data is appended. `UploadDataStream` in
//!   `net-base-s4` keeps its state private and has no method for that, so the
//!   class cannot be written on top of it yet.
//! - `net/base/scheduler/net_task_scheduler.cc` and `.h`
//! - `net/proxy_resolution/proxy_config_service_fixed.cc` and `.h`:
//!   `GetLatestProxyConfig` copies the stored `ProxyConfigWithAnnotation`, and
//!   `net-proxy-resolution-s1` gives neither `ProxyConfig` nor
//!   `ProxyConfigWithAnnotation` a `Clone`.
//! - `net/cert/nss_profile_filter_chromeos.cc` and `.h`
//! - `net/log/trace_net_log_observer.cc` and `.h`
//! - `chrome/renderer/instant_restricted_id_cache.h`
//! - `chrome/app/chrome_crash_user_streams.cc` and `.h`
//!
//! ## Tests not ported
//!
//! The tests of the files above that are not ported are not ported either.
//! The ported files have their tests in their modules:
//!
//! - `net/base/net_platform_api_util_unittest.cc`: `CopyStringAndNulToSpan`
//!   and `SpanWithNulToStringView` are in `net_platform_api_util`.
//! - `net/base/prioritized_dispatcher_unittest.cc`: all 21 tests, in the module
//!   `prioritized_dispatcher::tests`. `ValidateAdditionalCapacityForSocketPool`
//!   is copied from `net/socket/socket_test_util.cc` into that module, and its
//!   random numbers are a seeded `TestRandom`, not the system's.
//! - `net/base/host_mapping_rules_unittest.cc`: all 7 tests, in
//!   `host_mapping_rules::tests`. Its IDNA is `AsciiIdna`, which lower-cases
//!   ASCII hosts and has no result for other hosts.
//! - `chrome/renderer/accessibility/phrase_segmentation/tokenizer_unittest.cc`:
//!   all 7 tests, in `phrase_segmentation_tokenizer::tests`. The word breaks
//!   come from a stand-in segmenter in the tests, which gives the breaks of ICU
//!   for these texts. ICU's word rules themselves are not tested here.
//! - `net/nqe/socket_watcher_unittest.cc`: all 4 tests, in
//!   `socket_watcher::tests`. Their task runner runs the posted tasks when the
//!   test calls `run_until_idle`, as `RunLoop().RunUntilIdle()` does.
//! - `chrome/renderer/media/flash_embed_rewrite_unittest.cc`: the three tests
//!   are in `flash_embed_rewrite::tests`.
//!
//! The other unit tests of the files above are not ported, with the files.
//!
//! ## Differences from the C++
//!
//! - `net_platform_api_util` works on bytes (`&[u8]` and `&mut [u8]`), because
//!   the C++ `char` spans hold arbitrary bytes. `CopyStringAndNulToSpan` panics
//!   where the C++ CHECKs, when the destination has no room for the NUL byte.
//! - `notification_style` takes the sizes from the constants of
//!   `ui/message_center/public/cpp/message_center_constants.h` and does not
//!   read them from the C++ headers at run time.
//! - `PrioritizedDispatcher` takes `&self` everywhere, so a job may call back
//!   into the dispatcher from `start`. Its `Job` is `Rc<dyn Job>`, which the
//!   dispatcher shares instead of holding a raw pointer.
//! - `HostMappingRules::rewrite_scheme_host_port` treats a host that is not
//!   valid UTF-8 as a host that does not match.

pub mod flash_embed_rewrite;
pub mod host_mapping_rules;
pub mod net_platform_api_util;
pub mod notification_style;
pub mod phrase_segmentation_tokenizer;
pub mod prioritized_dispatcher;
pub mod socket_watcher;
