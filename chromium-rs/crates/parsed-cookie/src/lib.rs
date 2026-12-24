// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Parsing of `Set-Cookie` lines and cookie expiration dates.
//!
//! Ported from:
//!
//! - `net/cookies/parsed_cookie.h` and `net/cookies/parsed_cookie.cc`, as
//!   [`ParsedCookie`].
//! - `ParseCookieExpirationTime()` and its helpers in
//!   `net/cookies/cookie_util.cc`, as [`parse_cookie_expiration_time`].
//! - The enums and string conversions from `net/cookies/cookie_constants.h`
//!   and `net/cookies/cookie_constants.cc` that `ParsedCookie` uses.
//! - The `ExclusionReason` and `WarningReason` values that `ParsedCookie` can
//!   set, from `net/cookies/cookie_inclusion_status.h`.
//! - `HttpUtil::IsControlChar()` and `HttpUtil::IsToken()` from
//!   `net/http/http_util.{h,cc}`.
//!
//! The cookie-line and date tests from `net/cookies/parsed_cookie_unittest.cc`
//! and `TestCookieDateParsing`, `ParseCookieExpirationTimeBeyond2038` and
//! `ParseCookieExpirationTimeBefore1970` from `net/cookies/cookie_util_unittest.cc`
//! are ported to `tests/`.
//!
//! # Differences from the C++
//!
//! - All input and stored text is `&[u8]` or `Vec<u8>`, not `std::string`.
//!   Cookie bytes 0x80-0xFF are kept as they are, so no UTF-8 is required.
//! - The `CookieInclusionStatus` out-parameter is replaced by
//!   [`ParseStatus`], which [`ParsedCookie::status`] returns. It holds at most
//!   one exclusion reason, and this parser never records more than one.
//!   Only the exclusion and warning reasons listed above exist here, so the
//!   other C++ reasons are absent.
//! - [`ParsedCookie::is_valid_cookie_name_value_pair`] returns
//!   `Result<(), ExclusionReason>` instead of taking an optional status.
//! - On an invalid cookie, `name()`, `value()` and `token()` return an empty
//!   slice, `path()` and the other attribute getters return `None`, and
//!   `number_of_attributes()` returns 0. The C++ reads `pairs_[0]` or calls
//!   `subspan` out of range, which is undefined or a CHECK failure.
//!   `for_each_attribute()` visits no attributes and returns true on an
//!   invalid cookie.
//! - The C++ iterator-based helpers `ParseToken()` and `ParseValue()` are
//!   private here, because they are only used internally. The public
//!   `FindFirstTerminator()` returns a byte index, not an iterator.
//! - `ParsedCookie` implements `Clone`. The C++ copy constructor is deleted.
//! - `NamelessCookieLineParseTypeForMetrics()` is `nameless_cookie_line_parse_type()`.
//!   The enum is ported, but no metrics are recorded.
//! - The `CookiePriority` and `CookieSameSite` enums are Rust enums, and
//!   [`CookiePriority::DEFAULT`] replaces `COOKIE_PRIORITY_DEFAULT`. The
//!   C++ `CookieSameSite` numeric values are not kept.
//! - `CookiePriorityToString()` and `CookieSameSiteToString()` are not ported.
//! - Expiration dates: [`parse_cookie_expiration_time`] returns
//!   `Option<i64>` whole Unix seconds, not `base::Time`. `None` corresponds to
//!   the C++ null time. The C++ sub-second precision is not present, because
//!   the expiration fields have whole-second precision. The 1601-01-01
//!   00:00:00 date is `Some(-11644473600)`. The C++ code returns `Time(1)` for
//!   it, one microsecond later, which is the same whole second.
//!   `Time::Max()` is never produced, because the years are at most 99999.
//! - Expiration dates use the limits of 64-bit POSIX, where
//!   `FromUTCExploded()` accepts any year. The Windows, 32-bit POSIX and
//!   Apple year limits are not modeled. The year is at most 99999, because
//!   the token is at most five characters.
//! - The C++ time-zone handling is absent, and the zone in the string is
//!   ignored, as in the C++.
//! - `ParseCookieMaxAge()` is not in this crate.

mod constants;
mod expiration;
mod parsed_cookie;
mod status;
mod util;

pub use constants::{
    string_to_cookie_priority, string_to_cookie_same_site, CookiePriority, CookieSameSite,
    CookieSameSiteString, NamelessCookieLineParseType,
};
pub use expiration::parse_cookie_expiration_time;
pub use parsed_cookie::ParsedCookie;
pub use status::{ExclusionReason, ParseStatus, WarningReason};
