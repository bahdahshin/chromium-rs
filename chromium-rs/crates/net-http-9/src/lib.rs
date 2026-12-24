// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the HTTP cache helpers and response header parsers in Chromium's
//! `net/http/` directory.
//!
//! ## C++ files covered
//!
//! - `net/http/http_cache_util.{h,cc}`: load flags for request headers, and
//!   the validation headers (`If-Modified-Since`, `If-None-Match`).
//! - `net/http/http_chunked_decoder.{h,cc}`: the decoder for the chunked
//!   transfer coding. Only the C++ algorithm. See "Not ported".
//! - `net/http/http_connection_info.{h,cc}`: the connection kind enum and its
//!   names.
//! - `net/http/http_content_disposition.{h,cc}`: the Content-Disposition
//!   parser (RFC 6266, RFC 5987 and RFC 2047).
//! - `net/http/http_cookie_indices.{h,cc}`: the Cookie-Indices header parser
//!   and the hash of the cookies named by it.
//!
//! The unit tests of these files are ported in each module's `tests`.
//!
//! ## Not ported
//!
//! - `net/http/http_cache_writers.{h,cc}` (`HttpCache::Writers`). This is a
//!   state machine that drives network reads, disk cache writes, compression
//!   and the callbacks of each waiting transaction. Almost every branch
//!   calls into `HttpCache`, `ActiveEntry`, the disk entry, `HttpTransaction`
//!   or `CacheBodyCompressor`. Porting it would mean inventing an interface for
//!   all of them, so the file is left out.
//! - `HttpChunkedDecoder`'s Rust implementation. The C++ class switches
//!   between its own code and a Rust library through the
//!   `kHttpChunkedDecoderInRust` feature and `CreateForTesting(bool)`. Only
//!   the C++ algorithm is here. The fuzz test that compares the two
//!   implementations (`DecodeParity`) is left out for the same reason.
//! - Charset conversion and Unicode normalization. `base::ConvertToUTF16`,
//!   `ConvertToUtf8`, `ConvertToUtf8AndNormalize`, `SysNativeMBToWide` and
//!   the Unicode NFC normalization are not in `chromium-base`. They are
//!   supplied through the `CharsetConverter` trait.
//! - `HttpRequestHeaders`, `HttpResponseHeaders` and the RFC 8941 list parser
//!   (`structured_headers`). They are supplied through the `RequestHeaders`,
//!   `ResponseHeaders` and `StructuredListParser` traits.
//! - SHA-256 (`crypto::hash::Sha256`). It is supplied through the `Sha256`
//!   trait. This crate implements no cryptography.
//!
//! ## Tests not ported
//!
//! - `http_cache_writers_unittest.cc`: all 28 tests, because the file is not
//!   ported.
//! - `http_chunked_decoder_unittest.cc`: `DecodeParity`, the fuzz test that
//!   compares the C++ and Rust decoders.
//! - `http_content_disposition_unittest.cc`, `Filename` and `tc2231`: the
//!   cases below need a charset other than UTF-8, or Unicode normalization.
//!   The test double converts only UTF-8, so these cases are left out:
//!   - Values in EUC-JP, EUC-KR (`euc-kr`, `Euc-Kr`, `ksc5601`), `iso88591`,
//!     `iso-8859-1`, `windows-1252`, `windows-1253` and `iso-8859-7`. Some of
//!     these fail in the test double for a different reason than the C++
//!     test, so they are left out rather than compared.
//!   - `filename*=UTF-8''foo-a%cc%88.html`, which needs NFC normalization to
//!     give `foo-\u{e4}.html`.
//!   - The cases in `#ifdef ICU_SHOULD_FAIL_CONVERSION_ON_INVALID_CHARACTER`
//!     and `#if 0`. Those blocks are not compiled in Chromium's default
//!     configuration, so they are not ported.
//!   - The `Rust`/`Cpp` parameter of each test. The C++ suite runs every test
//!     twice, once with the headers constructor and once with the string
//!     constructor. Both are run here. The `Rust` variant in the C++ suite is
//!     not part of this crate.
//! - `http_cookie_indices_unittest.cc`: none. The structured header parser is
//!   replaced by a test double that knows the inputs of these tests.
//!   `HashCookieIndices` tests use a test SHA-256 double. Equal inputs give
//!   equal digests, and the inputs of these tests give different digests.
//!
//! ## Differences from the C++
//!
//! - Functions that can fail return `Option` or `Result` instead of an
//!   `int` or `bool` with an output parameter. The chunked decoder's error is
//!   `InvalidChunkedEncoding`. Its C++ code value, `ERR_INVALID_CHUNKED_ENCODING`
//!   (-321), is exported as a constant.
//! - `HttpChunkedDecoder::bytes_after_eof` is a `usize`, not an `int`.
//! - `HashCookieIndices` returns `None` where the C++ `CHECK`s fail: the
//!   indices are not sorted and unique, or the pickle would be too large.
//!   `ParseCookieIndices` returns `None` where its `IsValidCookieName` `CHECK`
//!   would fail. The C++ code crashes in these cases. That cannot happen with
//!   the filter that runs first, so this is only a defensive fallback.
//! - The hash input is a `base::Pickle` payload. It is written little-endian,
//!   which matches the C++ code only on little-endian platforms. The hash must
//!   not be stored across builds.
//! - `HttpConnectionInfoToString` for `kDEPRECATED_SPDY2` returns `"spdy/3"`.
//!   The C++ code calls `NOTREACHED()` and then falls through to the same
//!   case. This port does not stop the process.
//! - Content-Disposition parse flags and cache load flags are `u32` and `i32`
//!   values with the same bit meanings as the C++ ints.
//! - A `filename*` charset name that is not valid UTF-8 is a failure. The
//!   C++ code would pass the name to the converter, which does not know it.
//! - Header values are byte slices, because HTTP header values need not be
//!   UTF-8.
//! - `ResponseHeaders::header_values` returns the raw value of each header
//!   line. The C++ parser splits coalescable lines on commas when it parses
//!   them. The default `enumerate_header` and `get_normalized_header`
//!   reproduce that split, so an implementation should not split again.

pub mod headers;
pub mod http_cache_util;
pub mod http_chunked_decoder;
pub mod http_connection_info;
pub mod http_content_disposition;
pub mod http_cookie_indices;
