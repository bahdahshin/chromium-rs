// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Parser for the `Strict-Transport-Security` header. Ported from
//! `net/http/http_security_headers.{h,cc}`.

use std::time::Duration;

use crate::http_util::is_token;
use crate::iterators::{NameValuePairsIterator, Quotes, Values};
use crate::parse_number::{parse_uint32_non_negative, ParseIntError};

/// The largest `max-age` that is kept, in seconds. Larger values are clipped.
pub const MAX_HSTS_AGE_SECS: u32 = 86_400 * 365; // 1 year

/// The result of a successful [`parse_hsts_header`] call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HstsHeader {
    /// The `max-age` directive, clipped to [`MAX_HSTS_AGE_SECS`].
    pub max_age: Duration,
    /// True if the `includeSubDomains` directive was present.
    pub include_subdomains: bool,
}

/// Parses a `max-age` value. Numbers too large for `u32` are clipped to
/// `limit`. Returns `None` if the value is not a plain decimal number.
fn max_age_to_limited_int(s: &[u8], limit: u32) -> Option<u32> {
    match parse_uint32_non_negative(s) {
        Ok(value) => Some(value.min(limit)),
        Err(ParseIntError::Overflow) => Some(limit),
        Err(ParseIntError::Malformed) => None,
    }
}

