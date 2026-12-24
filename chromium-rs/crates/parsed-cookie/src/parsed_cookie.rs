// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of net/cookies/parsed_cookie.{h,cc}. See the crate documentation for
//! the differences.
//!
//! Positions inside a cookie line are byte indexes. The C++ iterator
//! arithmetic is written with explicit bounds, and every index is kept at or
//! below the `end` position of the line being parsed.

use crate::constants::{
    string_to_cookie_priority, string_to_cookie_same_site, CookiePriority, CookieSameSite,
    CookieSameSiteString, NamelessCookieLineParseType,
};
use crate::status::{ExclusionReason, ParseStatus, WarningReason};
use crate::util::{is_control_char, is_token};

/// Characters that end a cookie line early: LF, CR and NUL.
const TERMINATORS: &[u8] = b"\n\r\0";
/// Characters skipped around tokens and values.
const WHITESPACE: &[u8] = b" \t";
/// Characters that end a token name.
const TOKEN_SEPARATORS: &[u8] = b";=";
/// Separator between cookie pairs.
const VALUE_SEPARATOR: u8 = b';';

/// Returns the index of the first terminator byte, or `s.len()` if there is
/// none.
fn first_terminator(s: &[u8]) -> usize {
    s.iter()
        .position(|c| TERMINATORS.contains(c))
        .unwrap_or(s.len())
}

/// Advances `it` past bytes in `chars`, stopping at `end`. Returns true if
/// `it` reached `end`.
fn seek_past(s: &[u8], it: &mut usize, end: usize, chars: &[u8]) -> bool {
    while *it < end && s.get(*it).is_some_and(|c| chars.contains(c)) {
        *it += 1;
    }
    *it >= end
}

/// Advances `it` to the first byte in `chars`, stopping at `end`. Returns true
/// if `it` reached `end`.
fn seek_to(s: &[u8], it: &mut usize, end: usize, chars: &[u8]) -> bool {
    while *it < end && !s.get(*it).is_some_and(|c| chars.contains(c)) {
        *it += 1;
    }
    *it >= end
}

/// Moves `it` backwards past bytes in `chars`, never before `start`.
fn seek_back_past(s: &[u8], it: &mut usize, start: usize, chars: &[u8]) {
    while *it > start && s.get(*it).is_some_and(|c| chars.contains(c)) {
        *it -= 1;
    }
}

fn slice_to_vec(s: &[u8], start: usize, stop: usize) -> Vec<u8> {
    s.get(start..stop).unwrap_or_default().to_vec()
}

/// Parses a token name starting at `it`, stopping at `end`.
///
/// Returns the start and end of the trimmed token and leaves `it` at the
/// separator that ended it. Returns `None`, with `it` at `end`, if only
/// whitespace remains.
fn parse_token(s: &[u8], it: &mut usize, end: usize) -> Option<(usize, usize)> {
    if seek_past(s, it, end, WHITESPACE) {
        return None;
    }
    let token_start = *it;
    seek_to(s, it, end, TOKEN_SEPARATORS);
    let token_real_end = *it;
    if *it > token_start {
        // Trim trailing whitespace from the token.
        *it -= 1;
        seek_back_past(s, it, token_start, WHITESPACE);
        *it += 1;
    }
    let token_end = *it;
    *it = token_real_end;
    Some((token_start, token_end))
}

/// Parses a value starting at `it`, stopping at `end` or at `;`.
///
/// Returns the start and end of the trimmed value. `it` is left at the `;`
/// or at `end`.
fn parse_value(s: &[u8], it: &mut usize, end: usize) -> (usize, usize) {
    seek_past(s, it, end, WHITESPACE);
    let value_start = *it;
    seek_to(s, it, end, &[VALUE_SEPARATOR]);
    let mut value_end = *it;
    if value_end > value_start {
        value_end -= 1;
        seek_back_past(s, &mut value_end, value_start, WHITESPACE);
        value_end += 1;
    }
    (value_start, value_end)
}

