// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these files of Chromium's `chrome/services`, `chrome/utility`
//! and `net/disk_cache/sql`:
//!
//! - `chrome/services/file_util/public/cpp/temporary_file_getter.{h,cc}`
//! - `chrome/services/readaloud/audio_segment_queue.{h,cc}`
//! - `chrome/services/readaloud/chunking/text_chunker.{h,cc}`
//! - `chrome/services/readaloud/timeline/timeline_position.h`
//! - `chrome/services/redirection/redirection_service.{h,cc}`
//! - `chrome/services/sharing/nearby/nearby_shared_remotes.{h,cc}`
//! - `chrome/services/sharing/nearby/platform/` (all files)
//! - `chrome/services/sharing/webrtc/p2p_port_allocator.{h,cc}`
//! - `chrome/services/sharing/webrtc/p2p_socket_client_delegate.h`
//! - `chrome/utility/safe_browsing/zip_writer_delegate.h`
//! - `chrome/utility/safe_browsing/archive_analysis_delegate.h`
//! - `net/disk_cache/sql/sql_persistent_store_queries.h`
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `temporary_file_getter`: `GetRemoteTemporaryFileGetter`, which binds the
//!   Mojo receiver, and `RequestTemporaryFile`, whose reply carries a Mojo
//!   handle. The file itself is made by `temporary_file_getter_helper`, which is
//!   ported. The thread pool is not ported: the request runs on the calling
//!   thread.
//! - `p2p_port_allocator.cc` and the constructor of `P2PPortAllocator`: the base
//!   class `webrtc::BasicPortAllocator` is not in the source tree, so its
//!   `PORTALLOCATOR_*` flag values could not be compared. Only `Config` is ported.
//! - `audio_segment_queue`: the `base::PassKey` arguments of `Clear` and
//!   `ClearForTesting` are not enforced. The queue is single-threaded, because it
//!   holds `Rc` segments.
//! - `text_chunker`: the ICU sentence break iterator is a trait,
//!   `SentenceBreaker`, that the caller supplies.
//! - `nearby` API types (`Exception`, `Uuid`, the stream and socket traits and
//!   `absl::Duration`) are stand-ins in `sharing::nearby::platform`.
//! - `NOTIMPLEMENTED` and `LOG` calls are not ported.
//!
//! ## Tests not ported
//!
//! - `condition_variable_unittest.cc`:
//!   `DISABLED_MultipleSequences_BlocksOnWaitAndUnblocksOnNotify` is disabled in
//!   the C++. Here no thread can be seen to be waiting, so a notify could come
//!   before a waiter starts and the test would not be deterministic.
//! - `sql_persistent_store_queries_unittest.cc`: `AllQueriesHaveValidPlan` runs
//!   `EXPLAIN QUERY PLAN` on each query in a separate `sqlite_dev_shell`
//!   process, and compares SQLite's planner output with the expected plans.
//!   SQLite is not in any crate, and `third_party_api::sql` gives no query
//!   plans, so the expected plans are not checked here. The part of the test
//!   that counts the queries needs no SQLite and is ported as
//!   `schema_and_plan_queries_cover_every_query_once`.
//!
//! The thread tests of `audio_segment_queue_unittest.cc` are ported with their
//! calls on one thread (see the Differences section).
//!
//! ## Differences from the C++
//!
//! - Threads: the Nearby mutex and condition variable keep their blocking
//!   behaviour, and the BLE server socket's `accept` still blocks until `close`
//!   on another thread. The audio segment queue, the redirection service and the
//!   nearby remotes are single-threaded.
//! - `text_chunker`: the locale is a BCP-47 `&str`, since `base::i18n::LanguageTag`
//!   is not in any crate.
//! - `audio_segment_queue` tests use segments with the durations of the C++
//!   test buffers. `AudioBuffer` is not a dependency of this crate.
//! - `audio_segment_queue` thread tests: the producer, consumer, pop and clear
//!   calls run on one thread, each test in one fixed order. The C++ checks
//!   which thread destroys a segment. The port checks when it is destroyed.
//! - `Mutex::unlock` checks that the lock is held with a `debug_assert`, which
//!   runs in every debug build, not only under `EXPENSIVE_DCHECKS`.
//! - `text_chunker` tests give the sentence boundaries for each input. They are
//!   worked out by hand from the input and the expected offsets of the C++
//!   tests. ICU is not run.
//! - `input_file`: `Read` never allocates more than the file's length, so a large
//!   requested size does not allocate memory. A negative size fails.
//! - `ble_v2_remote_peripheral`: `GenerateUniqueId` copies the six address bytes
//!   into a `u64` in native byte order, as `memcpy` does.
//! - `archive_analysis_delegate`: the reader and writer types are associated
//!   types, and the nested delegate has the same type as its parent.
//! - `sql_persistent_store_queries`: the module was generated from the header.
//!   It keeps every string, with the adjacent literals joined and the comments
//!   removed.
//! - `bluetooth_utils`: a missing byte of an invalid UUID is read as zero.
//! - `RedirectionService` and the Mojo-bound types: the receiver holds an `Rc`
//!   to the service, so a bound service lives until its pipe is closed.

pub mod file_util;
pub mod net;
pub mod readaloud;
pub mod redirection;
pub mod sharing;
pub mod utility;
