// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Enums and string conversions from net/cookies/cookie_constants.{h,cc}.

/// The priority of a cookie, from its `Priority` attribute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CookiePriority {
    Low,
    Medium,
    High,
}

impl CookiePriority {
    /// The priority used when the attribute is absent or unrecognized.
    pub const DEFAULT: CookiePriority = CookiePriority::Medium;
}

/// The SameSite mode of a cookie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CookieSameSite {
    Unspecified,
    NoRestriction,
    Lax,
    Strict,
}

/// The raw form of a SameSite attribute value, as recognized by
/// [`string_to_cookie_same_site`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CookieSameSiteString {
    /// No SameSite attribute is present.
    Unspecified,
    /// The SameSite attribute is present but has no value.
    EmptyString,
    /// The SameSite attribute has an unrecognized value.
    Unrecognized,
    Lax,
    Strict,
    None,
    /// Deprecated value, kept for metrics only. Treated as unspecified.
    Extended,
}

/// For cookie lines that parse to a cookie with an empty name, which form of
/// line produced it. Used for metrics in the C++ code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NamelessCookieLineParseType {
    /// A bare token such as `Foo`, parsed as a value with an empty name.
    BareToken,
    /// A bare token whose value equals a cookie attribute name, such as
    /// `secure`.
    BareTokenMatchingAttributeName,
    /// A line such as `=Foo`, where the first non-blank character is `=`.
    EqualsPrecedingToken,
    /// A line such as `=Foo=Bar`, parsed as an empty name with value
    /// `Foo=Bar`.
    NamelessWithAmbiguousValue,
}

/// Converts a `Priority` attribute value. Matching is ASCII case-insensitive.
/// Empty and unrecognized values give [`CookiePriority::DEFAULT`].
pub fn string_to_cookie_priority(priority: &[u8]) -> CookiePriority {
    if priority.eq_ignore_ascii_case(b"high") {
        CookiePriority::High
    } else if priority.eq_ignore_ascii_case(b"medium") {
        CookiePriority::Medium
    } else if priority.eq_ignore_ascii_case(b"low") {
        CookiePriority::Low
    } else {
        CookiePriority::DEFAULT
    }
}

/// Converts a `SameSite` attribute value. Matching is ASCII case-insensitive.
/// `extended` is accepted but treated as unspecified, as in the C++ code.
pub fn string_to_cookie_same_site(same_site: &[u8]) -> (CookieSameSite, CookieSameSiteString) {
    if same_site.eq_ignore_ascii_case(b"none") {
        (CookieSameSite::NoRestriction, CookieSameSiteString::None)
    } else if same_site.eq_ignore_ascii_case(b"lax") {
        (CookieSameSite::Lax, CookieSameSiteString::Lax)
    } else if same_site.eq_ignore_ascii_case(b"strict") {
        (CookieSameSite::Strict, CookieSameSiteString::Strict)
    } else if same_site.eq_ignore_ascii_case(b"extended") {
        (CookieSameSite::Unspecified, CookieSameSiteString::Extended)
    } else if same_site.is_empty() {
        (
            CookieSameSite::Unspecified,
            CookieSameSiteString::EmptyString,
        )
    } else {
        (
            CookieSameSite::Unspecified,
            CookieSameSiteString::Unrecognized,
        )
    }
}
