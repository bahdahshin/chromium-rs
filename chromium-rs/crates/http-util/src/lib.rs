// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of parts of Chromium's HTTP header utilities.
//!
//! Ported from these C++ files at Chromium 162.0.8237.0
//! (`82fdee4bb47d792243af8d5b45839a53d47817dc`):
//!
//! - `net/http/http_util.{h,cc}`: the `HttpUtil` static helpers, which are
//!   free functions in [`http_util`], and the three iterator classes, which
//!   are in [`iterators`].
//! - `net/http/http_byte_range.{h,cc}`: [`HttpByteRange`].
//! - `net/http/http_security_headers.{h,cc}`: [`parse_hsts_header`].
//!
//! Ported unit tests, with the C++ inputs and expected values:
//!
//! - `http_byte_range_unittest.cc`: all tests.
//! - `http_security_headers_unittest.cc`: all tests.
//! - `http_util_unittest.cc`: `IsSafeHeader`, the `HeadersIterator` and
//!   `ValuesIterator` tests, `Unquote`, `StrictUnquote`, `Quote`,
//!   `LocateEndOfHeaders`, `LocateEndOfAdditionalHeaders`,
//!   `LocateStartOfStatusLine`, `AssembleRawHeaders`,
//!   `GenerateAcceptLanguageHeader`, `ParseContentRangeHeader`,
//!   `ParseRangeHeader`, the `ParseFetchSingleRange*` tests, the
//!   `NameValuePairsIterator*` tests, `IsValidHeaderValue`, `IsTokenChar`,
//!   `IsToken`, `IsParmName`, `IsLWS`, `TrimLWS`, `IsControlChar`,
//!   `ParseAcceptEncoding`, `ParseContentEncoding`, `ExpandLanguageList` and
//!   `StatusCodesForHistogram`.
//!
//! Not ported from `http_util_unittest.cc`: `ParseContentType`,
//! `ParseContentResetCharset`, `ParseRetryAfterHeader`, `TimeFormatHTTP`,
//! `RequestUrlSanitize`, `HasValidators` and `HasStrongValidators`. Their
//! subjects are listed under "Differences" below. The
//! `ParseFetchSingleRangeNeverCrashes` fuzz test is replaced by the
//! deterministic test in `tests/robustness.rs`.
//!
//! # Differences from the C++
//!
//! Inputs are `&[u8]`, since header values are not guaranteed to be UTF-8.
//! Strings in the output are `Vec<u8>`. Nothing depends on Chromium's `base`
//! library or on `std::string` conversions.
//!
//! Left out, because they need types or parsers that this crate does not have:
//!
//! - `HttpUtil::GenerateRequestLine` and `SpecForRequest`, which need `GURL`.
//! - `HttpUtil::ParseContentType`, `ParseContentResetCharset` and
//!   `HttpResponseHeaders::GetMimeType`, which need `net/base/mime_util`
//!   (`ParseMimeType`).
//! - `HttpUtil::ParseRetryAfterHeader` and `HttpUtil::TimeFormatHTTP`, which
//!   need `base::Time` parsing and formatting. `HasStrongValidators` and
//!   `HasValidators` also need `base::Time::FromString`.
//! - `HttpUtil::HeadersContainMultipleCopiesOfField`, which needs
//!   `HttpResponseHeaders`.
//! - The `HttpUtil::TrimLWS` overload that takes `std::string::const_iterator`.
//! - The `HTTP_LWS` macro, which is replaced by [`http_util::is_lws`].
//! - `kMaxHPKPAgeSecs` and the other HPKP declarations in
//!   `http_security_headers.h`. No HPKP parser is ported.
//! - `StringTokenizer` options that the ported code does not use: whitespace
//!   skipping and `RETURN_DELIMS`.
//! - `HeadersIterator::name_piece` and `values_piece`. Their behaviour is
//!   covered by `name` and `values`, which return borrowed slices instead of
//!   copies.
//!
//! Out-parameters are replaced with return values. Where C++ may leave partial
//! output behind on failure, the Rust version returns `None` with no partial
//! result. This applies to `parse_range_header`, which in C++ can leave some
//! ranges pushed before it fails, and to `parse_accept_encoding`.
//!
//! Other differences:
//!
//! - `HttpByteRange::header_value` (C++ `GetHeaderValue`) returns `None` for an
//!   invalid range. The C++ code only asserts, and then prints whatever the
//!   fields hold.
//! - `HttpByteRange::compute_bounds` returns false, leaving the range
//!   unchanged, when the suffix arithmetic overflows. The C++ code has
//!   undefined behaviour there. This is reachable only through the setters.
//! - `trim_lws_range` clamps `end` to the input length. C++ reads past it.
//! - `NameValuePairsIterator::get_next` returns false after an error, instead
//!   of aborting as the C++ `CHECK` does.
//! - `parse_range_header` checks emptiness of its own output. The C++ version
//!   checks the whole caller-supplied vector.
//! - The C++ `DCHECK` preconditions are not enforced. For example,
//!   `expand_language_list` accepts non-ASCII input, as a release build does.
//! - `parse_hsts_header` returns `std::time::Duration` instead of
//!   `base::TimeDelta`.
//! - Integers are parsed with the rules of `base::StringToInt64`, used for
//!   range headers, and `net::ParseUint32`, used for `max-age`.
//!   `StringToInt64` accepts a leading `+` or `-`. `ParseUint32` accepts
//!   neither. Both reject leading whitespace.
//! - `HttpUtil::GetStatusCodesForHistogram` (`status_codes_for_histogram`)
//!   returns a `Vec<i32>` instead of a `base::span<const int>`.
//! - `parse_content_range_header_for_206` returns an [`http_util::ContentRange`]
//!   instead of three out-parameters that are set to `-1` on failure.
//! - Lookup tables that the C++ builds with `absl::flat_hash_set` or
//!   `std::set` use `BTreeSet` here. The sets keep the same contents, and
//!   iteration order matches `std::set`.
//!
//! The C++ code uses `-1` as the "not specified" value for range positions.
//! That convention is kept, so behaviour matches C++ exactly, including for
//! inputs that set a position to `-1`.

pub mod byte_range;
pub mod http_util;
pub mod iterators;
pub mod security_headers;

mod parse_number;
mod tokenizer;

pub use byte_range::HttpByteRange;
pub use http_util::*;
pub use iterators::{HeadersIterator, NameValuePairsIterator, Quotes, Values, ValuesIterator};
pub use security_headers::{parse_hsts_header, HstsHeader, MAX_HSTS_AGE_SECS};
