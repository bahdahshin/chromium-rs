// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of files from `net/http`, `net/dns` and `net/filter`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `net/http/http_auth_multi_round_parse.h` and `.cc`: module
//!   [`http_auth_multi_round_parse`]. Complete, with its unit tests.
//! - `net/dns/host_resolver_mdns_listener_impl.h` and `.cc`: module
//!   [`host_resolver_mdns_listener_impl`]. Complete. It has no unit test file.
//! - `net/filter/gzip_source_stream.h` and `.cc`: module
//!   [`gzip_source_stream`]. The logic is complete. zlib's inflate is the
//!   [`gzip_source_stream::Inflate`] trait, and the crate has no implementation
//!   of it.
//! - `net/http/cache_body_compressor.h` and `.cc`: module
//!   [`cache_body_compressor`]. The logic is complete. zstd's streaming API is the
//!   [`cache_body_compressor::ZstdCompressionContext`] trait, and the crate has
//!   no implementation of it.
//! - `net/http/http_stream_parser.h` and `.cc`: module
//!   [`http_stream_parser`]. Complete, with its unit tests (all 53 of
//!   `http_stream_parser_unittest.cc`, in `http_stream_parser::tests`). The
//!   upload body is the [`http_stream_parser::UploadBody`] trait, see below.
//!
//! ## Not ported
//!
//! - Nothing from `http_stream_parser` is left out. The real
//!   `net_base_s4` `UploadDataStream` does not implement
//!   [`http_stream_parser::UploadBody`] yet, so the parser cannot be given that
//!   stream until an implementation is added. The tests use a scripted
//!   `UploadBody` fake.
//!
//! ## Tests not ported
//!
//! - `net/http/cache_body_compressor_unittest.cc`, `CompressibleInputShrinks`:
//!   it checks that zstd's level 1 compressor makes an 8 KiB text pattern
//!   smaller. It exercises zstd's compression ratio and no logic of this crate,
//!   and the crate takes zstd as the trait. The other 8 tests of that file are
//!   in `cache_body_compressor::tests`.
//!
//! The tests of `gzip_source_stream_unittest.cc` (21 tests, in
//! `gzip_source_stream::tests`) and the 8 tests above run against test fakes in
//! `gzip_source_stream::test_support` and `cache_body_compressor::test_support`.
//!
//! ## Differences from the C++
//!
//! - The tests of the gzip filter use a test decoder for stored and fixed
//!   Huffman blocks, with the zlib wrapper and Adler-32. A dynamic Huffman
//!   block panics. Their input is written by a stored-block encoder in place of
//!   `CompressGzip`, so the compressed bytes differ from zlib's. The tests check
//!   the decoded bytes, the return codes and the histograms.
//! - The tests of the gzip filter run once for each combination of buffer size,
//!   sync or async reads and one-byte reads. The C++ `rust_zlib` parameter is
//!   not run: this crate takes the decoder from the caller's factory.
//! - The zstd tests use a streaming context that writes real zstd frames of raw
//!   blocks, with 128 KiB blocks and the output that does not fit kept for the
//!   next call. It does not compress, so the frames are larger than zstd's.
//!   The decoder of the tests reads only such frames.
//! - zlib and zstd are traits, see above. The choice of the Rust zlib
//!   (`features::kRustZlibInNet`) is made by the caller's factory.
//! - Histograms go to a [`chromium_base::metrics::Histograms`] given in the
//!   environment, instead of the global `UMA` functions.
//! - `HostResolverMdnsListenerImpl` takes the IDNA and the clock in its
//!   constructor, where the C++ reads the process-wide ones.
//! - `HostResolverMdnsListenerImpl` has no sequence checker. It is not `Send`.
//! - The zstd output buffer is a `Vec<u8>`. `CacheBodyCompressor::output_buffer`
//!   returns its bytes, not an `IOBuffer`.
//! - `FilterData` writes its output with `IOBuffer::fill` only when it
//!   returns a count above 0, as `FilterSourceStreamImpl` requires.
//! - `HttpStreamParser` takes its feature list, its header dependencies
//!   ([`net_http_s1::http_response_headers::ResponseHeadersDeps`]) and its clock
//!   in its constructor, where the C++ reads the process-wide ones.
//! - `HttpStreamParser` stores its `NetLog` as `NetLogWithSource<'static>`, so
//!   the net log must outlive the parser.
//! - The parser fills a caller's read buffer with `IOBuffer::fill`, which the
//!   `net_base_s4` buffers accept only once (`FillOnceIOBuffer`). The C++ copies
//!   into the buffer's memory directly.
//! - `HttpUtil::HeadersContainMultipleCopiesOfField` (`net/http/http_util.cc`)
//!   is not in the `http-util` crate, which leaves it out because it needs
//!   `HttpResponseHeaders`. The parser has a private function with the same
//!   logic.
//! - The `UploadBody` trait replaces `UploadDataStream` for the parser. Its reads
//!   take a shared `IOBuffer`, so that an asynchronous read can finish later.
//! - The request-headers net-log event passes an empty challenge splitter
//!   (`AuthChallengeParts::default()`). The C++ splits the challenge headers
//!   there, so this event's parameters differ.

pub mod cache_body_compressor;
pub mod gzip_source_stream;
pub mod host_resolver_mdns_listener_impl;
pub mod http_auth_multi_round_parse;
pub mod http_stream_parser;
