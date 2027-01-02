// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the C++ files of this slice, which is partly done.
//!
//! ## State
//!
//! This crate has not been accepted, because many of its files are not ported,
//! and others have not been compared with the C++.
//!
//! ## C++ files ported
//!
//! - `chrome/browser/storage_access_api/site_pair_cache.h` and `.cc`:
//!   [`site_pair_cache`]. `Insert` takes the URL functions and the suffix set
//!   that `SchemefulSite` needs, as the other ports of this workspace do.
//! - `chrome/browser/ui/frame/window_frame_util.h` and `.cc`:
//!   [`window_frame_util`]. The functions are compiled on every system in C++,
//!   so they are ported on every system here.
//! - `skia/ext/skcolorspace_ext.h` and `.cc`: [`skcolorspace_ext`]. The
//!   `SkColorSpace` methods are a trait, [`skcolorspace_ext::SkColorSpaceApi`].
//! - `media/base/demuxer_memory_limit_cast.cc`: [`demuxer_memory_limit_cast`].
//! - `media/cdm/cenc_decryptor.h` and `.cc`: [`cenc_decryptor`]. The AES-CTR
//!   primitive is the trait `Primitives` of `crypto-s1`, passed by the caller.
//! - `chrome/browser/ash/input_method/input_method_options_observer.h` and `.cc`:
//!   [`input_method_options_observer`].
//! - `chrome/browser/policy/client_data_delegate_desktop.h` and `.cc`:
//!   [`client_data_delegate_desktop`].
//! - `chrome/browser/ui/autofill/email_verifier/email_verification_prompt_utils.h`
//!   and `.cc`: [`email_verification_prompt_utils`]. The `l10n_util` lookups
//!   are the trait [`email_verification_prompt_utils::EmailVerifierStrings`].
//!   The message ids are an enum, and their numbers are not written here.
//! - `chrome/browser/notifications/scheduler/internal/icon_converter_result.h`
//!   and `.cc`: [`icon_converter_result`].
//! - `ui/gl/scoped_gl_framebuffer.h` and `.cc`: [`scoped_gl_framebuffer`]. The GL
//!   calls are the trait [`scoped_gl_framebuffer::GlFramebufferApi`]. The C++
//!   global of the current context is a `thread_local!` slot.
//!
//! ## Not ported
//!
//! The rest of the slice is not ported yet. Its files are listed as `missing`
//! in `PORTED.tsv`. These are the C++ files of the slice that have no module:
//!
//! - `chrome/browser/ash/dbus/smb_fs_service_provider.h` and `.cc`
//! - `chrome/browser/ash/input_method/diacritics_insensitive_string_comparator.h` and `.cc`
//! - `chrome/browser/ash/policy/reporting/metrics_reporting/cros_reporting_settings.h` and `.cc`
//! - `chrome/browser/browser_switcher/alternative_browser_driver.h`
//! - `chrome/browser/crash_upload_list/crash_upload_list_chromeos.h` and `.cc`
//! - `chrome/browser/glic/media/glic_media_link_helper.h` and `.cc`
//! - `chrome/browser/media/autoplay_policy_status_observer.h` and `.cc`
//! - `chrome/browser/media/webrtc/thumbnail_capturer.h` and `.cc`
//! - `chrome/browser/media/webrtc/desktop_capturer_wrapper.h` and `.cc`
//! - `chrome/browser/metrics/structured/chrome_event_storage.h` and `.cc`
//! - `chrome/browser/notifications/scheduler/public/display_agent.h` and `.cc`
//! - `chrome/browser/password_manager/password_change/cross_origin_navigation_observer.h` and `.cc`
//! - `chrome/browser/safe_browsing/client_side_detection/intelligent_scan_delegate/client_side_detection_intelligent_scan_delegate_desktop.h` and `.cc`
//! - `chrome/browser/ui/confirm_bubble_model.h` and `.cc`
//! - `chrome/services/util_win/uia_window_identity.h` and `.cc`: compiled only
//!   for Windows, so not ported here.
//! - `remoting/host/chromeos/skia_bitmap_desktop_frame.h` and `.cc`
//! - `skia/public/mojom/skcolorspace_primaries_mojom_traits.h`
//! - `ui/base/webui/i18n_source_stream.h` and `.cc`
//! - `ui/display/mojom/screen_infos_mojom_traits.h` and `.cc`
//!
//! ## Tests not ported
//!
//! Ported, with the same inputs and expected values as the C++:
//!
//! - `chrome/browser/storage_access_api/site_pair_cache_unittest.cc`: all six
//!   `TEST`s, in `site_pair_cache_tests.rs`.
//! - `media/base/demuxer_memory_limit_cast_unittest.cc`: all three `TEST`s, in
//!   `demuxer_memory_limit_cast_tests.rs`.
//! - `chrome/browser/ash/input_method/input_method_options_observer_unittest.cc`:
//!   all three `TEST_F`s, in `input_method_options_observer_tests.rs`. The
//!   profile is a pref service with the three prefs that the tests use.
//! - `chrome/browser/policy/client_data_delegate_desktop_unittest.cc`: its one
//!   `TEST`, in `client_data_delegate_desktop_tests.rs`. The task environment
//!   is not needed, since the callback runs at once.
//! - `media/cdm/cenc_decryptor_unittest.cc`: all nine `TEST`s, in
//!   `cenc_decryptor_tests.rs`. The encryption in them uses `ReferencePrimitives`
//!   of `crypto-s1`, a test-only implementation.
//! - `chrome/browser/ui/autofill/email_verifier/email_verification_prompt_utils_unittest.cc`:
//!   its one `TEST`, in the `tests` module of `email_verification_prompt_utils.rs`.
//!   The resource bundle is a fake with English texts of its own.
//! - `ui/gl/scoped_gl_framebuffer_unittest.cc`: its three `TEST_F`s, in the
//!   `tests` module of `scoped_gl_framebuffer.rs`. The GL mock is a fake that
//!   records the deletions. A fourth test covers `release`.
//!
//! Not ported, because the file that they test is not ported yet:
//!
//! - `chrome/browser/ash/input_method/diacritics_insensitive_string_comparator_unittest.cc`
//! - `chrome/browser/ash/policy/reporting/metrics_reporting/cros_reporting_settings_unittest.cc`
//! - `chrome/browser/browser_switcher/alternative_browser_driver_unittest.cc`
//! - `chrome/browser/crash_upload_list/crash_upload_list_chromeos_unittest.cc`
//! - `chrome/browser/glic/media/glic_media_link_helper_unittest.cc`
//! - `chrome/browser/media/autoplay_policy_status_observer_unittest.cc`
//! - `chrome/browser/metrics/structured/chrome_event_storage_unittest.cc`
//! - `chrome/browser/password_manager/password_change/cross_origin_navigation_observer_unittest.cc`
//! - `chrome/browser/safe_browsing/client_side_detection/intelligent_scan_delegate/client_side_detection_intelligent_scan_delegate_desktop_unittest.cc`
//! - `chrome/services/util_win/uia_window_identity_unittest.cc`: Windows only.
//! - `ui/base/webui/i18n_source_stream_unittest.cc`
//! - `ui/display/mojom/screen_infos_mojom_traits_unittest.cc`
//!
//! The tests of `ui/gl/scoped_gl_framebuffer_unittest.cc` are ported above.
//!
//! ## Differences from the C++
//!
//! - `SkColorSpace` is a trait. A null pointer is `None`.
//! - The current GL context's API is a `thread_local!`, not a process global.
//! - The email verifier's `l10n_util` calls are a trait, and the message ids
//!   are an enum without the build-time numbers.
//! - `SK_AlphaOPAQUE` (255) is taken from the ports of this workspace, because
//!   `SkColor.h` is not in the source tree.
//! - `base::ByteSize` is a `usize` of bytes.

pub mod cenc_decryptor;
pub mod client_data_delegate_desktop;
pub mod demuxer_memory_limit_cast;
pub mod email_verification_prompt_utils;
pub mod icon_converter_result;
pub mod input_method_options_observer;
#[cfg(test)]
mod pref_test_support;
pub mod scoped_gl_framebuffer;
pub mod site_pair_cache;
pub mod skcolorspace_ext;
pub mod window_frame_util;
