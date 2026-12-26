// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's net/http.
//!
//! ## Files covered
//!
//! - `net/base/parse_number.{h,cc}`, in `parse_number`
//! - `net/base/net_export.h`: only the export macros, which have no Rust
//!   equivalent. See "Differences from the C++".
//! - `net/filter/source_stream_type.h`, in `source_stream_type`
//! - `net/http/http_status_code.{h,cc}` and `net/http/http_status_code_list.h`,
//!   in `http_status_code`
//! - `net/http/http_version.h`, in `http_version`
//! - `net/http/http_log_util.{h,cc}`, in `http_log_util`
//! - `net/http/http_request_headers.{h,cc}`, in `http_request_headers`
//! - `net/http/http_response_headers.{h,cc}`, in `http_response_headers`
//! - `net/http/structured_headers.{h,cc}`, in `structured_headers`. The item
//!   types and the parser are in `sfv`, which is not a port of QUICHE or of the
//!   `sfv` crate. It is written from RFC 9651, with the lenient and strict
//!   behaviour that `structured_headers.cc` and its tests show.
//!
//! ## Not ported
//!
//! The status of each C++ function is in `PORTED.tsv`. These come from the
//! caller, through the `ResponseHeadersDeps` trait, because no crate has them:
//!
//! - Time and MIME parsing: `base::Time::FromUTCString`,
//!   `base::Time::FromString` and `HttpUtil::ParseContentType`.
//! - The feature flag of `Cache-Control: immutable`, and the histogram.
//!
//! ## Tests not ported
//!
//! In `http_response_headers_unittest.cc`: the MIME type and charset of
//! `ContentTypeTest`, which need `HttpUtil::ParseContentType` (the joined
//! header value is tested), and `DefaultDateToGMT`, which needs
//! `base::Time::FromUTCString`.
//!
//! ## Differences from the C++
//!
//! - Header names and values are `&[u8]` and `Vec<u8>`, not `std::string`.
//!   Header parsing does not require UTF-8.
//! - A CHECK is a panic, as for a NUL in a header that the caller adds.
//! - `HttpResponseHeaders::write_into_trace` returns a dictionary. The C++
//!   writes the same structure to perfetto.
//! - `HttpVersion` is `new(major: u16, minor: u16)`.
//! - Decimals in `sfv` are exact integer thousandths, not doubles.
//!   `BareItem::get_decimal` rounds to `f64` only at the end.
//! - `structured_headers.cc` wraps QUICHE and the `sfv` crate. This port
//!   does not, so its behaviour can differ in cases the tests do not cover.
//! - The `sfv` builder helpers return `Option<&mut _>` where C++ returns a
//!   reference, because the Rust container may be empty in principle.
//!
//! ## Known C++ issues
//!
//! - `HttpResponseHeaders::AddHopContentRangeHeaders` inserts `Content-Range`
//!   with capitals, but the PERSIST_SANS_RANGES filter compares lowercase
//!   names. So `Content-Range` is never removed. This port keeps the
//!   behaviour.

pub mod http_log_util;
pub mod http_request_headers;
pub mod http_response_headers;
pub mod http_status_code;
pub mod http_version;
pub mod parse_number;
pub mod sfv;
pub mod source_stream_type;
pub mod structured_headers;
