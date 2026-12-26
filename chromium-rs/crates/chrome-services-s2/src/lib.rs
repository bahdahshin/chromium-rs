// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these files of Chromium's `chrome/services`, `chrome/common`
//! and `gpu`:
//!
//! - `chrome/services/platform_runtime/platform_runtime_service_impl.{h,cc}`
//! - `chrome/services/readaloud/timeline/playback_timeline.{h,cc}`
//! - `chrome/services/sharing/nearby/nearby_connections_conversions.{h,cc}`
//! - `chrome/services/sharing/nearby/platform/` (the files listed in
//!   `PORTED.tsv`)
//! - `gpu/command_buffer/service/decoder_client.h`
//!
//! ## State
//!
//! This crate has not been accepted, because 15 C++ tests that use the streams
//! and sockets from several threads are not ported, because its types work on
//! one thread only.
//!
//! ## Not ported
//!
//! - `nearby` API types. The Nearby Connections library (`third_party/nearby`)
//!   is not in this tree, so `Strategy`, `Status`, `Medium`, `PayloadProgressStatus`
//!   and the other Nearby types are small stand-ins in
//!   `sharing::nearby::nearby_connections_conversions`. Their values follow the
//!   mojom enums, not the Nearby headers.
//! - The `platform_runtime_test_lib` shared object is not loaded. Its behaviour is
//!   written as a Rust `PlatformRuntimeLibrary` in the unit tests. The C++
//!   `dlopen` of a native library is not ported: the port has no way to load
//!   native code under `#![forbid(unsafe_code)]`-style rules.
//! - ICU break iterators (`TextBreaker`) are not ported. The caller supplies them
//!   through the `SentenceBreaker` and `WordBreaker` traits.
//! - The Bluetooth `mojo::SharedRemote` / `mojo::Remote` of `BluetoothAdapter` and
//!   `BluetoothSocket` are behind the traits `AdapterSync` and
//!   `BluetoothSocketRemote`. The mojo transport itself is not ported.
//! - The `base::ThreadPool` sequences and `SequenceBound` objects of the platform
//!   files are replaced by one `TaskQueue`. Threads are not created.
//! - `LogReadResult`, `LogWriteResult` and the other `base` logging are replaced by
//!   `Histograms` calls. The `LOG` and `DCHECK` messages are not written.
//! - `decoder_client` is only the interface. Its `GpuDiskCacheType` enum has the
//!   values of `gpu_disk_cache_type.h`. The handle and stream output of that
//!   header are not ported.
//! - `base::WaitableEvent`, `base::ScopedAllowBaseSyncPrimitivesForTesting` and
//!   `base::test::TaskEnvironment` are not ported. `CountDownLatch` uses `std`
//!   synchronisation for its wait.
//!
//! ## Tests not ported
//!
//! - `bluetooth_socket_unittest.cc`: `Close_CalledFromMultipleThreads`. It
//!   closes the socket from several threads, and the port has no threads.
//! - `bidirectional_stream_unittest.cc`: `CloseCalledFromMultipleThreads`,
//!   `DestroyWhileReadBlocked`, `DestroyWhileWriteBlocked` and
//!   `DestroyWhileReadAndWriteBlocked`. Each needs a blocked read or write on
//!   another thread, and a blocked call returns `Io` here instead of waiting.
//! - `input_stream_impl_unittest.cc`: `CloseWhileReading`,
//!   `CloseCalledFromMultipleThreads`, `WaitForInFlightReads`,
//!   `ConcurrentReadSupersedesPendingRead` and `ConcurrentReadAndClose`. They
//!   rely on a read blocking on another thread while `Close` runs. A single task
//!   queue cannot interleave those calls.
//! - `output_stream_impl_unittest.cc`: `CloseWhileWriting`,
//!   `CloseCalledFromMultipleThreads`, `WaitForInFlightWrites`,
//!   `ConcurrentWriteSupersedesPendingWrite` and `ConcurrentWriteAndClose`. The
//!   reasons are the same as for the input tests.
//! - `input_stream_impl_unittest.cc` `MultipleChunks` and
//!   `output_stream_impl_unittest.cc` `MultipleChunks` are ported with a 1 MB pipe
//!   that holds the whole message, so no writer thread is needed. The chunked
//!   path is not exercised.
//! - `playback_timeline_unittest.cc` is ported in full, with the ICU breaker
//!   replaced by a rule-based test breaker that only knows ASCII sentence
//!   punctuation and letter or digit words.
//! - `platform_runtime_service_impl_unittest.cc` is ported in full, with the
//!   native library replaced by a Rust fake.
//!
//! ## Differences from the C++
//!
//! - The platform stream and socket types are single-threaded. A read or write
//!   runs the task queue until its result is ready. A read or write that would
//!   block with no task left returns `Exception::Io`. C++ would wait for the
//!   peer.
//! - `platform_runtime`: a header name or value from mojom that is not valid
//!   (checked as the C++ mojom traits check it) makes the port drop the reply
//!   without calling the library. C++ closes the pipe instead, since a target
//!   cannot close its own pipe here. The library is called through the
//!   `PlatformRuntimeLibrary` trait instead of a loaded shared object.
//! - `headers_to_mojom` drops a name that is not UTF-8 instead of failing. Names
//!   are ASCII tokens, so this does not change a valid result.
//! - `playback_timeline` takes its sentence and word boundaries from the traits
//!   `SentenceBreaker` and `WordBreaker`. The `TextBreaker` trait is implemented
//!   for any type that has both, as the C++ class is for ICU.
//! - Chunk text is stored as `Vec<u16>`, so offsets are UTF-16 code units as in
//!   C++. `chunks()` builds a `Vec` of views into the timeline on each call, not
//!   a slice of stored chunks.
//! - The segment text of `SetTextContent` is a Rust `String`, so unpaired UTF-16
//!   surrogates in the mojom `String16` are not represented.
//! - An input read buffer grows as data arrives. C++ allocates the requested
//!   size up front.
//! - `BluetoothAdapter::set_name_with_persist` truncates the name at its first
//!   NUL byte, so the Rust string never reads past its end.
//! - `BluetoothAdapter::get_unique_id` returns 0 and `set_status` returns true, as
//!   the C++ `NOTIMPLEMENTED` stubs do.
//! - The atomic types use `std::sync::atomic` with `SeqCst` ordering, the same
//!   as the default ordering of C++ `std::atomic`.

pub mod gpu;
pub mod platform_runtime;
pub mod readaloud;
pub mod sharing;