/// Returns the valid value at the start of `value`: the trimmed text up to
/// the first `;` or terminator.
fn valid_value_piece(value: &[u8]) -> &[u8] {
    let end = first_terminator(value);
    let mut it = 0;
    let (start, stop) = parse_value(value, &mut it, end);
    value.get(start..stop).unwrap_or_default()
}

/// Returns true if `name` is one of the attribute names that ParsedCookie
/// recognizes. Input must already be lowercase.
fn is_attribute_name(name: &[u8]) -> bool {
    matches!(
        name,
        b"path"
            | b"domain"
            | b"expires"
            | b"max-age"
            | b"secure"
            | b"httponly"
            | b"samesite"
            | b"priority"
            | b"partitioned"
    )
}

/// Returns the nameless-line category for the first pair, or `None` if the
/// pair has a name.
fn nameless_parse_type_for_initial_pair(
    name: &[u8],
    value: &[u8],
    had_token_value_separator: bool,
) -> Option<NamelessCookieLineParseType> {
    if !name.is_empty() {
        return None;
    }
    if had_token_value_separator {
        return Some(if value.contains(&b'=') {
            NamelessCookieLineParseType::NamelessWithAmbiguousValue
        } else {
            NamelessCookieLineParseType::EqualsPrecedingToken
        });
    }
    let lower = value.to_ascii_lowercase();
    if is_attribute_name(&lower) {
        Some(NamelessCookieLineParseType::BareTokenMatchingAttributeName)
    } else {
        Some(NamelessCookieLineParseType::BareToken)
    }
}

/// The attributes that ParsedCookie tracks by index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Attribute {
    Path,
    Domain,
    Expires,
    MaxAge,
    Secure,
    HttpOnly,
    SameSite,
    Priority,
    Partitioned,
}

impl Attribute {
    /// The lowercase attribute name, as it appears in a cookie line.
    fn token(self) -> &'static [u8] {
        match self {
            Attribute::Path => &b"path"[..],
            Attribute::Domain => &b"domain"[..],
            Attribute::Expires => &b"expires"[..],
            Attribute::MaxAge => &b"max-age"[..],
            Attribute::Secure => &b"secure"[..],
            Attribute::HttpOnly => &b"httponly"[..],
            Attribute::SameSite => &b"samesite"[..],
            Attribute::Priority => &b"priority"[..],
            Attribute::Partitioned => &b"partitioned"[..],
        }
    }
}

/// A parsed `Set-Cookie` line, or a cookie built from setters.
///
/// Index 0 of the internal pair list is the cookie's name and value. Later
/// entries are attributes, with names lowercased. Each tracked attribute
/// stores the index of its last occurrence in the line. Index 0 means the
/// attribute is absent, because index 0 is never an attribute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedCookie {
    pairs: Vec<(Vec<u8>, Vec<u8>)>,
    path_index: usize,
    domain_index: usize,
    expires_index: usize,
    max_age_index: usize,
    secure_index: usize,
    http_only_index: usize,
    same_site_index: usize,
    priority_index: usize,
    partitioned_index: usize,
    nameless_parse_type: Option<NamelessCookieLineParseType>,
    status: ParseStatus,
}

impl ParsedCookie {
    /// The maximum length of a cookie's name and value combined, in bytes.
    pub const MAX_COOKIE_NAME_PLUS_VALUE_SIZE: usize = 4096;

    /// The maximum length of an attribute value, in bytes, after surrounding
    /// whitespace is trimmed.
    pub const MAX_COOKIE_ATTRIBUTE_VALUE_SIZE: usize = 1024;

