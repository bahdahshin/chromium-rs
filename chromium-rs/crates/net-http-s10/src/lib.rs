// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of Chromium's `net/http`, `net/url_request`,
//! `extensions/browser/api/messaging`, `printing` and Blink's audio code.
//!
//! ## State
//!
//! This crate has not been accepted, because the basic HTTP stream is not
//! ported, and the cache writers have not been compared with the C++.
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
//! - `net/http/http_cache_writers.{h,cc}` (`HttpCache::Writers`), in
//!   [`http_cache_writers`]
//! - `third_party/blink/renderer/platform/audio/vector_math.{h,cc}`, in
//!   [`vector_math`]
//!
//! ## Not ported
//!
//! - `net/http/http_basic_stream.{h,cc}`. The stream is built on the
//!   `HttpStream` interface, `HttpBasicState` and `HttpStreamParser`. No crate
//!   has any of them, and this crate does not yet define them as traits, so
//!   every row is `missing`.
//! - The `Writers` trait of `net-http-s5` is not implemented by
//!   [`http_cache_writers::HttpCacheWriters`]. The trait's `TransactionRef`
//!   cannot carry the hooks that the writers need, so the writers use their
//!   own traits instead (see the differences below).
//! - `NativeMessageHost::Create`. Its definitions are in
//!   `chrome/browser/extensions/api/messaging/native_message_process_host.cc`
//!   and `native_message_built_in_host.cc`, not in the slice. They need the
//!   browser context, the native messaging host manifest and process launch.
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
//! - `http_cache_writers_unittest.cc`: all 28 tests are ported in
//!   `http_cache_writers::tests`. The zstd tests are included, since the
//!   port treats `NET_DISABLE_ZSTD_COMPRESS` as not defined.
//! - `vector_math_test.cc`: all 12 tests are ported in
//!   `vector_math::vector_math_test`. The alignment of the C++ memory layouts
//!   is a float offset into a slice, and the random values come from the same
//!   `minstd_rand` seed but are scaled differently.
//! - `print_settings_conversion_chromeos_unittest.cc`: both tests are ported.
//! - No `net/http/http_basic_stream` test file is in the slice.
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
//! - `HttpCache::Writers` holds its state in a `RefCell`, and the writers are
//!   `Rc`-owned. The C++ `weak_this` check after a callback that may destroy
//!   the writers is not ported: the writers hold a strong reference while a
//!   loop runs, so they cannot be destroyed during the loop.
//! - The writers take the cache, the entry and the transactions through the
//!   traits `WriterCache`, `WriterEntry` and `WriterTransaction`, and the
//!   compressor through `CacheBodyCompressor`. Those are the parts of
//!   `HttpCache`, `ActiveEntry`, `HttpCache::Transaction` and the zstd and
//!   brotli compressors that the writers call. `CacheWriterHooks` implements
//!   `WriterCache` over `net_http_s5`'s `CacheHandle`, so the cache calls are
//!   queued as the other cache calls are.
//! - Without response headers, `ShouldTruncate` keeps the entry from being
//!   truncated. Without a content length, it skips the length check.

pub mod http_cache_util;
pub mod http_cache_writers;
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
