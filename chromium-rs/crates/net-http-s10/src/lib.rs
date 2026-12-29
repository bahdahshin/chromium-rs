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
//! - `net/http/http_basic_stream.{h,cc}`, in [`http_basic_stream`]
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
//! - `third_party/blink/renderer/platform/audio/cpu/x86/vector_math_x86.h`,
//!   `vector_math_impl.h`, `vector_math_sse.{h,cc}` and
//!   `vector_math_avx.{h,cc}`, in [`vector_math::x86`]
//!
//! ## Not ported
//!
//! - The NEON code of `vector_math` (`cpu/arm/vector_math_neon.h`) and the
//!   Apple code (`mac/vector_math_mac.h`) are not ported. The C++ uses NEON on
//!   Linux arm and aarch64, and the Apple code on Apple systems. This port runs
//!   the x86 code on every machine instead (see Differences). Its results were
//!   not compared with the NEON code.
//! - `URLPattern::MatchesSecurityOrigin` (`extensions/common/url_pattern.cc`)
//!   is in no crate. The built-in host lookup takes it as the trait method
//!   `BuiltInHostTable::matches_security_origin`. The pattern parser and matcher
//!   are not ported here.
//! - The classes that `NativeMessageHost::Create` constructs, which are in
//!   `native_message_process_host.cc`, `native_process_launcher.cc` and the
//!   browser context, outside this slice: the process host class (its `Launch`
//!   and its message handling), the launcher of each platform, and the profile.
//!   `create_process_host` and `create_built_in_host` take them as traits.
//!
//! ## Tests not ported
//!
//! - `http_cache_util_unittest.cc`: `ValidationHeadersTest.Match` is ported as
//!   `http_cache_util::tests::validation_headers_match`.
//! - `http_cache_writers_unittest.cc`: all 28 `TEST_F` are ported in
//!   `http_cache_writers::tests`, with the same names, inputs and expected
//!   values. The zstd tests are included, since the port treats
//!   `NET_DISABLE_ZSTD_COMPRESS` as not defined. The differences are:
//!   - `ReadMultipleNetworkReadFailed` gets its network error from the fixture,
//!     not from a transaction with the URL `http://failure.example/`.
//!   - `ReadCacheWriteFailure` makes the write fail by setting `fail_writes` on
//!     the fake disk entry. The C++ sets the soft failure mask and opens the
//!     entry again. Both make the write fail with the same error, which the
//!     writers turn into `ERR_CACHE_WRITE_FAILURE`.
//!   - The three tests that use `RunUntil` on a deferred write run the queue
//!     until it is idle, and then check the state of the fake. The fake holds
//!     the deferred write in its `resume` slot.
//! - `vector_math_test.cc`: all 11 `TEST_F` are ported in
//!   `vector_math::vector_math_test`. The memory layouts are float offsets into
//!   the `Vec<f32>` buffers. They match the C++ byte alignments only when the
//!   buffer starts on a 32-byte boundary, which is not guaranteed, so the
//!   aligned and unaligned kernels are not each covered by a fixed layout.
//! - `print_settings_conversion_chromeos_unittest.cc`: both tests are ported in
//!   `print_settings_conversion_chromeos::tests`.
//! - `net/http/http_basic_stream` has no unit test file in the slice.
//!   `http_basic_stream::tests` runs the stream with a fake state and a fake
//!   parser.
//!
//! ## Differences from the C++
//!
//! - `HttpBasicStream` is generic over the state, [`http_basic_stream::HttpBasicState`],
//!   which holds the connection and creates the parser in `initialize`. The
//!   parser is [`http_basic_stream::HttpStreamParser`]. Both are traits, since
//!   `HttpBasicState` and `HttpStreamParser` are in no crate. The C++
//!   constructor takes no clock, so the port takes an `Rc<dyn Clock>` for
//!   `base::TimeTicks::Now()`.
//! - `HttpBasicStream::get_alternative_service` returns only the result. The
//!   C++ never sets its output and returns false.
//! - `RenewStreamForAuth`'s checks are `debug_assert!`: they run in debug
//!   builds only.
//! - `HttpBasicStream::drain` returns the response body drainer, not yet
//!   started. The owner stores it, starts it with its `ResponseDrainerOwner`,
//!   and removes it when the drainer reports. The C++ `Drain` does the store
//!   and the start in `StartResponseDrainer`. The pending reads of a drainer
//!   hold it only weakly, so a drainer that the owner does not keep is dropped,
//!   and so is its stream.
//! - `HttpBasicStream::get_load_timing_info` asks the state first, then the
//!   parser, as the C++ does. The handshake time is kept in a shared cell,
//!   which the callback of the handshake fills.
//! - `HttpCache::Writers` holds its state in a `RefCell`, and the writers are
//!   `Rc`-owned. The C++ `weak_this` check after each state step is not ported.
//!   The loop holds a strong reference, so the writers are destroyed after the
//!   loop, not in the middle of it. The cache callback still runs at the end
//!   of the loop, as in C++.
//! - The cache callback holds the cache with `Rc`, where the C++ holds
//!   `cache_->GetWeakPtr()`. So the callback runs even if the cache is
//!   otherwise dropped.
//! - The waiting transactions are completed in the order of their ids, where
//!   the C++ map is ordered by pointer.
//! - A waiting transaction whose buffer cannot take the data of the active read
//!   is completed with `ERR_FAILED`.
//! - `Read` of a transaction that is already waiting keeps its first entry, as
//!   `std::map::emplace` does. The callback of the second read is dropped
//!   without running.
//! - The writers take the cache, the entry and the transactions through the
//!   traits `WriterCache`, `WriterEntry` and `WriterTransaction`, and the
//!   compressor through `CacheBodyCompressor`. Those are the parts of
//!   `HttpCache`, `ActiveEntry`, `HttpCache::Transaction` and the zstd and
//!   brotli compressors that the writers call. `CacheWriterHooks` implements
//!   `WriterCache` over `net_http_s5`'s `CacheHandle`, so the cache calls are
//!   queued as the other cache calls are.
//! - Without response headers, `ShouldTruncate` does not truncate the entry,
//!   and it clears `should_keep_entry`. Without a content length, it returns
//!   false before the length check.
//! - `vector_math` runs the x86 code of `cpu/x86` on every machine. Each SSE or
//!   AVX register is an array of 4 or 8 lanes, and each lane does the operation
//!   of the instruction in the same order. The alignment split follows the real
//!   address of the first source slice. The AVX choice follows
//!   `is_x86_feature_detected!("avx")` on x86, and is off elsewhere.
//! - The random inputs of the `vector_math` tests use the distributions of
//!   libstdc++ for `std::minstd_rand`. The first four float draws and the first
//!   six index draws were compared with a run of g++ on libstdc++, with the same
//!   seed. Chromium builds with libc++, whose distributions were not compared.
//! - `URLRequestContextGetter`'s deleter is `url_request_context_getter::on_destruct`
//!   and `NetworkThreadDrop`. When the caller is not on the network thread, the
//!   drop is posted with `SingleThreadTaskRunner::delete_soon`. If the runner
//!   gives the task back, it is leaked, as the C++ leaks the object. The getter
//!   must be `Send` for this. A getter that holds an `Rc` is not `Send`, and
//!   its owner must drop it on the network thread.
//! - `URLRequestContextGetter::AddObserver` and `RemoveObserver` are public here.
//!   In C++ they are private, with the friends `URLFetcherCore` and
//!   `web::NetworkContextOwner`, which are not in this crate. They must still
//!   run on the network thread.
//! - `NativeMessageHost::Client` is passed to `start` as `Rc<dyn Client>`. The
//!   C++ takes a non-owning `Client*`.
//! - `NativeMessageHost::Create` passes the `gfx::NativeView`, the
//!   `require_native_initiated_connections` flag (false), the empty `connect_id`
//!   and `error_arg`, and the profile to `NativeProcessLauncher::CreateDefault`
//!   through [`native_message_host::NativeProcessLauncherFactory::create_default_with_args`]
//!   and [`native_message_host::CreateDefaultArgs`]. The method
//!   [`native_message_host::NativeProcessLauncherFactory::create_default`] takes
//!   only the user-level flag and the profile directory; its default body of
//!   `create_default_with_args` passes only those two, so a factory that uses
//!   the other arguments overrides `create_default_with_args`.
//!   [`native_message_host::create_process_host`] has no window and passes
//!   `None`, as for a background page. The window comes with
//!   [`native_message_host::create_process_host_with_native_view`].
//! - `ValidationHeaders::MaybeCreate` returns `Result<Option<_>, &str>`, as
//!   `base::expected<std::optional<_>, string_view>` does.
//! - `ConvertJobSettingToClientInfo` returns `None` where the C++ fails a
//!   `CHECK` (a missing key, or an item that is not a dictionary). A type
//!   number that is not an IPP client type also gives `None`, while the C++
//!   casts it without a check.
//! - Header names and values are `&[u8]` and `Vec<u8>`, not `std::string`.
//! - `ConvertClientInfoToJobSetting` and `ConvertJobSettingToClientInfo` use
//!   `chromium_base::value::List` for `base::ListValue`.
//! - The `NativeMessageHost` messages are `&[u8]`. The task runner is an
//!   `Rc<dyn SingleThreadTaskRunner>`, and `SingleThreadTaskRunner` is a trait
//!   here, since `chromium-base` has none.
//! - `URLRequestContextGetter` is a trait with an associated state type,
//!   [`url_request_context_getter::URLRequestContextGetterBase`], which holds
//!   the observers. The observer list holds the observers weakly: an observer
//!   that is dropped without `remove_observer` is skipped.

pub mod http_basic_stream;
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

    /// `DeleteSoon`'s post: runs `task` on the thread of this runner. The
    /// default runs it now when the caller is already on that thread, and
    /// otherwise gives it back. A runner that is gone also gives the task back;
    /// the caller then leaks it, as the C++ leaks the object.
    fn delete_soon(&self, task: Box<dyn FnOnce() + Send>) -> Result<(), Box<dyn FnOnce() + Send>> {
        if self.belongs_to_current_thread() {
            task();
            Ok(())
        } else {
            Err(task)
        }
    }
}