    /// Parses a cookie line such as `BLAH=1; path=/; domain=.example.com`.
    ///
    /// The line follows the RFC 6265bis parsing rules. If the result is
    /// invalid, [`ParsedCookie::status`] gives the reason, and only
    /// [`ParsedCookie::set_name`] and [`ParsedCookie::set_value`] should be
    /// used on it.
    pub fn new(cookie_line: &[u8]) -> ParsedCookie {
        let mut cookie = ParsedCookie {
            pairs: Vec::new(),
            path_index: 0,
            domain_index: 0,
            expires_index: 0,
            max_age_index: 0,
            secure_index: 0,
            http_only_index: 0,
            same_site_index: 0,
            priority_index: 0,
            partitioned_index: 0,
            nameless_parse_type: None,
            status: ParseStatus::default(),
        };
        cookie.parse_token_value_pairs(cookie_line);
        if cookie.is_valid() {
            cookie.setup_attributes();
        }
        cookie
    }

    /// Returns true if the cookie line was accepted.
    pub fn is_valid(&self) -> bool {
        !self.pairs.is_empty()
    }

    /// Returns why the line was rejected, or any warnings for an accepted
    /// line.
    pub fn status(&self) -> &ParseStatus {
        &self.status
    }

    /// Returns the cookie name. Empty if the cookie is invalid.
    pub fn name(&self) -> &[u8] {
        match self.pairs.first() {
            Some((name, _)) => name.as_slice(),
            None => &[],
        }
    }

    /// Returns the same bytes as [`ParsedCookie::name`].
    pub fn token(&self) -> &[u8] {
        self.name()
    }

    /// Returns the cookie value. Empty if the cookie is invalid.
    pub fn value(&self) -> &[u8] {
        match self.pairs.first() {
            Some((_, value)) => value.as_slice(),
            None => &[],
        }
    }

    /// Returns the `Path` attribute as it appears in the line. The value can be
    /// empty, for example from `path=`.
    pub fn path(&self) -> Option<&[u8]> {
        self.attribute_value(self.path_index)
    }

    /// Returns the `Domain` attribute. The attribute can be present with an
    /// empty value, for example from `domain=`, so `Some(&[])` is valid.
    pub fn domain(&self) -> Option<&[u8]> {
        self.attribute_value(self.domain_index)
    }

    /// Returns the `Expires` attribute, exactly as written.
    pub fn expires(&self) -> Option<&[u8]> {
        self.attribute_value(self.expires_index)
    }

    /// Returns the `Max-Age` attribute, exactly as written.
    pub fn max_age(&self) -> Option<&[u8]> {
        self.attribute_value(self.max_age_index)
    }

    /// Returns true if the `Secure` attribute is present.
    pub fn is_secure(&self) -> bool {
        self.secure_index != 0
    }

    /// Returns true if the `HttpOnly` attribute is present.
    pub fn is_http_only(&self) -> bool {
        self.http_only_index != 0
    }

    /// Returns true if the `Partitioned` attribute is present.
    pub fn is_partitioned(&self) -> bool {
        self.partitioned_index != 0
    }

    /// Returns the SameSite mode, and the raw form of the attribute value.
    pub fn same_site(&self) -> (CookieSameSite, CookieSameSiteString) {
        match self.attribute_value(self.same_site_index) {
            Some(value) => string_to_cookie_same_site(value),
            None => (
                CookieSameSite::Unspecified,
                CookieSameSiteString::Unspecified,
            ),
        }
    }

    /// Returns the priority. Missing or unrecognized values give
    /// [`CookiePriority::DEFAULT`].
    pub fn priority(&self) -> CookiePriority {
        match self.attribute_value(self.priority_index) {
            Some(value) => string_to_cookie_priority(value),
            None => CookiePriority::DEFAULT,
        }
    }

    /// Returns which nameless form the line used, if the cookie has an empty
    /// name. Returns `None` for cookies that have a name, and for cookies
    /// built with the setters.
    pub fn nameless_cookie_line_parse_type(&self) -> Option<NamelessCookieLineParseType> {
        self.nameless_parse_type
    }

    /// Returns the number of attributes, not counting the name and value.
    /// For example, `BLAH=hah; path=/; domain=.example.com` has 2.
    pub fn number_of_attributes(&self) -> usize {
        self.pairs.len().saturating_sub(1)
    }

