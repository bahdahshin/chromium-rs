// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium's `net/cookies` files: `canonical_cookie`, `cookie_base`,
//! `cookie_util`, `unique_cookie_key` and `ref_unique_cookie_key`.
//!
//! ## Not ported
//!
//! - The `operator<<` and `PrintTo` functions are Rust's `Debug` output.
//! - `CanonicalCookie::BuildCookieAttributesLine()` is ported, but
//!   `HttpUtil::TimeFormatHTTP()` is not in the `http-util` crate. It is
//!   written as a private function of `canonical_cookie.rs`
//!   (`time_format_http`), from the same formula.
//!
//! ## Tests not ported
//!
//! Ported: all of `cookie_util_unittest.cc` except the Windows branch of
//! `GetCookieDomainWithString_UnknownSchemeUrl`, all of `cookie_base_unittest.cc`,
//! and `CanonicalCookieTest.BuildCookieAttributesLine` of
//! `canonical_cookie_unittest.cc`. The tests are in `cookie_util.rs`,
//! `cookie_util_tests.rs`, `cookie_base.rs` and `canonical_cookie.rs`.
//!
//! Not ported: the other 78 tests of `canonical_cookie_unittest.cc`.
//!
//! ## Differences from the C++
//!
//! - Names and values are `String`. Bytes that are not UTF-8 are replaced when a
//!   cookie line is parsed. The C++ keeps them. The signatures are kept, so
//!   this is not changed here.
//! - The global state of the C++ (feature flags, the public suffix list, the
//!   IDNA tables, the URL functions, the clock and the histograms) is passed in
//!   a `cookie_util::CookieEnv`, so no global is needed.
//! - The virtual methods of `CookieBase` are the trait `CookieBaseOps`. The
//!   `CanonicalCookie` type dereferences to its `CookieBase`.
//! - The C++ `operator==` and `operator<=>` of `CanonicalCookie` are the methods
//!   `unique_eq` and `unique_cmp`, which take the `CookieEnv`.
//! - `CHECK(url_port != PORT_INVALID)` in `CookieBase::IncludeForRequestURL()`
//!   is not ported.
//! - Histogram sampling (`base::ShouldRecordSubsampledMetric()`) is a closure
//!   in `CookieEnv`.
//! - `ProcessBoundString` is not used. On Linux `MaybeEncryptBuffer()` fails, so
//!   the cookie value is stored as plain text, as in the C++ on that platform.
//!   `should_encrypt_cookie_value()` still computes the decision.
//! - `CookieMonster::CookieSorter()` is ported as `cookie_util::cookie_sorter`,
//!   so that the sorting is in this crate.

pub mod canonical_cookie;
pub mod cookie_base;
pub mod cookie_util;
pub mod ref_unique_cookie_key;
pub mod unique_cookie_key;

#[cfg(test)]
mod cookie_util_tests;
#[cfg(test)]
mod test_support;
