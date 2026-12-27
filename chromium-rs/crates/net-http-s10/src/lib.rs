// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of Chromium's `net/http`, `net/url_request`,
//! `extensions/browser/api/messaging`, `printing` and Blink's audio code.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `net/http/http_cache_util.{h,cc}`, in [`http_cache_util`]
//! - `extensions/browser/api/messaging/native_message_host.{h,cc}`, in
//!   [`native_message_host`]
//! - `printing/print_settings_conversion_chromeos.{h,cc}`, in
//!   [`print_settings_conversion_chromeos`]
//! - `net/url_request/url_request_context_getter.{h,cc}`, in
//!   [`url_request_context_getter`]
//! - `third_party/blink/renderer/platform/audio/vector_math.{h,cc}`, in
//!   [`vector_math`]
//!
//! ## Not ported
//!
//! - `net/http/http_basic_stream.{h,cc}`. The stream is built on the
//!   `HttpStream` interface, `HttpBasicState` and `HttpStreamParser`. No crate
//!   has any of them. Porting them means taking many methods as traits, which
//!   was not done in this pass, so every row is `missing`.
//! - `net/http/http_cache_writers.{h,cc}` (`HttpCache::Writers`). It drives
//!   network reads, cache writes, compression and the callbacks of each
//!   waiting transaction, through `HttpCache::Transaction`, `ActiveEntry`, the
//!   disk entry and `CacheBodyCompressor`. Not ported in this pass.
//! - `NativeMessageHost::Create`. It is defined in the platform files, not in
//!   the slice, and needs the browser context, the native messaging host
//!   manifest and process launch.
//! - `PrepareFilterForConv` of `vector_math`. On x86 it fills the prepared
//!   filter for the x86 `Conv`, and that code is in no slice.
//! - `URLRequestContextGetterTraits::Destruct` and
//!   `URLRequestContextGetter::OnDestruct`. The C++ deletes the object on its
//!   network thread. Here the owner drops it, and no thread hop is made.
//!
//! ## Tests not ported
//!
//! - `http_cache_util_unittest.cc`: `ValidationHeadersTest.Match` is ported as
//!   `tests::validation_headers_match`.
//! - `http_cache_writers_unittest.cc`: all tests, because the file is not
//!   ported.
//! - `print_settings_conversion_chromeos_unittest.cc`: both tests are ported.
//! - `http_cache_util_unittest.cc` has no other test.
//!
//! ## Differences from the C++
//!
//! - Header names and values are `&[u8]` and `Vec<u8>`, not `std::string`.
//! - `ValidationHeaders::MaybeCreate` returns `Result<Option<_>, &str>`, as
//!   `base::expected<std::optional<_>, string_view>` does.
//! - `ConvertJobSettingToClientInfo` returns `None` where the C++ fails a
//!   `CHECK` (a missing key, or an item that is not a dictionary). The C++
//!   crashes; this port does not. A type number that is not an IPP client type
//!   also gives `None`, while the C++ casts it without a check.
//! - `ConvertClientInfoToJobSetting` and `ConvertJobSettingToClientInfo` use
//!   `chromium_base::value::List` for `base::ListValue`.
//! - The `NativeMessageHost` messages are `&[u8]`. The task runner is an
//!   `Rc<dyn SingleThreadTaskRunner>`, and `SingleThreadTaskRunner` is a trait
//!   here, since `chromium-base` has none.
//! - `URLRequestContextGetter` is a trait with an associated state type,
//!   [`url_request_context_getter::URLRequestContextGetterBase`], which holds
//!   the observers. The C++ class is reference counted, and this port uses
//!   `Rc` or `Arc` in the owner. The observer list holds the observers weakly:
//!   an observer that is dropped without `remove_observer` is skipped, where
//!   the C++ list would hold a dangling pointer.
//! - `vector_math` uses the scalar code for every CPU, and the in-place calls
//!   are not possible (see the module docs).

pub mod http_cache_util;
pub mod native_message_host;
pub mod print_settings_conversion_chromeos;
pub mod url_request_context_getter;
pub mod vector_math;

/// `base::SingleThreadTaskRunner`, as far as the code in this crate needs it.
/// `chromium-base` has no such trait.
pub trait SingleThreadTaskRunner {
    /// `BelongsToCurrentThread()`.
    fn belongs_to_current_thread(&self) -> bool;
}