    /// Sets the cookie name. Returns false, and leaves the cookie unchanged,
    /// if the name is invalid, or if the name and value together are invalid.
    /// Leading and trailing whitespace is removed from the name.
    pub fn set_name(&mut self, name: &[u8]) -> bool {
        // Check the raw name first, so that terminators and '=' cause a
        // rejection instead of being truncated by ParseTokenString().
        if !Self::is_valid_cookie_name(name) {
            return false;
        }
        let parsed_name = Self::parse_token_string(name);
        let value = self.value();
        if Self::is_valid_cookie_name_value_pair(parsed_name, value).is_err() {
            return false;
        }
        if self.pairs.is_empty() {
            self.pairs.push((Vec::new(), Vec::new()));
        }
        if let Some(first) = self.pairs.first_mut() {
            first.0 = parsed_name.to_vec();
        }
        true
    }

    /// Sets the cookie value. Returns false, and leaves the cookie unchanged,
    /// if the value contains invalid characters, or if the name and value
    /// together are invalid. Leading and trailing whitespace is removed.
    pub fn set_value(&mut self, value: &[u8]) -> bool {
        if !Self::is_valid_cookie_value(value) {
            return false;
        }
        let parsed_value = Self::parse_value_string(value);
        let name = self.name();
        if Self::is_valid_cookie_name_value_pair(name, parsed_value).is_err() {
            return false;
        }
        if self.pairs.is_empty() {
            self.pairs.push((Vec::new(), Vec::new()));
        }
        if let Some(first) = self.pairs.first_mut() {
            first.1 = parsed_value.to_vec();
        }
        true
    }

    /// Sets the `Path` attribute. An empty value removes it.
    pub fn set_path(&mut self, path: &[u8]) -> bool {
        self.set_string(Attribute::Path, path)
    }

    /// Sets the `Domain` attribute. An empty value removes it.
    pub fn set_domain(&mut self, domain: &[u8]) -> bool {
        self.set_string(Attribute::Domain, domain)
    }

    /// Sets the `Expires` attribute. An empty value removes it.
    pub fn set_expires(&mut self, expires: &[u8]) -> bool {
        self.set_string(Attribute::Expires, expires)
    }

    /// Sets the `Max-Age` attribute. An empty value removes it.
    pub fn set_max_age(&mut self, max_age: &[u8]) -> bool {
        self.set_string(Attribute::MaxAge, max_age)
    }

    /// Adds or removes the `Secure` attribute.
    pub fn set_is_secure(&mut self, is_secure: bool) -> bool {
        self.set_bool(Attribute::Secure, is_secure)
    }

    /// Adds or removes the `HttpOnly` attribute.
    pub fn set_is_http_only(&mut self, is_http_only: bool) -> bool {
        self.set_bool(Attribute::HttpOnly, is_http_only)
    }

    /// Sets the `SameSite` attribute. An empty value removes it.
    pub fn set_same_site(&mut self, same_site: &[u8]) -> bool {
        self.set_string(Attribute::SameSite, same_site)
    }

    /// Sets the `Priority` attribute. An empty value removes it.
    pub fn set_priority(&mut self, priority: &[u8]) -> bool {
        self.set_string(Attribute::Priority, priority)
    }

    /// Adds or removes the `Partitioned` attribute.
    pub fn set_is_partitioned(&mut self, is_partitioned: bool) -> bool {
        self.set_bool(Attribute::Partitioned, is_partitioned)
    }

    /// Returns the cookie as a `Cookie`-style line, with pairs joined by
    /// `"; "`.
    ///
    /// The first pair always has an `=`. Flag attributes (`secure`,
    /// `httponly`, `partitioned`) print without a value after the first pair.
    pub fn to_cookie_line(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for (i, (name, value)) in self.pairs.iter().enumerate() {
            if !out.is_empty() {
                out.extend_from_slice(b"; ");
            }
            out.extend_from_slice(name);
            let is_flag = matches!(name.as_slice(), b"secure" | b"httponly" | b"partitioned");
            if i == 0 || !is_flag {
                out.push(b'=');
                out.extend_from_slice(value);
            }
        }
        out
    }

