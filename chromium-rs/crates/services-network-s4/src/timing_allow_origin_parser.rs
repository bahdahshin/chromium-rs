// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/timing_allow_origin_parser.{h,cc}`.

use chromium_mojom::services::network::public::mojom::timing_allow_origin::TimingAllowOrigin;
use http_util::ValuesIterator;
use url_s3::origin::Origin;

/// C++ `ParseTimingAllowOrigin`. Returns the parsed `Timing-Allow-Origin`
/// value. The C++ returns a non-null pointer, so there is no `None` case.
///
/// The C++ input is a `std::string` that may hold any bytes. The mojom type
/// holds `String` values, so each origin is converted with
/// `String::from_utf8_lossy`. Bytes that are not UTF-8 become U+FFFD, and such
/// an origin never matches a serialized origin, which is ASCII.
pub fn ParseTimingAllowOrigin(value: &[u8]) -> TimingAllowOrigin {
    if value == b"*" {
        return TimingAllowOrigin::All(0);
    }

    // This does not simply split on commas, as
    // https://fetch.spec.whatwg.org/#concept-tao-check specifies that quoted
    // strings should be supported.
    let mut values: Vec<String> = Vec::new();
    for v in ValuesIterator::new(value, b',', true) {
        if v == b"*" {
            return TimingAllowOrigin::All(0);
        }
        values.push(String::from_utf8_lossy(v).into_owned());
    }
    TimingAllowOrigin::SerializedOrigins(values)
}

/// C++ `TimingAllowOriginCheck`. `tao` is `None` for a null pointer, which
/// is never allowed.
pub fn TimingAllowOriginCheck(tao: Option<&TimingAllowOrigin>, origin: &Origin) -> bool {
    match tao {
        None => false,
        Some(TimingAllowOrigin::All(_)) => true,
        Some(TimingAllowOrigin::SerializedOrigins(origins)) => {
            let serialized = origin.serialize();
            origins
                .iter()
                .any(|o| o.as_bytes() == serialized.as_slice())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::{gurl, Url};

    fn list(items: &[&str]) -> TimingAllowOrigin {
        TimingAllowOrigin::SerializedOrigins(items.iter().map(|s| s.to_string()).collect())
    }

    fn tao_check(tao: &str, url: &str) -> bool {
        let origin = Origin::create(&Url::default(), &gurl(url));
        TimingAllowOriginCheck(Some(&ParseTimingAllowOrigin(tao.as_bytes())), &origin)
    }

    #[test]
    fn empty() {
        assert_eq!(ParseTimingAllowOrigin(b""), list(&[]));
    }

    #[test]
    fn invalid_origin() {
        assert_eq!(ParseTimingAllowOrigin(b"_"), list(&["_"]));
    }

    #[test]
    fn invalid_origin_with_embedded_whitespace() {
        // Garbage in, garbage out.
        assert_eq!(
            ParseTimingAllowOrigin(b"https://exa mple.com"),
            list(&["https://exa mple.com"])
        );
    }

    #[test]
    fn duplicate_origin() {
        // The C++ test has an empty body.
    }

    #[test]
    fn single_origin() {
        assert_eq!(
            ParseTimingAllowOrigin(b"https://example.com"),
            list(&["https://example.com"])
        );
    }

    #[test]
    fn single_origin_with_whitespace_padding() {
        for input in [
            " https://example.com",
            "https://example.com ",
            " https://example.com ",
        ] {
            assert_eq!(
                ParseTimingAllowOrigin(input.as_bytes()),
                list(&["https://example.com"])
            );
        }
    }

    #[test]
    fn multiple_origins() {
        assert_eq!(
            ParseTimingAllowOrigin(b"https://a.example.com,https://b.example.com"),
            list(&["https://a.example.com", "https://b.example.com"])
        );
    }

    #[test]
    fn multiple_origins_with_whitespace_padding() {
        let items1 = [
            "https://a.example.com",
            " https://a.example.com",
            "https://a.example.com ",
            " https://a.example.com ",
        ];
        let items2 = [
            "https://b.example.com",
            " https://b.example.com",
            "https://b.example.com ",
            " https://b.example.com ",
        ];
        for item1 in items1 {
            for item2 in items2 {
                let test_case = format!("{item1},{item2}");
                assert_eq!(
                    ParseTimingAllowOrigin(test_case.as_bytes()),
                    list(&["https://a.example.com", "https://b.example.com"]),
                    "{test_case}"
                );
            }
        }
    }

    #[test]
    fn all_origins() {
        assert_eq!(ParseTimingAllowOrigin(b"*"), TimingAllowOrigin::All(0));
    }

    #[test]
    fn all_origins_with_whitespace_padding() {
        for input in [" *", "* ", " * "] {
            assert_eq!(
                ParseTimingAllowOrigin(input.as_bytes()),
                TimingAllowOrigin::All(0)
            );
        }
    }

    #[test]
    fn duplicate_wildcard() {
        assert_eq!(ParseTimingAllowOrigin(b"*,*"), TimingAllowOrigin::All(0));
    }

    #[test]
    fn wildcard_with_other_origins() {
        assert_eq!(
            ParseTimingAllowOrigin(b"*,https://example.com"),
            TimingAllowOrigin::All(0)
        );
        assert_eq!(
            ParseTimingAllowOrigin(b"https://example.com,*"),
            TimingAllowOrigin::All(0)
        );
    }

    #[test]
    fn wildcard_with_other_origins_and_whitespace_padding() {
        let items1 = ["*", " *", "* ", " * "];
        let items2 = [
            "https://example.com",
            " https://example.com",
            "https://example.com ",
            " https://example.com ",
        ];
        for item1 in items1 {
            for item2 in items2 {
                for test_case in [format!("{item1},{item2}"), format!("{item2},{item1}")] {
                    assert_eq!(
                        ParseTimingAllowOrigin(test_case.as_bytes()),
                        TimingAllowOrigin::All(0),
                        "{test_case}"
                    );
                }
            }
        }
    }

    #[test]
    fn wildcard_with_invalid_origins() {
        assert_eq!(ParseTimingAllowOrigin(b"*,_"), TimingAllowOrigin::All(0));
        assert_eq!(ParseTimingAllowOrigin(b"_,*"), TimingAllowOrigin::All(0));
    }

    #[test]
    fn quoted_values_are_not_unquoted() {
        // The C++ ValuesIterator keeps the quotes of a value.
        assert_eq!(
            ParseTimingAllowOrigin(b"https://a.example,\"https://b.example\""),
            list(&["https://a.example", "\"https://b.example\""])
        );
    }

    #[test]
    fn tao_check_cases() {
        assert!(tao_check("http://example1.com", "http://example1.com"));
        assert!(tao_check(
            "http://example1.com,example2.com",
            "http://example1.com"
        ));
        assert!(tao_check(
            "http://example1.com,  http://example2.com",
            "http://example2.com"
        ));
        assert!(tao_check(
            "http://example1.com,  http://example2.com",
            "http://example1.com"
        ));
        assert!(tao_check("*", "https://example1.com"));
        assert!(!tao_check("example1.com,  example2.com", "example1.com"));
        assert!(!tao_check("", "http://example1.com"));
        assert!(!tao_check("2342invalid-", "http://example1.com"));
        assert!(!tao_check("example2.com", "http://example1.com"));
    }

    #[test]
    fn null_tao_is_never_allowed() {
        let origin = Origin::default();
        assert!(!TimingAllowOriginCheck(None, &origin));
    }
}