/// Parses a `Strict-Transport-Security` header value, the part after the colon.
///
/// The grammar is `[ directive ] *( ";" [ directive ] )`. Directive names are
/// case-insensitive, and their order does not matter. Each of `max-age` and
/// `includeSubDomains` may appear once. `max-age` is required. `includeSubDomains`
/// takes no value. Unknown directives are ignored when their name and any
/// unquoted value are tokens.
///
/// Returns `None` if the header is invalid. The C++ version returns false and
/// leaves its output parameters unchanged.
pub fn parse_hsts_header(value: &[u8]) -> Option<HstsHeader> {
    let mut max_age_value: u32 = 0;
    let mut max_age_seen = false;
    let mut include_subdomains_value = false;

    let mut iter =
        NameValuePairsIterator::with_options(value, b';', Values::NotRequired, Quotes::Strict);
    while iter.get_next() {
        let name = iter.name();
        if name.eq_ignore_ascii_case(b"max-age") {
            // max-age may appear only once.
            if max_age_seen {
                return None;
            }
            max_age_seen = true;
            max_age_value = max_age_to_limited_int(iter.value(), MAX_HSTS_AGE_SECS)?;
        } else if name.eq_ignore_ascii_case(b"includeSubDomains") {
            if include_subdomains_value {
                return None;
            }
            // includeSubDomains takes no value.
            if !iter.value().is_empty() || iter.value_is_quoted() {
                return None;
            }
            include_subdomains_value = true;
        } else {
            // Unknown directives must still be well formed.
            if name.is_empty() || !is_token(name) {
                return None;
            }
            let raw = iter.raw_value();
            if !raw.is_empty() && !iter.value_is_quoted() && !is_token(raw) {
                return None;
            }
        }
    }

    if !iter.valid() {
        return None;
    }
    if !max_age_seen {
        return None;
    }

    Some(HstsHeader {
        max_age: Duration::from_secs(u64::from(max_age_value)),
        include_subdomains: include_subdomains_value,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(value: &str) -> Option<HstsHeader> {
        parse_hsts_header(value.as_bytes())
    }

    fn secs(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    #[test]
    fn leading_trailing_semicolons() {
        let cases = [
            "max-age=123",
            ";max-age=123",
            ";;max-age=123",
            ";;;;max-age=123",
            "; ;max-age=123",
            "; ; max-age=123",
            ";max-age=123;",
            ";;max-age=123;;",
            ";;;;max-age=123;;;;",
            "; ;max-age=123; ;",
            "; ; max-age=123; ; ",
            "max-age=123;",
            "max-age=123;;",
            "max-age=123;;;;",
            "max-age=123; ;",
            "max-age=123; ; ",
        ];
        for value in cases {
            assert_eq!(
                Some(HstsHeader {
                    max_age: secs(123),
                    include_subdomains: false
                }),
                parse(value),
                "{value}"
            );
        }
    }

    #[test]
    fn invalid_directive_names() {
        let cases = [
            "'max-age'=1",
            "\"max-age\"=1",
            "max-age=1; max-age=2",
            "max-age=1; MaX-AgE=2",
            "max-age=1; includeSubDomains; iNcLUdEsUbDoMaInS",
            "max-age=1; \"",
            "max-age=1; \"includeSubdomains",
            "max-age=1; in\"cludeSubdomains",
            "max-age=1; includeSubdomains\"",
            "max-age=1; \"includeSubdomains\"",
            "max-age=1; includeSubdomains; non\"token",
            "max-age=1; includeSubdomains; non@token",
            "max-age=1; includeSubdomains; non,token",
            "max-age=1; =2",
            "max-age=1; =2; unknownDirective",
        ];
        for value in cases {
            assert_eq!(None, parse(value), "{value}");
        }
    }

    #[test]
    fn invalid_directive_values() {
        let cases = [
            "max-age=",
            "max-age=@",
            "max-age=1a;",
            "max-age=1a2;",
            "max-age=1##;",
            "max-age=12\";",
            "max-age=-1;",
            "max-age=+1;",
            "max-age='1';",
            "max-age=1abc;",
            "max-age=1 abc;",
            "max-age=1.5;",
            "max-age=1; includeSubDomains=true",
            "max-age=1; includeSubDomains=false",
            "max-age=1; includeSubDomains=\"\"",
            "max-age=1; includeSubDomains=''",
            "max-age=1; includeSubDomains=\"true\"",
            "max-age=1; includeSubDomains=\"false\"",
            "max-age=1; unknownDirective=non\"token",
            "max-age=1; unknownDirective=non@token",
            "max-age=1; unknownDirective=non,token",
            "max-age=1; unknownDirective=",
        ];
        for value in cases {
            assert_eq!(None, parse(value), "{value}");
        }
    }

    #[test]
    fn bogus_headers() {
        let cases = [
            "",
            "    ",
            "abc",
            "  abc",
            "  abc   ",
            "max-age",
            "  max-age",
            "  max-age  ",
            "max-age=",
            "   max-age=",
            "   max-age  =",
            "   max-age=   ",
            "   max-age  =     ",
            "   max-age  =     xy",
            "   max-age  =     3488a923",
            "max-age=3488a923  ",
            "max-ag=3488923",
            "max-aged=3488923",
            "max-age==3488923",
            "amax-age=3488923",
            "max-age=-3488923",
            "max-age=+3488923",
            "max-age=13####",
            "max-age=9223372036854775807#####",
            "max-age=18446744073709551615####",
            "max-age=999999999999999999999999$.&#!",
            "max-age=3488923     e",
            "max-age=3488923     includesubdomain",
            "max-age=3488923includesubdomains",
            "max-age=3488923=includesubdomains",
            "max-age=3488923 includesubdomainx",
            "max-age=3488923 includesubdomain=",
            "max-age=3488923 includesubdomain=true",
            "max-age=3488923 includesubdomainsx",
            "max-age=3488923 includesubdomains x",
            "max-age=34889.23 includesubdomains",
            "max-age=34889 includesubdomains",
            ";;;; ;;;",
            ";;;; includeSubDomains;;;",
            "   includeSubDomains;  ",
            ";",
            "max-age; ;",
        ];
        for value in cases {
            assert_eq!(None, parse(value), "{value}");
        }
    }

    #[test]
    fn valid_sts_headers() {
        let ok = |max_age: u64, include: bool| {
            Some(HstsHeader {
                max_age: secs(max_age),
                include_subdomains: include,
            })
        };
        assert_eq!(ok(243, false), parse("max-age=243"));
        assert_eq!(ok(3488923, false), parse("max-age=3488923;"));
        assert_eq!(ok(567, false), parse("  Max-agE    = 567"));
        assert_eq!(ok(890, false), parse("  mAx-aGe    = 890      "));
        assert_eq!(ok(123, true), parse("max-age=123;incLudesUbdOmains"));
        assert_eq!(ok(123, true), parse("incLudesUbdOmains; max-age=123"));
        assert_eq!(ok(123, true), parse("   incLudesUbdOmains; max-age=123"));
        assert_eq!(
            ok(123, true),
            parse("   incLudesUbdOmains; max-age=123; pumpkin=kitten")
        );
        assert_eq!(
            ok(123, true),
            parse("   pumpkin=894; incLudesUbdOmains; max-age=123  ")
        );
        assert_eq!(
            ok(123, true),
            parse("   pumpkin; incLudesUbdOmains; max-age=123  ")
        );
        assert_eq!(
            ok(123, true),
            parse("   pumpkin; incLudesUbdOmains; max-age=\"123\"  ")
        );
        assert_eq!(
            ok(123, true),
            parse("animal=\"squirrel; distinguished\"; incLudesUbdOmains; max-age=123")
        );
        assert_eq!(
            ok(394082, true),
            parse("max-age=394082;  incLudesUbdOmains")
        );
        assert_eq!(
            ok(u64::from(MAX_HSTS_AGE_SECS.min(39408299)), true),
            parse("max-age=39408299  ;incLudesUbdOmains")
        );
        assert_eq!(
            ok(u64::from(MAX_HSTS_AGE_SECS), true),
            parse("max-age=394082038  ; incLudesUbdOmains")
        );
        assert_eq!(
            ok(u64::from(MAX_HSTS_AGE_SECS), true),
            parse("max-age=394082038  ; incLudesUbdOmains;")
        );
        assert_eq!(
            ok(u64::from(MAX_HSTS_AGE_SECS), true),
            parse(";; max-age=394082038  ; incLudesUbdOmains; ;")
        );
        assert_eq!(
            ok(u64::from(MAX_HSTS_AGE_SECS), false),
            parse(";; max-age=394082038  ;")
        );
        assert_eq!(
            ok(u64::from(MAX_HSTS_AGE_SECS), true),
            parse(";;    ; ; max-age=394082038;;; includeSubdomains     ;;  ;")
        );
        assert_eq!(
            ok(u64::from(MAX_HSTS_AGE_SECS), true),
            parse("incLudesUbdOmains   ; max-age=394082038 ;;")
        );
        assert_eq!(ok(0, true), parse("  max-age=0  ;  incLudesUbdOmains   "));
        assert_eq!(
            ok(u64::from(MAX_HSTS_AGE_SECS), true),
            parse(
                "  max-age=999999999999999999999999999999999999999999999  ;  incLudesUbdOmains   "
            )
        );
    }
}