    /// Returns the index of the first `\n`, `\r` or NUL byte in `s`, or
    /// `s.len()` if there is none.
    pub fn find_first_terminator(s: &[u8]) -> usize {
        first_terminator(s)
    }

    /// Returns the token at the start of `token`: the trimmed text up to the
    /// first `=`, `;` or terminator. Returns an empty slice if there is none.
    pub fn parse_token_string(token: &[u8]) -> &[u8] {
        let end = first_terminator(token);
        let mut it = 0;
        match parse_token(token, &mut it, end) {
            Some((start, stop)) => token.get(start..stop).unwrap_or_default(),
            None => &[],
        }
    }

    /// Returns the value at the start of `value`: the trimmed text up to the
    /// first `;` or terminator. `=` is allowed in values.
    pub fn parse_value_string(value: &[u8]) -> &[u8] {
        valid_value_piece(value)
    }

    /// Returns true if [`ParsedCookie::parse_value_string`] would return the
    /// whole of `value` unchanged.
    pub fn value_matches_parsed_value(value: &[u8]) -> bool {
        valid_value_piece(value).len() == value.len()
    }

    /// Returns true if `name` can be a cookie or attribute name. Names must
    /// not contain control characters, `;` or `=`.
    pub fn is_valid_cookie_name(name: &[u8]) -> bool {
        !name
            .iter()
            .any(|&c| is_control_char(c) || c == VALUE_SEPARATOR || c == b'=')
    }

    /// Returns true if `value` can be a cookie value. Values must not contain
    /// control characters or `;`.
    pub fn is_valid_cookie_value(value: &[u8]) -> bool {
        !value
            .iter()
            .any(|&c| is_control_char(c) || c == VALUE_SEPARATOR)
    }

    /// Returns true if an attribute value has only allowed characters. The
    /// rule is the same as for cookie values.
    pub fn cookie_attribute_value_has_valid_char_set(value: &[u8]) -> bool {
        Self::is_valid_cookie_value(value)
    }

    /// Returns true if an attribute value is within
    /// [`ParsedCookie::MAX_COOKIE_ATTRIBUTE_VALUE_SIZE`].
    pub fn cookie_attribute_value_has_valid_size(value: &[u8]) -> bool {
        value.len() <= Self::MAX_COOKIE_ATTRIBUTE_VALUE_SIZE
    }

    /// Checks a name and value together.
    ///
    /// Returns the exclusion reason if both are empty, if their combined
    /// length is over [`ParsedCookie::MAX_COOKIE_NAME_PLUS_VALUE_SIZE`], or if
    /// either contains a character that is not allowed.
    pub fn is_valid_cookie_name_value_pair(
        name: &[u8],
        value: &[u8],
    ) -> Result<(), ExclusionReason> {
        if name.is_empty() && value.is_empty() {
            return Err(ExclusionReason::NoCookieContent);
        }
        let within_limit = name
            .len()
            .checked_add(value.len())
            .is_some_and(|total| total <= Self::MAX_COOKIE_NAME_PLUS_VALUE_SIZE);
        if !within_limit {
            return Err(ExclusionReason::NameValuePairExceedsMaxSize);
        }
        if !Self::is_valid_cookie_name(name) || !Self::is_valid_cookie_value(value) {
            return Err(ExclusionReason::DisallowedCharacter);
        }
        Ok(())
    }

    /// Calls `functor` with each attribute name and value, in order. Stops
    /// early if `functor` returns false. Returns true if every attribute was
    /// visited, and false if iteration was stopped.
    ///
    /// The name and value are not passed. For an invalid cookie no attributes
    /// are visited, and the result is true.
    pub fn for_each_attribute<F>(&self, mut functor: F) -> bool
    where
        F: FnMut(&[u8], &[u8]) -> bool,
    {
        for (attribute, value) in self.pairs.iter().skip(1) {
            if !functor(attribute.as_slice(), value.as_slice()) {
                return false;
            }
        }
        true
    }

