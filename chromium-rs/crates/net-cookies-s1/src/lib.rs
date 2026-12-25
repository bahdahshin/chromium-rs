// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium's `net/cookies` files: `canonical_cookie`, `cookie_base`,
//! `cookie_util`, `unique_cookie_key` and `ref_unique_cookie_key`.
//!
//! ## Not ported
//!
//! - `CanonicalCookie::BuildCookieAttributesLine()` (`canonical_cookie.cc`).
//!   It formats the `Expires` attribute with `HttpUtil::TimeFormatHTTP()`,
//!   which the `http-util` crate does not provide.
//! - The `operator<<` and `PrintTo` functions are Rust's `Debug` output.
//!
//! ## Tests not ported
//!
//! Only the tests of `cookie_util_unittest.cc` that need no cookie store and no
//! SameSite context are ported, in `cookie_util.rs`: `TestDomainIsHostOnly`,
//! `TestIsDomainMatch`, `TestIsOnPath`, `TestIsOnPathCaseSensitive`,
//! `ParseCookieMaxAge` and `TestRequestCookieParsing`. Not ported: the rest of `cookie_util_unittest.cc`
//! (the `GetCookieDomainWithString`, date parsing, prefix,
//! partitioning and `ComputeSameSiteContext` tests) and all of
//! `canonical_cookie_unittest.cc`.
//!
//! ## Differences from the C++
//!
//! - Names and values are `String`. Bytes that are not UTF-8 are replaced when a
//!   cookie line is parsed. The C++ keeps them. **This is a mistake to repair.**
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
