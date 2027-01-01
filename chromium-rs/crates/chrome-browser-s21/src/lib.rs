// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these files of Chromium.
//!
//! - `chrome/browser/web_applications/model/management_data.{h,cc}` in
//!   [`management_data`], with its unit test.
//! - `chrome/browser/web_applications/scope_extension_info.{h,cc}` in
//!   [`scope_extension_info`].
//! - `chrome/common/auto_start_linux.{h,cc}` in [`auto_start_linux`].
//! - `chrome/common/process_singleton_lock_posix.{h,cc}` in
//!   [`process_singleton_lock_posix`].
//! - `chrome/common/read_anything/read_anything_util.{h,cc}` in
//!   [`read_anything_util`], with its unit test.
//! - `chrome/common/search/ntp_logging_events.h` in [`ntp_logging_events`].
//! - `google_apis/youtube_music/youtube_music_api_request_types.{h,cc}` in
//!   [`youtube_music_api_request_types`], with its unit test.
//! - `google_apis/gcm/engine/connection_handler.{h,cc}` in [`connection_handler`].
//! - `google_apis/gcm/engine/connection_factory.{h,cc}` in [`connection_factory`].
//! - The messages of `chrome/browser/web_applications/proto/web_app_management_data.proto`
//!   in [`web_app_management_data_proto`], and `WebAppScopeExtension` of
//!   `web_app.proto` in [`scope_extension_info::WebAppScopeExtensionProto`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `chrome/install_static/install_constants.h`. It holds the Windows installer
//!   metadata, with GUIDs, CLSIDs and wide strings from `guiddef.h`, and it is
//!   built only for Windows. The row is `missing`, so the file does not count.
//! - The binary encoding of the proto messages. The messages are plain structs,
//!   and no encoder for them is in this crate.
//!
//! ## Tests not ported
//!
//! Every `TEST` of the three unit test files is ported, with the same inputs and
//! expected values.
//!
//! In `management_data_unittest.cc`, the comparisons of `SerializeAsString()`
//! output are replaced by comparisons of the proto structs, which check the
//! same fields and presence. The `EXPECT_CHECK_DEATH` tests are
//! `#[should_panic]` tests.
//!
//! ## Differences from the C++
//!
//! - A Rust move cannot be seen afterwards. The test of the moved-from object
//!   uses `std::mem::take`, which leaves the default value behind.
//! - `ManagementData` keeps the active sources in a set and the data in a map,
//!   as the C++ does. The sources are ordered by their enum values.
//! - `SignedRequest` is generic over its subclass. The C++ class is abstract, so
//!   its subclass gives `UrlFetchRequestHooks`, and `SignedRequest::new` takes that
//!   subclass as the `endpoint` argument.
//! - `ConnectionHandler` and `ConnectionFactory` are traits, and the nested
//!   `ConnectionFactory::ConnectionListener` is the trait [`connection_factory::ConnectionListener`].
//!   `set_connection_listener` takes an `Rc`, and `None` removes the listener,
//!   where C++ takes a raw pointer.
//! - Histogram samples are recorded to a `chromium_base::metrics::Histograms`
//!   that the caller passes in. The bucket limits of the exact-linear histogram
//!   are not part of the record.
//! - Autostart and the process singleton lock take a host that supplies the
//!   environment, the home directory and the file operations, with bytes for
//!   names and contents. `base::nix::GetXDGDirectory` is written in
//!   [`auto_start_linux`].
//! - `FilePath::StripTrailingSeparators` keeps a path that is only `/`.
//! - `base::TimeFormatAsIso8601` of GMT with milliseconds is written in
//!   [`youtube_music_api_request_types`], because `base/i18n` is not ported.
//! - `ReportPlaybackRequestPayload::Params` has no constructor. Its C++
//!   constructor only stores the fields, so a struct literal is used.
//! - The font and language tables of `read_anything_util.cc` are copied from the
//!   C++ sets in their order, by a script.
//! - `CHECK` is `assert!`, and each panic is named in a `# Panics` note.
//! - `PLOG` and `LOG` are left out, and so are the `errno` values that they read.

pub mod auto_start_linux;
pub mod connection_factory;
pub mod connection_handler;
pub mod management_data;
pub mod ntp_logging_events;
pub mod process_singleton_lock_posix;
pub mod read_anything_util;
pub mod scope_extension_info;
pub mod web_app_management_data_proto;
pub mod youtube_music_api_request_types;

#[cfg(test)]
mod management_data_unittest;
#[cfg(test)]
mod read_anything_util_unittest;
#[cfg(test)]
mod youtube_music_api_request_types_unittest;