    fn attribute_value(&self, index: usize) -> Option<&[u8]> {
        if index == 0 {
            return None;
        }
        self.pairs.get(index).map(|(_, value)| value.as_slice())
    }

    /// Parses every pair in `cookie_line` into `self.pairs`. Records the
    /// exclusion or warning reasons in `self.status`.
    fn parse_token_value_pairs(&mut self, cookie_line: &[u8]) {
        self.pairs.clear();
        let start = 0;
        let end = first_terminator(cookie_line);

        // A line that contains a terminator byte is rejected. Parsing never
        // reaches past the first terminator, so this is the only check needed.
        if end < cookie_line.len() {
            self.status
                .set_exclusion(ExclusionReason::DisallowedCharacter);
            return;
        }

        let mut it = start;
        if it == end {
            self.status.set_exclusion(ExclusionReason::NoCookieContent);
            return;
        }

        let mut pair_num: usize = 0;
        while it != end {
            let (token_start, token_end) = match parse_token(cookie_line, &mut it, end) {
                Some(range) => range,
                None => {
                    // Only the first pair may be empty. Anything else ends the
                    // parse here.
                    if pair_num != 0 {
                        break;
                    }
                    (start, start)
                }
            };

            let mut had_token_value_separator = false;
            let mut name: Vec<u8>;
            if it == end || cookie_line.get(it) != Some(&b'=') {
                // A token with no '=': a bare value for the first pair, or an
                // attribute with an empty value for later pairs.
                if pair_num == 0 {
                    name = Vec::new();
                    // Rewind so the bare text is parsed as the value.
                    it = token_start;
                } else {
                    name = slice_to_vec(cookie_line, token_start, token_end);
                }
            } else {
                name = slice_to_vec(cookie_line, token_start, token_end);
                it += 1; // Skip the '='.
                had_token_value_separator = true;
            }

            let (value_start, value_end) = parse_value(cookie_line, &mut it, end);
            let value = slice_to_vec(cookie_line, value_start, value_end);

            let mut ignore_pair = false;
            if pair_num == 0 {
                if let Err(reason) = Self::is_valid_cookie_name_value_pair(&name, &value) {
                    self.status.set_exclusion(reason);
                    self.pairs.clear();
                    break;
                }
            } else {
                // Attribute names are case-insensitive.
                name.make_ascii_lowercase();

                // Attribute names follow the cookie name rules. The name is
                // not checked against the list of known attributes.
                if !Self::is_valid_cookie_name(&name) {
                    self.status
                        .set_exclusion(ExclusionReason::DisallowedCharacter);
                    self.pairs.clear();
                    break;
                }

                // Bad characters in an attribute value invalidate the whole
                // cookie.
                if !Self::cookie_attribute_value_has_valid_char_set(&value) {
                    self.status
                        .set_exclusion(ExclusionReason::DisallowedCharacter);
                    self.pairs.clear();
                    break;
                }

                // An oversized attribute is dropped, but the cookie is kept.
                if !Self::cookie_attribute_value_has_valid_size(&value) {
                    ignore_pair = true;
                    self.status
                        .add_warning(WarningReason::AttributeValueExceedsMaxSize);
                }
            }

            if !ignore_pair {
                if pair_num == 0 {
                    self.nameless_parse_type = nameless_parse_type_for_initial_pair(
                        &name,
                        &value,
                        had_token_value_separator,
                    );
                }
                self.pairs.push((name, value));
            }

            // Skip the ';' that ends this pair, if there is one.
            if it != end {
                it += 1;
            }
            pair_num += 1;
        }
    }

    /// Records the index of each recognized attribute. When an attribute
    /// appears more than once, the last occurrence wins.
    fn setup_attributes(&mut self) {
        for (i, (name, _)) in self.pairs.iter().enumerate().skip(1) {
            match name.as_slice() {
                b"path" => self.path_index = i,
                b"domain" => self.domain_index = i,
                b"expires" => self.expires_index = i,
                b"max-age" => self.max_age_index = i,
                b"secure" => self.secure_index = i,
                b"httponly" => self.http_only_index = i,
                b"samesite" => self.same_site_index = i,
                b"priority" => self.priority_index = i,
                b"partitioned" => self.partitioned_index = i,
                _ => {}
            }
        }
    }

