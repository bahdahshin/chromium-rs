// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these C++ files:
//!
//! - `net/disk_cache/simple/simple_file_enumerator.h` and `.cc` (POSIX branch)
//! - `net/disk_cache/simple/simple_file_tracker.h` and `.cc`
//! - `net/disk_cache/simple/simple_util.h` and `.cc`, and `simple_util_posix.cc`
//! - `net/disk_cache/sql/sql_shared_cache_index_database_queries.h`
//! - `net/http/oblivious_http_config.h`
//! - `net/quic/web_transport_send_stream_stats.h`
//! - `net/cert/ct_log_verifier_util.h` and `.cc`
//! - `net/websockets/websocket_chunk_assembler.h` and `.cc`
//! - `net/websockets/websocket_deflater.h` and `.cc`
//! - `net/dns/https_record_rdata.h` and `.cc`
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `net/disk_cache/simple/simple_util_win.cc`: Windows only.
//! - `net/disk_cache/simple/simple_file_enumerator.cc`, the `#else` branch,
//!   which uses `base::FileEnumerator`: Windows only. The POSIX branch is
//!   ported.
//! - `net/http/oblivious_http_config.h`: it only includes the quiche header
//!   `oblivious_http_header_key_config.h`, which no crate has. The file is
//!   incomplete for that reason.
//! - `net/websockets/websocket_deflater.cc`: the `libz-rs-sys` variant
//!   (`features::kRustZlibInWebSockets`). The zlib calls are a trait,
//!   [`websocket_deflater::RawDeflate`], that the caller implements.
//! - `net/disk_cache/simple/simple_synchronous_entry.h`, `cache_file.h` and
//!   `basic_cache_file.h`: the entry is the trait
//!   [`simple_file_tracker::SimpleSynchronousEntry`], and the file is
//!   `net_http_s4::cache_file::CacheFile`. Their implementations are not ported.
//!
//! ## Tests not ported
//!
//! - `net/disk_cache/sql/sql_shared_cache_index_database_queries_unittest.cc`,
//!   `AllQueriesHaveValidPlan`: it opens `SqlSharedCacheIndexDatabase`, whose
//!   implementation `net/disk_cache/sql/sql_shared_cache_index_database.cc` is
//!   in no slice, and compares the SQLite query plans. The statements are
//!   checked only for being non-empty, and for the last query.
//! - `net/websockets/websocket_deflater_test.cc`, six of the seven `TEST_P`s
//!   (`DeflateHelloTakeOverContext`, `DeflateHelloDoNotTakeOverContext`,
//!   `MultipleAddBytesCalls`, `GetMultipleDeflatedOutput`, `WindowBits8`,
//!   `WindowBits10`, each for both zlib variants): their expected values are
//!   the bytes of zlib's output. No zlib is in the tree, and the crate takes
//!   zlib as a trait. The Rust port has no `kRustZlibInWebSockets` variant,
//!   so each test exists once.
//!
//! All other C++ tests of these files are ported, with the same inputs and
//! expected values, except that the deflater tests listed above are not:
//!
//! - `simple_file_enumerator_unittest.cc`: `Root` and `NotFound`. The test
//!   data file of the C++ test is not in the tree, so the test writes a file
//!   with the same 13 bytes.
//! - `simple_file_tracker_unittest.cc`: `Basic`, `Collision`, `Reopen`,
//!   `PointerStability`, `Doom` and `OverLimit`. They use a stand-in for
//!   `SimpleSynchronousEntry` (see above), and a file on disk. The histogram
//!   expectations of `OverLimit` are checked with
//!   `chromium_base::metrics::Histograms`.
//! - `simple_util_unittest.cc`: `ConvertEntryHashKeyToHexString`,
//!   `GetEntryHashKey`, `GetEntryHashKeyFromHexString` and `SizesAndOffsets`.
//!   The SHA-1 is the reference implementation from `crypto-s1`.
//! - `websocket_deflater_test.cc`, `Construct`: ported with a stand-in zlib
//!   that is never asked to compress, since an empty stream needs no
//!   compression.
//! - `https_record_rdata_unittest.cc`: `ParsesAlias`, `ParseAliasWithEmptyName`,
//!   `IgnoreAliasParams`, `ParsesService`, `ServiceWithMalformedDataAtEnd`,
//!   `RejectCorruptRdata`, `AliasIsEqualRejectsWrongType` and
//!   `ServiceIsEqualRejectsWrongType`.
//!
//! ## Differences from the C++
//!
//! - The file tracker keeps its state in a `RefCell` and its files in `Rc`s,
//!   because [`net_http_s4::cache_file::CacheFile`] has no `Send` bound. A
//!   tracker is therefore for one thread. The C++ lock is not needed for that.
//! - Assigning a new [`simple_file_tracker::FileHandle`] over a live one
//!   drops the old one, which releases its file. Moving a handle leaves the
//!   source empty.
//! - [`simple_file_tracker::FileHandle::get`] gives a guard that borrows the
//!   file mutably. A second `get` while the first guard is alive panics, where
//!   the C++ gives two raw pointers. `FileHandle::is_ok` does not borrow the
//!   file: it reads the validity that the file had when the tracker received
//!   it.
//! - The owner of a file is identified by its address, as in C++. An owner
//!   that is not registered makes the tracker panic (the C++ `CHECK` and
//!   `LOG(DFATAL)`).
//! - `SimpleFileEnumerator` is an `Iterator`. The interface
//!   `net_http_s4::disk_cache::SimpleFileEnumerator` is not implemented, since
//!   both would give a second `next`.
//! - The file descriptor limiter records its samples in a
//!   [`chromium_base::metrics::Histograms`] passed to the tracker, not in UMA.
//! - SHA-1 (in `GetEntryHashKey`) and SHA-256 (in `HashNodes`) come from the
//!   caller as traits, as BoringSSL is not ported. The CRC-32 is written here
//!   with the same polynomial as zlib's `crc32`.
//! - `GetEntryHashKeyFromHexString` returns `Option<u64>`, not a bool and an
//!   out parameter. It takes bytes, and skips a `0x` or `0X` prefix as
//!   `base::HexStringToUInt64` does. Its digits are checked one by one, so a
//!   `+` is refused.
//! - Names, keys and ALPN IDs are byte strings (`Vec<u8>`, `&[u8]`), as the C++
//!   `std::string` is. Nothing is checked for UTF-8.
//! - `WebSocketChunkAssembler::HandleChunk` returns the frame with a lifetime
//!   that ties it to the chunk's payload, or to the assembler for a control
//!   frame. The C++ frame holds a span.
//! - `WebSocketDeflater` takes its zlib stream as a `Box<dyn RawDeflate>` in
//!   the constructor. `NUM_CONTEXT_TAKEOVER_MODE_TYPES` is an associated
//!   constant of [`websocket_deflater::ContextTakeOverMode`].
//! - The size conversions of `simple_util` (`GetDataSizeFromFileSize` and
//!   `GetFileSizeFromDataSize`) wrap on overflow, as the C++ `uint64_t`
//!   arithmetic does. They do not panic in debug builds.
//! - `HttpsRecordRdata` is an enum with two variants, not a class hierarchy.
//!   Its `AsAliasForm` and `AsServiceForm` panic where the C++ `CHECK`s fail.

pub mod ct_log_verifier_util;
pub mod https_record_rdata;
pub mod oblivious_http_config;
pub mod simple_file_enumerator;
pub mod simple_file_tracker;
pub mod simple_util;
pub mod sql_shared_cache_index_database_queries;
pub mod web_transport_send_stream_stats;
pub mod websocket_chunk_assembler;
pub mod websocket_deflater;