    fn attribute_index(&self, attribute: Attribute) -> usize {
        match attribute {
            Attribute::Path => self.path_index,
            Attribute::Domain => self.domain_index,
            Attribute::Expires => self.expires_index,
            Attribute::MaxAge => self.max_age_index,
            Attribute::Secure => self.secure_index,
            Attribute::HttpOnly => self.http_only_index,
            Attribute::SameSite => self.same_site_index,
            Attribute::Priority => self.priority_index,
            Attribute::Partitioned => self.partitioned_index,
        }
    }

    fn attribute_index_mut(&mut self, attribute: Attribute) -> &mut usize {
        match attribute {
            Attribute::Path => &mut self.path_index,
            Attribute::Domain => &mut self.domain_index,
            Attribute::Expires => &mut self.expires_index,
            Attribute::MaxAge => &mut self.max_age_index,
            Attribute::Secure => &mut self.secure_index,
            Attribute::HttpOnly => &mut self.http_only_index,
            Attribute::SameSite => &mut self.same_site_index,
            Attribute::Priority => &mut self.priority_index,
            Attribute::Partitioned => &mut self.partitioned_index,
        }
    }

    /// Sets a string attribute. The value is checked the same way as the
    /// parser checks it, so the result round-trips through
    /// [`ParsedCookie::to_cookie_line`]. An empty value removes the attribute.
    fn set_string(&mut self, attribute: Attribute, untrusted_value: &[u8]) -> bool {
        if !Self::cookie_attribute_value_has_valid_char_set(untrusted_value) {
            return false;
        }
        let parsed_value = Self::parse_value_string(untrusted_value);
        if !Self::cookie_attribute_value_has_valid_size(parsed_value) {
            return false;
        }
        if parsed_value.is_empty() {
            self.clear_attribute_pair(attribute);
            true
        } else {
            self.set_attribute_pair(attribute, parsed_value)
        }
    }

    /// Adds or removes a flag attribute.
    fn set_bool(&mut self, attribute: Attribute, value: bool) -> bool {
        if value {
            self.set_attribute_pair(attribute, &[])
        } else {
            self.clear_attribute_pair(attribute);
            true
        }
    }

    /// Sets the value of an attribute, adding it if it is absent. Fails if the
    /// cookie is invalid.
    fn set_attribute_pair(&mut self, attribute: Attribute, value: &[u8]) -> bool {
        if !is_token(attribute.token()) {
            return false;
        }
        if !self.is_valid() {
            return false;
        }
        let index = self.attribute_index(attribute);
        if index != 0 {
            if let Some(pair) = self.pairs.get_mut(index) {
                pair.1 = value.to_vec();
            }
        } else {
            self.pairs
                .push((attribute.token().to_vec(), value.to_vec()));
            let new_index = self.pairs.len().saturating_sub(1);
            *self.attribute_index_mut(attribute) = new_index;
        }
        true
    }

    /// Removes an attribute and shifts the indexes of the attributes after it.
    /// Does nothing if the attribute is absent.
    fn clear_attribute_pair(&mut self, attribute: Attribute) {
        let index = self.attribute_index(attribute);
        // The name and value at index 0 cannot be removed.
        if index == 0 {
            return;
        }
        let indexes = [
            &mut self.path_index,
            &mut self.domain_index,
            &mut self.expires_index,
            &mut self.max_age_index,
            &mut self.secure_index,
            &mut self.http_only_index,
            &mut self.same_site_index,
            &mut self.priority_index,
            &mut self.partitioned_index,
        ];
        for attribute_index in indexes {
            if *attribute_index == index {
                *attribute_index = 0;
            } else if *attribute_index > index {
                // Entries after the removed pair move down by one.
                *attribute_index -= 1;
            }
        }
        if index < self.pairs.len() {
            self.pairs.remove(index);
        }
    }
}
